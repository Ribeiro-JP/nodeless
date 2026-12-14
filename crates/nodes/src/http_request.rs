use std::time::Duration;

use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, NodelessError, Result};
use reqwest::{Client, Method, RequestBuilder, header::CONTENT_TYPE, redirect::Policy};
use serde_json::{Map, Value, json};

pub struct HttpRequestNode;

enum ResolvedAuth {
    Header { name: String, value: String },
    Bearer(String),
    Basic { user: String, password: String },
}

#[async_trait]
impl NodeExecutor for HttpRequestNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.httpRequest"
    }

    fn versions(&self) -> &[f64] {
        &[4.0, 4.1, 4.2, 4.3]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        validate_supported_features(ctx)?;
        let auths = resolve_credentials(ctx)?;

        let items = input.into_iter().next().unwrap_or_default();
        if items.is_empty() {
            return Ok(vec![Vec::new()]);
        }

        let client = build_client(ctx)?;
        let params = &ctx.node.parameters;
        let full_response = params
            .pointer("/options/response/response/fullResponse")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let never_error = params
            .pointer("/options/response/response/neverError")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let mut out_items = Vec::new();

        for (idx, _item) in items.iter().enumerate() {
            let method = eval_method(ctx, &items, idx)?;
            let url = eval_url(ctx, &items, idx)?;

            let mut req = client.request(method, &url);
            req = apply_auths(req, &auths);
            req = apply_query_params(ctx, req, &items, idx)?;
            req = apply_headers(ctx, req, &items, idx)?;
            req = apply_body(ctx, req, &items, idx)?;

            let resp = req
                .send()
                .await
                .map_err(|e| node_err(ctx, format!("HTTP request failed: {e}")))?;

            let status = resp.status();
            let headers_map = collect_headers(resp.headers());
            let text = resp
                .text()
                .await
                .map_err(|e| node_err(ctx, format!("Failed to read HTTP response body: {e}")))?;

            if !status.is_success() && !never_error {
                return Err(node_err(
                    ctx,
                    format!(
                        "HTTP {} {}: {}",
                        status.as_u16(),
                        status.canonical_reason().unwrap_or(""),
                        text
                    ),
                ));
            }

            let parsed_json: Option<Value> = if text.trim().is_empty() {
                None
            } else {
                serde_json::from_str(&text).ok()
            };

            if full_response {
                let body_val = parsed_json.unwrap_or(Value::String(text));
                out_items.push(Item::with_paired_item(
                    json!({
                        "statusCode": status.as_u16(),
                        "headers": Value::Object(headers_map),
                        "body": body_val,
                    }),
                    idx,
                ));
            } else {
                match parsed_json {
                    Some(Value::Array(arr)) => {
                        for elem in arr {
                            out_items.push(Item::with_paired_item(elem, idx));
                        }
                    }
                    Some(Value::Object(obj)) => {
                        out_items.push(Item::with_paired_item(Value::Object(obj), idx));
                    }
                    Some(other) => {
                        out_items.push(Item::with_paired_item(json!({ "data": other }), idx));
                    }
                    None => {
                        out_items.push(Item::with_paired_item(json!({ "data": text }), idx));
                    }
                }
            }
        }

        Ok(vec![out_items])
    }
}

fn node_err(ctx: &NodeContext<'_>, message: impl Into<String>) -> NodelessError {
    NodelessError::NodeExecution {
        node_name: ctx.node.name.clone(),
        message: message.into(),
    }
}

fn validate_supported_features(ctx: &NodeContext<'_>) -> Result<()> {
    let params = &ctx.node.parameters;

    let send_body = params
        .get("sendBody")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let content_type = params.get("contentType").and_then(Value::as_str);
    if send_body && content_type == Some("multipart-form-data") {
        return Err(node_err(
            ctx,
            "HTTP Request multipart-form-data body is not supported in v0.1",
        ));
    }

    if params
        .pointer("/options/response/response/responseFormat")
        .and_then(Value::as_str)
        == Some("file")
    {
        return Err(node_err(
            ctx,
            "HTTP Request binary file responseFormat is not supported in v0.1",
        ));
    }

    if params
        .pointer("/options/pagination")
        .is_some_and(|v| !v.is_null() && v.as_object().is_none_or(|m| !m.is_empty()))
    {
        return Err(node_err(
            ctx,
            "HTTP Request options.pagination is not supported in v0.1",
        ));
    }

    Ok(())
}

