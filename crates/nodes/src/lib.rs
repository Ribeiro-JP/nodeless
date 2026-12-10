pub mod conditions;
pub mod http_request;
pub mod if_node;
pub mod manual_trigger;
pub mod no_op;
pub mod set;
pub mod switch;

use std::sync::Arc;

use nodeless_core::NodeRegistry;

pub use http_request::HttpRequestNode;
pub use if_node::IfNode;
pub use manual_trigger::ManualTriggerNode;
pub use no_op::NoOpNode;
pub use set::SetNode;
pub use switch::SwitchNode;

pub fn default_registry() -> NodeRegistry {
    let mut registry = NodeRegistry::new();
    registry.register(Arc::new(ManualTriggerNode));
    registry.register(Arc::new(NoOpNode));
    registry.register(Arc::new(SetNode));
    registry.register(Arc::new(IfNode));
    registry.register(Arc::new(SwitchNode));
    registry.register(Arc::new(HttpRequestNode));
    registry
}
