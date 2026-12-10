use std::collections::HashSet;

use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, NodelessError, Result};
use serde_json::{Map, Number, Value};

pub struct SetNode;

struct SetConfig<'a> {
    mode: &'a str,
    include_other_fields: bool,
    include_mode: &'a str,
    include_fields: HashSet<&'a str>,
    exclude_fields: HashSet<&'a str>,
    dot_notation: bool,
    ignore_conversion_errors: bool,
}

#[async_trait]
impl NodeExecutor for SetNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.set"
    }

    fn versions(&self) -> &[f64] {
        &[3.0, 3.1, 3.2, 3.3, 3.4, 3.5]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let items = input.into_iter().next().unwrap_or_default();
        if items.is_empty() {
            return Ok(vec![Vec::new()]);
        }

        let params = &ctx.node.parameters;
        let options = params.get("options").and_then(Value::as_object);

        let cfg = SetConfig {
            mode: params
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("manual"),
            include_other_fields: params
                .get("includeOtherFields")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            include_mode: params
                .get("include")
                .and_then(Value::as_str)
                .unwrap_or("all"),
            include_fields: parse_csv_fields(params.get("includeFields").and_then(Value::as_str)),
            exclude_fields: parse_csv_fields(params.get("excludeFields").and_then(Value::as_str)),
            dot_notation: options
                .and_then(|o| o.get("dotNotation"))
                .and_then(Value::as_bool)
                .unwrap_or(true),
            ignore_conversion_errors: options
                .and_then(|o| o.get("ignoreConversionErrors"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
        };

        let mut output_items = Vec::with_capacity(items.len());

        for (idx, item) in items.iter().enumerate() {
            let mut out_map = build_base_map(&item.json, &cfg);

            match cfg.mode {
                "manual" => {
                    apply_manual_assignments(ctx, &items, idx, params, &cfg, &mut out_map)?;
                }
                "raw" => {
                    apply_raw_json(ctx, &items, idx, params, &mut out_map)?;
                }
                other => {
                    return Err(NodelessError::NodeExecution {
                        node_name: ctx.node.name.clone(),
                        message: format!("Unsupported Set mode: '{other}'"),
                    });
                }
            }

            output_items.push(Item::with_paired_item(Value::Object(out_map), idx));
        }

        Ok(vec![output_items])
    }
}

fn parse_csv_fields(raw: Option<&str>) -> HashSet<&str> {
    raw.unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

fn build_base_map(json: &Value, cfg: &SetConfig<'_>) -> Map<String, Value> {
    if !cfg.include_other_fields {
        return Map::new();
    }

    let Some(obj) = json.as_object() else {
        return Map::new();
    };

    match cfg.include_mode {
        "selected" => obj
            .iter()
            .filter(|(k, _)| cfg.include_fields.contains(k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        "except" => obj
            .iter()
            .filter(|(k, _)| !cfg.exclude_fields.contains(k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        _ => obj.clone(),
    }
}

fn apply_manual_assignments(
    ctx: &NodeContext<'_>,
    items: &[Item],
    item_index: usize,
    params: &Value,
    cfg: &SetConfig<'_>,
    out_map: &mut Map<String, Value>,
) -> Result<()> {
    let Some(assignments) = params
        .get("assignments")
        .and_then(|a| a.get("assignments"))
        .and_then(Value::as_array)
    else {
        return Ok(());
    };

    for entry in assignments {
        let raw_name = entry.get("name").and_then(Value::as_str).unwrap_or("");
        if raw_name.is_empty() {
            continue;
        }
        let evaluated_name;
        let name = if raw_name.starts_with('=') {
            let val = ctx.eval_value(&Value::String(raw_name.to_string()), items, item_index)?;
            evaluated_name = match val {
                Value::String(s) => s,
                other => other.to_string(),
            };
            evaluated_name.as_str()
        } else {
            raw_name
        };
        if name.is_empty() {
            continue;
        }

        let field_type = entry
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("string");
        let raw_value = entry.get("value").cloned().unwrap_or(Value::Null);
        let evaluated_value = ctx.eval_value(&raw_value, items, item_index)?;
        let value = coerce_value(
            &ctx.node.name,
            name,
            field_type,
            evaluated_value,
            cfg.ignore_conversion_errors,
        )?;
        set_field(out_map, name, value, cfg.dot_notation);
    }

    Ok(())
}

fn apply_raw_json(
    ctx: &NodeContext<'_>,
    items: &[Item],
    item_index: usize,
    params: &Value,
    out_map: &mut Map<String, Value>,
) -> Result<()> {
    let parsed = match params.get("jsonOutput") {
        None | Some(Value::Null) => Value::Object(Map::new()),
        Some(raw_val) => {
            let evaluated = ctx.eval_value(raw_val, items, item_index)?;
            match evaluated {
                Value::String(s) => {
                    serde_json::from_str::<Value>(&s).map_err(|e| NodelessError::NodeExecution {
                        node_name: ctx.node.name.clone(),
                        message: format!("Invalid JSON in jsonOutput: {e}"),
                    })?
                }
                other => other,
            }
        }
    };

    let Value::Object(raw_map) = parsed else {
        return Err(NodelessError::NodeExecution {
            node_name: ctx.node.name.clone(),
            message: "jsonOutput must evaluate to a JSON object".to_string(),
        });
    };

    for (k, v) in raw_map {
        out_map.insert(k, v);
    }

    Ok(())
}

fn coerce_value(
    node_name: &str,
    field_name: &str,
    field_type: &str,
    raw: Value,
    ignore_errors: bool,
) -> Result<Value> {
    let converted = match field_type {
        "string" => match &raw {
            Value::String(s) => Ok(Value::String(s.clone())),
            Value::Null => Ok(Value::String(String::new())),
            Value::Number(n) => Ok(Value::String(n.to_string())),
            Value::Bool(b) => Ok(Value::String(b.to_string())),
            other => Ok(Value::String(other.to_string())),
        },
        "number" => coerce_number(&raw),
        "boolean" => coerce_boolean(&raw),
        "array" => match &raw {
            Value::Array(arr) => Ok(Value::Array(arr.clone())),
            Value::String(s) => match serde_json::from_str::<Value>(s) {
                Ok(Value::Array(arr)) => Ok(Value::Array(arr)),
                _ => Err(format!("Field '{field_name}' is not a valid array")),
            },
            _ => Err(format!("Field '{field_name}' is not a valid array")),
        },
        "object" => match &raw {
            Value::Object(obj) => Ok(Value::Object(obj.clone())),
            Value::String(s) => match serde_json::from_str::<Value>(s) {
                Ok(Value::Object(obj)) => Ok(Value::Object(obj)),
                _ => Err(format!("Field '{field_name}' is not a valid object")),
            },
            _ => Err(format!("Field '{field_name}' is not a valid object")),
        },
        other => Err(format!(
            "Unsupported field type '{other}' for '{field_name}'"
        )),
    };

    match converted {
        Ok(val) => Ok(val),
        Err(message) => {
            if ignore_errors {
                Ok(raw)
            } else {
                Err(NodelessError::NodeExecution {
                    node_name: node_name.to_string(),
                    message,
                })
            }
        }
    }
}

fn coerce_number(raw: &Value) -> std::result::Result<Value, String> {
    match raw {
        Value::Number(n) => Ok(Value::Number(n.clone())),
        Value::Bool(b) => Ok(Value::Number(Number::from(u8::from(*b)))),
        Value::String(s) => {
            let trimmed = s.trim();
            if let Ok(i) = trimmed.parse::<i64>() {
                return Ok(Value::Number(Number::from(i)));
            }
            if let Ok(f) = trimmed.parse::<f64>()
                && let Some(num) = Number::from_f64(f)
            {
                return Ok(Value::Number(num));
            }
            Err(format!("Value '{s}' cannot be converted to number"))
        }
        _ => Err("Value cannot be converted to number".to_string()),
    }
}

fn coerce_boolean(raw: &Value) -> std::result::Result<Value, String> {
    match raw {
        Value::Bool(b) => Ok(Value::Bool(*b)),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" => Ok(Value::Bool(true)),
            "false" | "0" => Ok(Value::Bool(false)),
            _ => Err(format!("Value '{s}' cannot be converted to boolean")),
        },
        Value::Number(n) => {
            if n.as_i64() == Some(1) || n.as_f64() == Some(1.0) {
                Ok(Value::Bool(true))
            } else if n.as_i64() == Some(0) || n.as_f64() == Some(0.0) {
                Ok(Value::Bool(false))
            } else {
                Err("Numeric value cannot be converted to boolean".to_string())
            }
        }
        _ => Err("Value cannot be converted to boolean".to_string()),
    }
}

fn set_field(map: &mut Map<String, Value>, path: &str, value: Value, dot_notation: bool) {
    if !dot_notation || !path.contains('.') {
        map.insert(path.to_string(), value);
        return;
    }

    let parts: Vec<&str> = path.split('.').collect();
    let mut current = map;

    for segment in &parts[..parts.len() - 1] {
        let entry = current
            .entry((*segment).to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        current = entry
            .as_object_mut()
            .expect("entry was just guaranteed to be an object");
    }

    if let Some(last) = parts.last() {
        current.insert((*last).to_string(), value);
    }
}
