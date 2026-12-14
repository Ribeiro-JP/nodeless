use std::collections::HashMap;

use serde_json::Value;

use crate::{Item, Result, RunData};

pub struct EvalContext<'a> {
    pub items: &'a [Item],
    pub item_index: usize,
    pub run_data: &'a RunData,
    pub env: Option<&'a HashMap<String, String>>,
    pub current_node: Option<&'a str>,
    pub node_parents: Option<&'a HashMap<String, String>>,
}

pub trait ExprEvaluator: Send + Sync {
    fn eval_value(&self, value: &Value, ctx: &EvalContext<'_>) -> Result<Value>;

    fn eval_script(&self, _code: &str, _ctx: &EvalContext<'_>) -> Result<Value> {
        Err(crate::NodelessError::ExpressionError {
            expression: "<script>".to_string(),
            message: "Script execution is not supported by this evaluator".to_string(),
        })
    }
}
