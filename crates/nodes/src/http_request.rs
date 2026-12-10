use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, Result};

pub struct HttpRequestNode;

#[async_trait]
impl NodeExecutor for HttpRequestNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.httpRequest"
    }

    fn versions(&self) -> &[f64] {
        // Stub para fase Red: versões 4.x serão habilitadas na Etapa 6b
        &[]
    }

    async fn execute(
        &self,
        _ctx: &NodeContext<'_>,
        _input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        todo!("HttpRequestNode::execute")
    }
}
