use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nodeless_core::{
    CredentialRef, CredentialStore, Item, Node, NodeContext, NodeExecutor, NodelessError, Result,
};
use nodeless_expr::QuickJsEvaluator;
use nodeless_nodes::{HttpRequestNode, default_registry};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: String,
}

#[derive(Clone)]
struct MockResponse {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    body: String,
    delay_ms: u64,
}

impl MockResponse {
    fn json(status: u16, body: Value) -> Self {
        Self {
            status,
            reason: if status == 200 { "OK" } else { "Error" },
            content_type: "application/json",
            body: body.to_string(),
            delay_ms: 0,
        }
    }

    fn text(status: u16, body: &str) -> Self {
        Self {
            status,
            reason: "OK",
            content_type: "text/plain",
            body: body.to_string(),
            delay_ms: 0,
        }
    }
}

async fn spawn_mock_server(
    responses: Vec<MockResponse>,
) -> (String, Arc<Mutex<Vec<RecordedRequest>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let recorded_bg = Arc::clone(&recorded);

    tokio::spawn(async move {
        for resp in responses {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let header_end;
            loop {
                let n = socket.read(&mut tmp).await.unwrap_or(0);
                if n == 0 {
                    header_end = buf.len();
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = pos + 4;
                    break;
                }
            }

            let header_str = String::from_utf8_lossy(&buf[..header_end]).to_string();
            let mut lines = header_str.split("\r\n");
            let request_line = lines.next().unwrap_or("");
            let mut rl_parts = request_line.split_whitespace();
            let method = rl_parts.next().unwrap_or("").to_string();
            let target = rl_parts.next().unwrap_or("").to_string();

            let mut headers = HashMap::new();
            let mut content_length = 0usize;
            for line in lines {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().to_string();
                    if key == "content-length" {
                        content_length = val.parse::<usize>().unwrap_or(0);
                    }
                    headers.insert(key, val);
                }
            }

            let mut body_bytes = buf[header_end..].to_vec();
            while body_bytes.len() < content_length {
                let n = socket.read(&mut tmp).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                body_bytes.extend_from_slice(&tmp[..n]);
            }
            body_bytes.truncate(content_length);

            recorded_bg.lock().unwrap().push(RecordedRequest {
                method,
                target,
                headers,
                body: String::from_utf8_lossy(&body_bytes).to_string(),
            });

            if resp.delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(resp.delay_ms)).await;
            }

            let raw_resp = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nX-Mock: yes\r\nConnection: close\r\n\r\n{}",
                resp.status,
                resp.reason,
                resp.content_type,
                resp.body.len(),
                resp.body
            );
            let _ = socket.write_all(raw_resp.as_bytes()).await;
            let _ = socket.shutdown().await;
        }
    });

    (format!("http://{addr}"), recorded)
}

fn make_http_node(parameters: Value, credentials: HashMap<String, CredentialRef>) -> Node {
    Node {
        id: Some("http-1".to_string()),
        name: "HTTP Request".to_string(),
        node_type: "n8n-nodes-base.httpRequest".to_string(),
        type_version: 4.2,
        position: [224.0, 0.0],
        disabled: false,
        parameters,
        credentials,
        continue_on_fail: false,
        on_error: None,
    }
}

async fn run_http(
    parameters: Value,
    items: Vec<Item>,
    eval: &QuickJsEvaluator,
    creds: Option<&CredentialStore>,
    node_creds: HashMap<String, CredentialRef>,
) -> Result<Vec<Vec<Item>>> {
    let node = make_http_node(parameters, node_creds);
    let run_data = HashMap::new();
    let ctx = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: Some(eval),
        credentials: creds,
        node_parents: None,
    };
    HttpRequestNode.execute(&ctx, vec![items]).await
}

#[test]
fn default_registry_supports_http_request_v4_and_rejects_legacy() {
    let reg = default_registry();
    for version in [4.0, 4.1, 4.2, 4.3] {
        assert!(
            reg.is_supported("n8n-nodes-base.httpRequest", version),
            "expected httpRequest v{version} to be supported"
        );
    }
    for version in [1.0, 2.0, 3.0, 5.0] {
        assert!(
            !reg.is_supported("n8n-nodes-base.httpRequest", version),
            "expected httpRequest v{version} to be unsupported"
        );
    }
}

