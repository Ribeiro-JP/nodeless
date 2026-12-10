use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, Result};

pub struct ManualTriggerNode;

#[async_trait]
impl NodeExecutor for ManualTriggerNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.manualTrigger"
    }

    fn versions(&self) -> &[f64] {
        &[1.0]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        _input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let items = match ctx.initial_input {
            Some(initial) => initial.to_vec(),
            None => vec![Item::empty()],
        };
        Ok(vec![items])
    }
}