fn resolve_credentials(ctx: &NodeContext<'_>) -> Result<Vec<ResolvedAuth>> {
    let mut auths = Vec::new();
    for (cred_type, cred_ref) in &ctx.node.credentials {
        match cred_type.as_str() {
            "httpHeaderAuth" | "httpBearerAuth" | "httpBasicAuth" | "oAuth2Api" => {
                let cred_val = ctx.credential(cred_type).ok_or_else(|| {
                    node_err(
                        ctx,
                        format!(
                            "Missing credential '{}' of type '{}' (pass via --credentials)",
                            cred_ref.name, cred_type
                        ),
                    )
                })?;

                let resolved = match cred_type.as_str() {
                    "httpHeaderAuth" => {
                        let name = cred_val
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| {
                                node_err(
                                    ctx,
                                    format!(
                                        "Credential '{}' (httpHeaderAuth) requires non-empty 'name'",
                                        cred_ref.name
                                    ),
                                )
                            })?
                            .to_string();
                        let value =
                            cred_val.get("value").map(value_to_string).ok_or_else(|| {
                                node_err(
                                    ctx,
                                    format!(
                                        "Credential '{}' (httpHeaderAuth) requires 'value'",
                                        cred_ref.name
                                    ),
                                )
                            })?;
                        ResolvedAuth::Header { name, value }
                    }
                    "httpBearerAuth" => {
                        let token = cred_val
                            .get("token")
                            .map(value_to_string)
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| {
                                node_err(
                                    ctx,
                                    format!(
                                        "Credential '{}' (httpBearerAuth) requires 'token'",
                                        cred_ref.name
                                    ),
                                )
                            })?;
                        ResolvedAuth::Bearer(token)
                    }
                    "httpBasicAuth" => {
                        let user = cred_val
                            .get("user")
                            .or_else(|| cred_val.get("username"))
                            .map(value_to_string)
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| {
                                node_err(
                                    ctx,
                                    format!(
                                        "Credential '{}' (httpBasicAuth) requires 'user'",
                                        cred_ref.name
                                    ),
                                )
                            })?;
                        let password = cred_val
                            .get("password")
                            .map(value_to_string)
                            .unwrap_or_default();
                        ResolvedAuth::Basic { user, password }
                    }
                    "oAuth2Api" => {
                        let token = cred_val
                            .get("accessToken")
                            .or_else(|| cred_val.get("access_token"))
                            .map(value_to_string)
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| {
                                node_err(
                                    ctx,
                                    format!(
                                        "Credential '{}' (oAuth2Api) requires 'accessToken'",
                                        cred_ref.name
                                    ),
                                )
                            })?;
                        ResolvedAuth::Bearer(token)
                    }
                    _ => unreachable!(),
                };
                auths.push(resolved);
            }
            _ => {
                return Err(node_err(
                    ctx,
                    format!("Unsupported credential type '{cred_type}' on HTTP Request node"),
                ));
            }
        }
    }
    Ok(auths)
}

fn build_client(ctx: &NodeContext<'_>) -> Result<Client> {
    let params = &ctx.node.parameters;
    let follow_redirects = params
        .pointer("/options/redirect/redirect/followRedirects")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let timeout_ms = params
        .pointer("/options/timeout")
        .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f as u64)));

    let mut builder = Client::builder();
    if !follow_redirects {
        builder = builder.redirect(Policy::none());
    }
    if let Some(ms) = timeout_ms
        && ms > 0
    {
        builder = builder.timeout(Duration::from_millis(ms));
    }

    builder
        .build()
        .map_err(|e| node_err(ctx, format!("Failed to build HTTP client: {e}")))
}

fn eval_method(ctx: &NodeContext<'_>, items: &[Item], idx: usize) -> Result<Method> {
    let raw = match ctx.node.parameters.get("method") {
        Some(val) => value_to_string(&ctx.eval_value(val, items, idx)?),
        None => "GET".to_string(),
    };
    let upper = raw.trim().to_ascii_uppercase();
    let method_str = if upper.is_empty() { "GET" } else { &upper };
    Method::from_bytes(method_str.as_bytes())
        .map_err(|e| node_err(ctx, format!("Invalid HTTP method '{method_str}': {e}")))
}

fn eval_url(ctx: &NodeContext<'_>, items: &[Item], idx: usize) -> Result<String> {
    let raw_url = ctx
        .node
        .parameters
        .get("url")
        .ok_or_else(|| node_err(ctx, "HTTP Request missing required 'url' parameter"))?;
    let evaluated = ctx.eval_value(raw_url, items, idx)?;
    let url = value_to_string(&evaluated).trim().to_string();
    if url.is_empty() {
        return Err(node_err(
            ctx,
            "HTTP Request 'url' evaluated to empty string",
        ));
    }
    Ok(url)
}

fn apply_auths(mut req: RequestBuilder, auths: &[ResolvedAuth]) -> RequestBuilder {
    for auth in auths {
        req = match auth {
            ResolvedAuth::Header { name, value } => req.header(name, value),
            ResolvedAuth::Bearer(token) => req.bearer_auth(token),
            ResolvedAuth::Basic { user, password } => req.basic_auth(user, Some(password)),
        };
    }
    req
}