#[tokio::test]
async fn http_get_json_object_returns_single_item() {
    let (base, recorded) = spawn_mock_server(vec![MockResponse::json(
        200,
        json!({ "id": 1, "name": "Ana" }),
    )])
    .await;
    let eval = QuickJsEvaluator::new();

    let params = json!({
        "method": "GET",
        "url": format!("{base}/user")
    });
    let out = run_http(params, vec![Item::empty()], &eval, None, HashMap::new())
        .await
        .unwrap();

    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "id": 1, "name": "Ana" }),
            0
        )]]
    );
    let reqs = recorded.lock().unwrap();
    assert_eq!(reqs[0].method, "GET");
    assert_eq!(reqs[0].target, "/user");
}

#[tokio::test]
async fn http_get_json_array_splits_into_multiple_items_preserving_paired_item() {
    let (base, _) = spawn_mock_server(vec![MockResponse::json(
        200,
        json!([{ "id": 1 }, { "id": 2 }]),
    )])
    .await;
    let eval = QuickJsEvaluator::new();

    let params = json!({
        "url": format!("{base}/users")
    });
    let out = run_http(params, vec![Item::empty()], &eval, None, HashMap::new())
        .await
        .unwrap();

    assert_eq!(
        out,
        vec![vec![
            Item::with_paired_item(json!({ "id": 1 }), 0),
            Item::with_paired_item(json!({ "id": 2 }), 0),
        ]]
    );
}

#[tokio::test]
async fn http_get_plain_text_wraps_in_data_field() {
    let (base, _) = spawn_mock_server(vec![MockResponse::text(200, "hello world")]).await;
    let eval = QuickJsEvaluator::new();

    let params = json!({ "url": format!("{base}/txt") });
    let out = run_http(params, vec![Item::empty()], &eval, None, HashMap::new())
        .await
        .unwrap();

    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "data": "hello world" }),
            0
        )]]
    );
}

#[tokio::test]
async fn http_get_with_query_params_and_headers_evaluates_expressions() {
    let (base, recorded) =
        spawn_mock_server(vec![MockResponse::json(200, json!({ "ok": true }))]).await;
    let mut env = HashMap::new();
    env.insert("TOKEN".to_string(), "tok-123".to_string());
    let eval = QuickJsEvaluator::new().with_env(env);

    let params = json!({
        "method": "GET",
        "url": format!("{base}/search"),
        "sendQuery": true,
        "queryParameters": {
            "parameters": [
                { "name": "q", "value": "={{ $json.q }}" }
            ]
        },
        "sendHeaders": true,
        "headerParameters": {
            "parameters": [
                { "name": "Authorization", "value": "=Bearer {{ $env.TOKEN }}" }
            ]
        }
    });

    let items = vec![Item::new(json!({ "q": "rust" }))];
    run_http(params, items, &eval, None, HashMap::new())
        .await
        .unwrap();

    let reqs = recorded.lock().unwrap();
    assert_eq!(reqs[0].target, "/search?q=rust");
    assert_eq!(
        reqs[0].headers.get("authorization").map(String::as_str),
        Some("Bearer tok-123")
    );
}

#[tokio::test]
async fn http_post_json_keypair_and_raw_json_body() {
    let (base, recorded) = spawn_mock_server(vec![
        MockResponse::json(200, json!({ "saved": 1 })),
        MockResponse::json(200, json!({ "saved": 2 })),
    ])
    .await;
    let eval = QuickJsEvaluator::new();

    let params_keypair = json!({
        "method": "POST",
        "url": format!("{base}/kp"),
        "sendBody": true,
        "contentType": "json",
        "specifyBody": "keypair",
        "bodyParameters": {
            "parameters": [
                { "name": "user", "value": "={{ $json.name }}" },
                { "name": "role", "value": "dev" }
            ]
        }
    });
    run_http(
        params_keypair,
        vec![Item::new(json!({ "name": "Ana" }))],
        &eval,
        None,
        HashMap::new(),
    )
    .await
    .unwrap();

    let params_raw_json = json!({
        "method": "POST",
        "url": format!("{base}/rawjson"),
        "sendBody": true,
        "contentType": "json",
        "specifyBody": "json",
        "jsonBody": "={{ ({ id: $json.id, active: true }) }}"
    });
    run_http(
        params_raw_json,
        vec![Item::new(json!({ "id": 9 }))],
        &eval,
        None,
        HashMap::new(),
    )
    .await
    .unwrap();

    let reqs = recorded.lock().unwrap();
    assert_eq!(reqs[0].method, "POST");
    let body0: Value = serde_json::from_str(&reqs[0].body).unwrap();
    assert_eq!(body0, json!({ "user": "Ana", "role": "dev" }));

    let body1: Value = serde_json::from_str(&reqs[1].body).unwrap();
    assert_eq!(body1, json!({ "id": 9, "active": true }));
}

