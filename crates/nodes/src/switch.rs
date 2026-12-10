use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, NodelessError, Result};
use serde_json::Value;

use crate::conditions::evaluate_filter;

pub struct SwitchNode;

enum FallbackTarget {
    None,
    Extra,
    Index(usize),
}

#[async_trait]
impl NodeExecutor for SwitchNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.switch"
    }

    fn versions(&self) -> &[f64] {
        &[3.0, 3.1, 3.2, 3.3]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let items = input.into_iter().next().unwrap_or_default();
        let params = &ctx.node.parameters;
        let mode = params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("rules");

        match mode {
            "rules" => execute_rules_mode(ctx, params, &items),
            "expression" => execute_expression_mode(ctx, params, &items),
            other => Err(NodelessError::NodeExecution {
                node_name: ctx.node.name.clone(),
                message: format!("Unsupported Switch mode: '{other}'"),
            }),
        }
    }
}

fn execute_rules_mode(
    ctx: &NodeContext<'_>,
    params: &Value,
    items: &[Item],
) -> Result<Vec<Vec<Item>>> {
    let rules = params
        .get("rules")
        .and_then(|r| r.get("values"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let options = params.get("options").and_then(Value::as_object);
    let all_matching = options
        .and_then(|o| o.get("allMatchingOutputs"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let fallback = match options.and_then(|o| o.get("fallbackOutput")) {
        None | Some(Value::Null) => FallbackTarget::None,
        Some(Value::String(s)) if s == "none" => FallbackTarget::None,
        Some(Value::String(s)) if s == "extra" => FallbackTarget::Extra,
        Some(Value::String(s)) => {
            let idx = s
                .trim()
                .parse::<usize>()
                .map_err(|_| NodelessError::NodeExecution {
                    node_name: ctx.node.name.clone(),
                    message: format!("Invalid fallbackOutput '{s}'"),
                })?;
            FallbackTarget::Index(idx)
        }
        Some(Value::Number(n)) => {
            let idx = n
                .as_u64()
                .and_then(|u| usize::try_from(u).ok())
                .ok_or_else(|| NodelessError::NodeExecution {
                    node_name: ctx.node.name.clone(),
                    message: format!("Invalid numeric fallbackOutput '{n}'"),
                })?;
            FallbackTarget::Index(idx)
        }
        Some(other) => {
            return Err(NodelessError::NodeExecution {
                node_name: ctx.node.name.clone(),
                message: format!("Unsupported fallbackOutput value: {other}"),
            });
        }
    };

    let num_outputs = match fallback {
        FallbackTarget::None => rules.len(),
        FallbackTarget::Extra => rules.len() + 1,
        FallbackTarget::Index(idx) => rules.len().max(idx + 1),
    };
    let mut outputs = vec![Vec::new(); num_outputs];

    for (item_idx, item) in items.iter().enumerate() {
        let mut matched_any = false;

        for (rule_idx, rule) in rules.iter().enumerate() {
            let filter = rule.get("conditions").unwrap_or(rule);
            if evaluate_filter(filter, ctx, items, item_idx)? {
                outputs[rule_idx].push(Item::with_paired_item(item.json.clone(), item_idx));
                matched_any = true;
                if !all_matching {
                    break;
                }
            }
        }

        if !matched_any {
            match fallback {
                FallbackTarget::None => {}
                FallbackTarget::Extra => {
                    outputs[rules.len()].push(Item::with_paired_item(item.json.clone(), item_idx));
                }
                FallbackTarget::Index(idx) => {
                    outputs[idx].push(Item::with_paired_item(item.json.clone(), item_idx));
                }
            }
        }
    }

    Ok(outputs)
}

fn execute_expression_mode(
    ctx: &NodeContext<'_>,
    params: &Value,
    items: &[Item],
) -> Result<Vec<Vec<Item>>> {
    let num_outputs = params
        .get("numberOutputs")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| NodelessError::NodeExecution {
            node_name: ctx.node.name.clone(),
            message: "Switch expression mode requires valid 'numberOutputs'".to_string(),
        })?;

    let output_expr = params.get("output").unwrap_or(&Value::Null);
    let mut outputs = vec![Vec::new(); num_outputs];

    for (item_idx, item) in items.iter().enumerate() {
        let val = ctx.eval_value(output_expr, items, item_idx)?;
        let out_idx = parse_output_index(&val).ok_or_else(|| NodelessError::NodeExecution {
            node_name: ctx.node.name.clone(),
            message: format!("Switch output expression evaluated to non-index value: {val}"),
        })?;

        if out_idx >= num_outputs {
            return Err(NodelessError::NodeExecution {
                node_name: ctx.node.name.clone(),
                message: format!(
                    "Switch output index {out_idx} out of range (numberOutputs={num_outputs})"
                ),
            });
        }

        outputs[out_idx].push(Item::with_paired_item(item.json.clone(), item_idx));
    }

    Ok(outputs)
}

fn parse_output_index(val: &Value) -> Option<usize> {
    match val {
        Value::Number(n) => n.as_u64().and_then(|u| usize::try_from(u).ok()),
        Value::String(s) => s.trim().parse::<usize>().ok(),
        _ => None,
    }
}
