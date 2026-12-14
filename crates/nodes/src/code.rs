use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, NodelessError, Result};
use serde_json::{Map, Value};

pub struct CodeNode;

#[async_trait]
impl NodeExecutor for CodeNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.code"
    }

    fn versions(&self) -> &[f64] {
        &[2.0]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let params = &ctx.node.parameters;
        let language = params
            .get("language")
            .and_then(Value::as_str)
            .unwrap_or("javaScript");
        if language != "javaScript" {
            return Err(node_err(
                ctx,
                format!(
                    "Code node language '{language}' is not supported in v0.1 (only 'javaScript' is supported)"
                ),
            ));
        }

        let js_code = params.get("jsCode").and_then(Value::as_str).unwrap_or("");
        let mode = params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("runOnceForAllItems");

        let items = input.into_iter().next().unwrap_or_default();

        match mode {
            "runOnceForAllItems" => {
                let raw = ctx.eval_script(js_code, &items, 0)?;
                let Value::Array(arr) = raw else {
                    return Err(node_err(
                        ctx,
                        "Code node in 'runOnceForAllItems' mode must return an array of items",
                    ));
                };
                let mut out_items = Vec::with_capacity(arr.len());
                for elem in arr {
                    out_items.push(normalize_item(ctx, elem, None)?);
                }
                Ok(vec![out_items])
            }
            "runOnceForEachItem" => {
                if items.is_empty() {
                    return Ok(vec![Vec::new()]);
                }
                let mut out_items = Vec::with_capacity(items.len());
                for idx in 0..items.len() {
                    let raw = ctx.eval_script(js_code, &items, idx)?;
                    if !raw.is_object() {
                        return Err(node_err(
                            ctx,
                            "Code node in 'runOnceForEachItem' mode must return a single object",
                        ));
                    }
                    out_items.push(normalize_item(ctx, raw, Some(idx))?);
                }
                Ok(vec![out_items])
            }
            other => Err(node_err(
                ctx,
                format!("Unsupported Code node mode '{other}'"),
            )),
        }
    }
}

fn node_err(ctx: &NodeContext<'_>, message: impl Into<String>) -> NodelessError {
    NodelessError::NodeExecution {
        node_name: ctx.node.name.clone(),
        message: message.into(),
    }
}

fn normalize_item(
    ctx: &NodeContext<'_>,
    val: Value,
    default_paired: Option<usize>,
) -> Result<Item> {
    let Value::Object(mut obj) = val else {
        return Err(node_err(
            ctx,
            "Each item returned by Code node must be an object",
        ));
    };

    let is_wrapper = obj.contains_key("json")
        && obj
            .keys()
            .all(|k| matches!(k.as_str(), "json" | "pairedItem" | "binary" | "error"));

    if is_wrapper {
        if obj.get("binary").is_some_and(|v| !v.is_null()) {
            return Err(node_err(ctx, "item.binary is not supported in v0.1"));
        }
        let json_val = obj
            .remove("json")
            .unwrap_or_else(|| Value::Object(Map::new()));
        let paired_item = obj
            .get("pairedItem")
            .and_then(parse_paired_item)
            .or(default_paired);
        Ok(Item {
            json: json_val,
            paired_item,
        })
    } else {
        Ok(Item {
            json: Value::Object(obj),
            paired_item: default_paired,
        })
    }
}

fn parse_paired_item(val: &Value) -> Option<usize> {
    match val {
        Value::Number(n) => n.as_u64().map(|v| v as usize),
        Value::Object(m) => m.get("item").and_then(Value::as_u64).map(|v| v as usize),
        Value::Array(arr) => arr.first().and_then(|first| match first {
            Value::Number(n) => n.as_u64().map(|v| v as usize),
            Value::Object(m) => m.get("item").and_then(Value::as_u64).map(|v| v as usize),
            _ => None,
        }),
        _ => None,
    }
}