#[tokio::test]
async fn http_post_form_urlencoded_and_raw_text_body() {
    let (base, recorded) = spawn_mock_server(vec![
        MockResponse::json(200, json!({ "form": true })),
        MockResponse::json(200, json!({ "raw": true })),
    ])
    .await;
    let eval = QuickJsEvaluator::new();

    let params_form = json!({
        "method": "POST",
        "url": format!("{base}/form"),
        "sendBody": true,
        "contentType": "form-urlencoded",
        "bodyParameters": {
            "parameters": [
                { "name": "grant_type", "value": "client_credentials" },
                { "name": "scope", "value": "read" }
            ]
        }
    });
    run_http(
        params_form,
        vec![Item::empty()],
        &eval,
        None,
        HashMap::new(),
    )
    .await
    .unwrap();

    let params_raw = json!({
        "method": "POST",
        "url": format!("{base}/text"),
        "sendBody": true,
        "contentType": "raw",
        "rawContentType": "text/plain",
        "body": "=msg:{{ $json.msg }}"
    });
    run_http(
        params_raw,
        vec![Item::new(json!({ "msg": "oi" }))],
        &eval,
        None,
        HashMap::new(),
    )
    .await
    .unwrap();

    let reqs = recorded.lock().unwrap();
    assert!(
        reqs[0]
            .headers
            .get("content-type")
            .is_some_and(|v| v.contains("application/x-www-form-urlencoded"))
    );
    assert!(reqs[0].body.contains("grant_type=client_credentials"));
    assert!(reqs[0].body.contains("scope=read"));

    assert_eq!(
        reqs[1].headers.get("content-type").map(String::as_str),
        Some("text/plain")
    );
    assert_eq!(reqs[1].body, "msg:oi");
}

#[tokio::test]
async fn http_full_response_returns_status_headers_and_body() {
    let (base, _) = spawn_mock_server(vec![MockResponse::json(200, json!([1, 2]))]).await;
    let eval = QuickJsEvaluator::new();

    let params = json!({
        "url": format!("{base}/full"),
        "options": {
            "response": {
                "response": {
                    "fullResponse": true
                }
            }
        }
    });

    let out = run_http(params, vec![Item::empty()], &eval, None, HashMap::new())
        .await
        .unwrap();
    assert_eq!(out[0].len(), 1);
    assert_eq!(out[0][0].json["statusCode"], json!(200));
    assert_eq!(out[0][0].json["body"], json!([1, 2]));
    assert_eq!(out[0][0].json["headers"]["x-mock"], json!("yes"));
    assert_eq!(out[0][0].paired_item, Some(0));
}

#[tokio::test]
async fn http_4xx_5xx_returns_error_by_default_and_succeeds_with_never_error() {
    let (base, _) = spawn_mock_server(vec![
        MockResponse::json(404, json!({ "error": "missing" })),
        MockResponse::json(404, json!({ "error": "missing" })),
    ])
    .await;
    let eval = QuickJsEvaluator::new();

    let params_strict = json!({ "url": format!("{base}/missing") });
    let err = run_http(
        params_strict,
        vec![Item::empty()],
        &eval,
        None,
        HashMap::new(),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, NodelessError::NodeExecution { .. }));

    let params_never = json!({
        "url": format!("{base}/missing"),
        "options": {
            "response": {
                "response": {
                    "neverError": true
                }
            }
        }
    });
    let out = run_http(
        params_never,
        vec![Item::empty()],
        &eval,
        None,
        HashMap::new(),
    )
    .await
    .unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "error": "missing" }),
            0
        )]]
    );
}

#[tokio::test]
async fn http_timeout_returns_node_execution_error() {
    let (base, _) = spawn_mock_server(vec![MockResponse {
        status: 200,
        reason: "OK",
        content_type: "application/json",
        body: "{}".to_string(),
        delay_ms: 400,
    }])
    .await;
    let eval = QuickJsEvaluator::new();

    let params = json!({
        "url": format!("{base}/slow"),
        "options": {
            "timeout": 80
        }
    });
    let err = run_http(params, vec![Item::empty()], &eval, None, HashMap::new())
        .await
        .unwrap_err();
    assert!(matches!(err, NodelessError::NodeExecution { .. }));
}

