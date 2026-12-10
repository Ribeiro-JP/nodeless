use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, Result};
use serde_json::Value;

use crate::conditions::evaluate_filter;

pub struct IfNode;

#[async_trait]
impl NodeExecutor for IfNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.if"
    }

    fn versions(&self) -> &[f64] {
        &[2.0, 2.1, 2.2, 2.3]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let items = input.into_iter().next().unwrap_or_default();
        if items.is_empty() {
            return Ok(vec![Vec::new(), Vec::new()]);
        }

        let filter = ctx
            .node
            .parameters
            .get("conditions")
            .unwrap_or(&Value::Null);
        let mut true_items = Vec::new();
        let mut false_items = Vec::new();

        for (idx, item) in items.iter().enumerate() {
            let out_item = Item::with_paired_item(item.json.clone(), idx);
            if evaluate_filter(filter, ctx, &items, idx)? {
                true_items.push(out_item);
            } else {
                false_items.push(out_item);
            }
        }

        Ok(vec![true_items, false_items])
    }
}
