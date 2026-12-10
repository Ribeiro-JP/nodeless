pub mod conditions;
pub mod if_node;
pub mod manual_trigger;
pub mod no_op;
pub mod set;
pub mod switch;

use std::sync::Arc;

use nodeless_core::NodeRegistry;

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
    registry
}