#[tokio::test]
async fn http_processes_multiple_items_with_dynamic_urls() {
    let (base, recorded) = spawn_mock_server(vec![
        MockResponse::json(200, json!({ "got": 10 })),
        MockResponse::json(200, json!({ "got": 20 })),
    ])
    .await;
    let eval = QuickJsEvaluator::new();

    let params = json!({
        "url": format!("={base}/items/{{{{ $json.id }}}}")
    });
    let items = vec![
        Item::new(json!({ "id": 10 })),
        Item::new(json!({ "id": 20 })),
    ];

    let out = run_http(params, items, &eval, None, HashMap::new())
        .await
        .unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::with_paired_item(json!({ "got": 10 }), 0),
            Item::with_paired_item(json!({ "got": 20 }), 1),
        ]]
    );
    let reqs = recorded.lock().unwrap();
    assert_eq!(reqs[0].target, "/items/10");
    assert_eq!(reqs[1].target, "/items/20");
}

#[tokio::test]
async fn http_credentials_header_bearer_basic_and_oauth2() {
    let (base, recorded) = spawn_mock_server(vec![
        MockResponse::json(200, json!({ "ok": 1 })),
        MockResponse::json(200, json!({ "ok": 2 })),
        MockResponse::json(200, json!({ "ok": 3 })),
        MockResponse::json(200, json!({ "ok": 4 })),
    ])
    .await;
    let eval = QuickJsEvaluator::new();

    let mut store = CredentialStore::new();
    store.insert(
        "Mock Header",
        json!({ "name": "X-Custom-Key", "value": "mock-key" }),
    );
    store.insert("Mock Bearer", json!({ "token": "mock-bearer" }));
    store.insert(
        "Mock Basic",
        json!({ "user": "alice", "password": "secret" }),
    );
    store.insert("Mock OAuth", json!({ "accessToken": "mock-oauth" }));

    let cases = [
        ("httpHeaderAuth", "Mock Header"),
        ("httpBearerAuth", "Mock Bearer"),
        ("httpBasicAuth", "Mock Basic"),
        ("oAuth2Api", "Mock OAuth"),
    ];

    for (cred_type, cred_name) in cases {
        let mut node_creds = HashMap::new();
        node_creds.insert(
            cred_type.to_string(),
            CredentialRef {
                id: None,
                name: cred_name.to_string(),
            },
        );
        let params = json!({ "url": format!("{base}/auth") });
        run_http(params, vec![Item::empty()], &eval, Some(&store), node_creds)
            .await
            .unwrap();
    }

    let reqs = recorded.lock().unwrap();
    assert_eq!(
        reqs[0].headers.get("x-custom-key").map(String::as_str),
        Some("mock-key")
    );
    assert_eq!(
        reqs[1].headers.get("authorization").map(String::as_str),
        Some("Bearer mock-bearer")
    );
    assert_eq!(
        reqs[2].headers.get("authorization").map(String::as_str),
        Some("Basic YWxpY2U6c2VjcmV0")
    );
    assert_eq!(
        reqs[3].headers.get("authorization").map(String::as_str),
        Some("Bearer mock-oauth")
    );
}

#[tokio::test]
async fn http_missing_credential_returns_clear_error() {
    let eval = QuickJsEvaluator::new();
    let store = CredentialStore::new();
    let mut node_creds = HashMap::new();
    node_creds.insert(
        "httpBearerAuth".to_string(),
        CredentialRef {
            id: Some("99".to_string()),
            name: "Missing Cred".to_string(),
        },
    );

    let params = json!({ "url": "http://127.0.0.1:9/never-called" });
    let err = run_http(params, vec![Item::empty()], &eval, Some(&store), node_creds)
        .await
        .unwrap_err();
    assert!(matches!(err, NodelessError::NodeExecution { .. }));
}

#[tokio::test]
async fn http_unsupported_features_fail_explicitly() {
    let eval = QuickJsEvaluator::new();

    let unsupported_cases = [
        json!({
            "method": "POST",
            "url": "http://127.0.0.1:9/upload",
            "sendBody": true,
            "contentType": "multipart-form-data"
        }),
        json!({
            "url": "http://127.0.0.1:9/file",
            "options": {
                "response": {
                    "response": {
                        "responseFormat": "file"
                    }
                }
            }
        }),
        json!({
            "url": "http://127.0.0.1:9/paged",
            "options": {
                "pagination": {
                    "paginationMode": "responseContainsNextURL"
                }
            }
        }),
    ];

    for params in unsupported_cases {
        let err = run_http(params, vec![Item::empty()], &eval, None, HashMap::new())
            .await
            .unwrap_err();
        assert!(matches!(err, NodelessError::NodeExecution { .. }));
    }
}
