use nodeless_core::{Item, NodeContext, NodelessError, Result};
use regex::RegexBuilder;
use serde_json::Value;

pub fn evaluate_filter(
    filter: &Value,
    ctx: &NodeContext<'_>,
    items: &[Item],
    item_index: usize,
) -> Result<bool> {
    let options = filter.get("options").and_then(Value::as_object);
    let case_sensitive = options
        .and_then(|o| o.get("caseSensitive"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let loose = options
        .and_then(|o| o.get("typeValidation"))
        .and_then(Value::as_str)
        == Some("loose");

    let combinator = filter
        .get("combinator")
        .and_then(Value::as_str)
        .unwrap_or("and");

    let Some(conditions) = filter.get("conditions").and_then(Value::as_array) else {
        return Ok(true);
    };
    if conditions.is_empty() {
        return Ok(true);
    }

    let is_or = combinator.eq_ignore_ascii_case("or");

    for cond in conditions {
        let matched = evaluate_single(cond, ctx, items, item_index, case_sensitive, loose)?;
        if is_or && matched {
            return Ok(true);
        }
        if !is_or && !matched {
            return Ok(false);
        }
    }

    Ok(!is_or)
}

fn evaluate_single(
    cond: &Value,
    ctx: &NodeContext<'_>,
    items: &[Item],
    item_index: usize,
    case_sensitive: bool,
    loose: bool,
) -> Result<bool> {
    let raw_left = cond.get("leftValue").unwrap_or(&Value::Null);
    let raw_right = cond.get("rightValue").unwrap_or(&Value::Null);

    let left = ctx.eval_value(raw_left, items, item_index)?;
    let right = ctx.eval_value(raw_right, items, item_index)?;

    let operator = cond.get("operator").and_then(Value::as_object);
    let op_type = operator
        .and_then(|o| o.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("string");
    let operation = operator
        .and_then(|o| o.get("operation"))
        .and_then(Value::as_str)
        .unwrap_or("equals");

    match operation {
        "exists" => return Ok(!left.is_null()),
        "notExists" => return Ok(left.is_null()),
        "empty" => return Ok(is_value_empty(&left)),
        "notEmpty" => return Ok(!is_value_empty(&left)),
        _ => {}
    }

    match op_type {
        "string" => eval_string_op(
            &ctx.node.name,
            operation,
            &left,
            &right,
            case_sensitive,
            loose,
        ),
        "number" => eval_number_op(&ctx.node.name, operation, &left, &right, loose),
        "boolean" => eval_boolean_op(&ctx.node.name, operation, &left, &right, loose),
        "array" => eval_array_op(&ctx.node.name, operation, &left, &right),
        "object" => eval_object_op(&ctx.node.name, operation, &left, &right),
        other => Err(NodelessError::NodeExecution {
            node_name: ctx.node.name.clone(),
            message: format!("Unsupported condition type '{other}'"),
        }),
    }
}

fn is_value_empty(val: &Value) -> bool {
    match val {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        Value::Bool(_) | Value::Number(_) => false,
    }
}

fn eval_string_op(
    node_name: &str,
    operation: &str,
    left: &Value,
    right: &Value,
    case_sensitive: bool,
    loose: bool,
) -> Result<bool> {
    let Some(l_raw) = value_as_string(left, loose) else {
        return Ok(false);
    };
    let Some(r_raw) = value_as_string(right, true) else {
        return Ok(false);
    };

    if matches!(operation, "regex" | "notRegex") {
        let re = RegexBuilder::new(&r_raw)
            .case_insensitive(!case_sensitive)
            .build()
            .map_err(|e| NodelessError::NodeExecution {
                node_name: node_name.to_string(),
                message: format!("Invalid regex '{r_raw}': {e}"),
            })?;
        let matched = re.is_match(&l_raw);
        return Ok(if operation == "notRegex" {
            !matched
        } else {
            matched
        });
    }

    let (l, r) = if case_sensitive {
        (l_raw, r_raw)
    } else {
        (l_raw.to_lowercase(), r_raw.to_lowercase())
    };

    match operation {
        "equals" => Ok(l == r),
        "notEquals" => Ok(l != r),
        "contains" => Ok(l.contains(&r)),
        "notContains" => Ok(!l.contains(&r)),
        "startsWith" => Ok(l.starts_with(&r)),
        "endsWith" => Ok(l.ends_with(&r)),
        other => Err(NodelessError::NodeExecution {
            node_name: node_name.to_string(),
            message: format!("Unsupported string operation '{other}'"),
        }),
    }
}

fn value_as_string(val: &Value, loose: bool) -> Option<String> {
    match val {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) if loose => Some(n.to_string()),
        Value::Bool(b) if loose => Some(b.to_string()),
        _ => None,
    }
}

fn eval_number_op(
    node_name: &str,
    operation: &str,
    left: &Value,
    right: &Value,
    loose: bool,
) -> Result<bool> {
    let Some(l) = value_as_f64(left, loose) else {
        return Ok(false);
    };
    let Some(r) = value_as_f64(right, true) else {
        return Ok(false);
    };

    match operation {
        "equals" => Ok((l - r).abs() < 1e-9),
        "notEquals" => Ok((l - r).abs() >= 1e-9),
        "gt" => Ok(l > r),
        "gte" => Ok(l >= r),
        "lt" => Ok(l < r),
        "lte" => Ok(l <= r),
        other => Err(NodelessError::NodeExecution {
            node_name: node_name.to_string(),
            message: format!("Unsupported number operation '{other}'"),
        }),
    }
}

fn value_as_f64(val: &Value, loose: bool) -> Option<f64> {
    match val {
        Value::Number(n) => n.as_f64(),
        Value::String(s) if loose => s.trim().parse::<f64>().ok(),
        Value::Bool(b) if loose => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn eval_boolean_op(
    node_name: &str,
    operation: &str,
    left: &Value,
    right: &Value,
    loose: bool,
) -> Result<bool> {
    let Some(l) = value_as_bool(left, loose) else {
        return Ok(false);
    };

    match operation {
        "true" => Ok(l),
        "false" => Ok(!l),
        "equals" => Ok(value_as_bool(right, true).is_some_and(|r| l == r)),
        "notEquals" => Ok(value_as_bool(right, true).is_some_and(|r| l != r)),
        other => Err(NodelessError::NodeExecution {
            node_name: node_name.to_string(),
            message: format!("Unsupported boolean operation '{other}'"),
        }),
    }
}

fn value_as_bool(val: &Value, loose: bool) -> Option<bool> {
    match val {
        Value::Bool(b) => Some(*b),
        Value::String(s) if loose => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
        Value::Number(n) if loose => {
            if n.as_i64() == Some(1) || n.as_f64() == Some(1.0) {
                Some(true)
            } else if n.as_i64() == Some(0) || n.as_f64() == Some(0.0) {
                Some(false)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn eval_array_op(node_name: &str, operation: &str, left: &Value, right: &Value) -> Result<bool> {
    let Value::Array(arr) = left else {
        return Ok(false);
    };

    match operation {
        "contains" => Ok(arr.iter().any(|item| item == right)),
        "notContains" => Ok(!arr.iter().any(|item| item == right)),
        "lengthEquals" | "lengthNotEquals" | "lengthGt" | "lengthGte" | "lengthLt"
        | "lengthLte" => {
            let Some(expected) = value_as_f64(right, true) else {
                return Ok(false);
            };
            let len = arr.len() as f64;
            Ok(match operation {
                "lengthEquals" => (len - expected).abs() < 1e-9,
                "lengthNotEquals" => (len - expected).abs() >= 1e-9,
                "lengthGt" => len > expected,
                "lengthGte" => len >= expected,
                "lengthLt" => len < expected,
                "lengthLte" => len <= expected,
                _ => false,
            })
        }
        other => Err(NodelessError::NodeExecution {
            node_name: node_name.to_string(),
            message: format!("Unsupported array operation '{other}'"),
        }),
    }
}

fn eval_object_op(node_name: &str, operation: &str, left: &Value, right: &Value) -> Result<bool> {
    match operation {
        "equals" => Ok(left == right),
        "notEquals" => Ok(left != right),
        other => Err(NodelessError::NodeExecution {
            node_name: node_name.to_string(),
            message: format!("Unsupported object operation '{other}'"),
        }),
    }
}
