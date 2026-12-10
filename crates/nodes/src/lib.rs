pub mod manual_trigger;
pub mod no_op;
pub mod set;

use std::sync::Arc;

use nodeless_core::NodeRegistry;

pub use manual_trigger::ManualTriggerNode;
pub use no_op::NoOpNode;
pub use set::SetNode;

pub fn default_registry() -> NodeRegistry {
    let mut registry = NodeRegistry::new();
    registry.register(Arc::new(ManualTriggerNode));
    registry.register(Arc::new(NoOpNode));
    registry.register(Arc::new(SetNode));
    registry
}