fn eval_kv_entries(
    ctx: &NodeContext<'_>,
    pointer: &str,
    items: &[Item],
    idx: usize,
) -> Result<Vec<(String, Value)>> {
    let Some(entries) = ctx
        .node
        .parameters
        .pointer(pointer)
        .and_then(Value::as_array)
    else {
        return Ok(Vec::new());
    };

    let mut pairs = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(raw_name) = entry.get("name") else {
            continue;
        };
        let name = value_to_string(&ctx.eval_value(raw_name, items, idx)?);
        if name.is_empty() {
            continue;
        }
        let raw_val = entry.get("value").unwrap_or(&Value::Null);
        let val = ctx.eval_value(raw_val, items, idx)?;
        pairs.push((name, val));
    }
    Ok(pairs)
}

fn apply_query_params(
    ctx: &NodeContext<'_>,
    req: RequestBuilder,
    items: &[Item],
    idx: usize,
) -> Result<RequestBuilder> {
    let send_query = ctx
        .node
        .parameters
        .get("sendQuery")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !send_query {
        return Ok(req);
    }

    let pairs: Vec<(String, String)> =
        eval_kv_entries(ctx, "/queryParameters/parameters", items, idx)?
            .into_iter()
            .map(|(k, v)| (k, value_to_string(&v)))
            .collect();
    if pairs.is_empty() {
        return Ok(req);
    }
    Ok(req.query(&pairs))
}

fn apply_headers(
    ctx: &NodeContext<'_>,
    mut req: RequestBuilder,
    items: &[Item],
    idx: usize,
) -> Result<RequestBuilder> {
    let send_headers = ctx
        .node
        .parameters
        .get("sendHeaders")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !send_headers {
        return Ok(req);
    }

    for (name, val) in eval_kv_entries(ctx, "/headerParameters/parameters", items, idx)? {
        req = req.header(name, value_to_string(&val));
    }
    Ok(req)
}

fn apply_body(
    ctx: &NodeContext<'_>,
    req: RequestBuilder,
    items: &[Item],
    idx: usize,
) -> Result<RequestBuilder> {
    let params = &ctx.node.parameters;
    let send_body = params
        .get("sendBody")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !send_body {
        return Ok(req);
    }

    let content_type = params
        .get("contentType")
        .and_then(Value::as_str)
        .unwrap_or("json");

    match content_type {
        "json" => {
            let specify_body = params
                .get("specifyBody")
                .and_then(Value::as_str)
                .unwrap_or("keypair");
            match specify_body {
                "keypair" => {
                    let mut map = Map::new();
                    for (name, val) in
                        eval_kv_entries(ctx, "/bodyParameters/parameters", items, idx)?
                    {
                        map.insert(name, val);
                    }
                    Ok(req.json(&Value::Object(map)))
                }
                "json" => {
                    let raw_json_body = params.get("jsonBody").unwrap_or(&Value::Null);
                    let evaluated = ctx.eval_value(raw_json_body, items, idx)?;
                    let json_val = match evaluated {
                        Value::String(s) => serde_json::from_str::<Value>(&s)
                            .map_err(|e| node_err(ctx, format!("Invalid JSON in jsonBody: {e}")))?,
                        other => other,
                    };
                    Ok(req.json(&json_val))
                }
                other => Err(node_err(
                    ctx,
                    format!("Unsupported specifyBody '{other}' for JSON body"),
                )),
            }
        }
        "form-urlencoded" => {
            let pairs: Vec<(String, String)> =
                eval_kv_entries(ctx, "/bodyParameters/parameters", items, idx)?
                    .into_iter()
                    .map(|(k, v)| (k, value_to_string(&v)))
                    .collect();
            Ok(req.form(&pairs))
        }
        "raw" => {
            let raw_ct = params
                .get("rawContentType")
                .and_then(Value::as_str)
                .unwrap_or("text/plain");
            let raw_body = params.get("body").unwrap_or(&Value::Null);
            let body_str = value_to_string(&ctx.eval_value(raw_body, items, idx)?);
            Ok(req.header(CONTENT_TYPE, raw_ct).body(body_str))
        }
        other => Err(node_err(
            ctx,
            format!("Unsupported HTTP Request contentType '{other}'"),
        )),
    }
}

fn collect_headers(headers: &reqwest::header::HeaderMap) -> Map<String, Value> {
    let mut map = Map::new();
    for (name, value) in headers {
        let key = name.as_str().to_ascii_lowercase();
        let val = value.to_str().unwrap_or("").to_string();
        map.insert(key, Value::String(val));
    }
    map
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        Value::Array(_) | Value::Object(_) => v.to_string(),
    }
}
