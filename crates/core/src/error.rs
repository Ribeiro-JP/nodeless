use thiserror::Error;

#[derive(Debug, Error)]
pub enum NodelessError {
    #[error("Invalid workflow JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),

    #[error("Duplicate node name in workflow: '{0}'")]
    DuplicateNodeName(String),

    #[error("Connection from '{from}' references unknown target node '{to}'")]
    UnknownConnectionTarget { from: String, to: String },

    #[error("Connection source '{0}' does not match any node in workflow")]
    UnknownConnectionSource(String),

    #[error("Workflow has no start/trigger node")]
    NoStartNode,

    #[error("Unsupported node '{node_name}' (type='{node_type}', typeVersion={type_version})")]
    UnsupportedNode {
        node_name: String,
        node_type: String,
        type_version: f64,
    },

    #[error("Node '{node_name}' execution failed: {message}")]
    NodeExecution { node_name: String, message: String },

    #[error("Expression evaluation failed in '{expression}': {message}")]
    ExpressionError { expression: String, message: String },

    #[error("Execution aborted after exceeding step limit ({0} steps)")]
    StepLimitExceeded(usize),
}

pub type Result<T> = std::result::Result<T, NodelessError>;
