pub mod code;
pub mod conditions;
pub mod http_request;
pub mod if_node;
pub mod manual_trigger;
pub mod merge;
pub mod no_op;
pub mod set;
pub mod switch;
pub mod triggers;

use std::sync::Arc;

use nodeless_core::NodeRegistry;

pub use code::CodeNode;
pub use http_request::HttpRequestNode;
pub use if_node::IfNode;
pub use manual_trigger::ManualTriggerNode;
pub use merge::MergeNode;
pub use no_op::NoOpNode;
pub use set::SetNode;
pub use switch::SwitchNode;
pub use triggers::{ExecuteWorkflowTriggerNode, ScheduleTriggerNode, WebhookNode};

pub fn default_registry() -> NodeRegistry {
    let mut registry = NodeRegistry::new();
    registry.register(Arc::new(ManualTriggerNode));
    registry.register(Arc::new(NoOpNode));
    registry.register(Arc::new(SetNode));
    registry.register(Arc::new(IfNode));
    registry.register(Arc::new(SwitchNode));
    registry.register(Arc::new(HttpRequestNode));
    registry.register(Arc::new(CodeNode));
    registry.register(Arc::new(MergeNode));
    registry.register(Arc::new(WebhookNode));
    registry.register(Arc::new(ScheduleTriggerNode));
    registry.register(Arc::new(ExecuteWorkflowTriggerNode));
    registry
}
