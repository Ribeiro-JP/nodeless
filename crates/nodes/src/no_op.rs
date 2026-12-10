use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, Result};

pub struct NoOpNode;

#[async_trait]
impl NodeExecutor for NoOpNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.noOp"
    }

    fn versions(&self) -> &[f64] {
        &[1.0]
    }

    async fn execute(
        &self,
        _ctx: &NodeContext<'_>,
        input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        Ok(vec![input.into_iter().next().unwrap_or_default()])
    }
}
