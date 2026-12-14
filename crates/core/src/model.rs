use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::credentials::CredentialRef;
use crate::error::Result;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workflow {
    #[serde(default)]
    pub name: Option<String>,
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub connections: HashMap<String, NodeConnections>,
    #[serde(default)]
    pub settings: WorkflowSettings,
}

impl Workflow {
    pub fn from_json_str(input: &str) -> Result<Self> {
        Ok(serde_json::from_str(input)?)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: String,
    #[serde(rename = "typeVersion")]
    pub type_version: f64,
    #[serde(default)]
    pub position: [f64; 2],
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub parameters: Value,
    #[serde(default)]
    pub credentials: HashMap<String, CredentialRef>,
    #[serde(rename = "continueOnFail", default)]
    pub continue_on_fail: bool,
    #[serde(rename = "onError", default)]
    pub on_error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NodeConnections {
    #[serde(default, deserialize_with = "deserialize_main_connections")]
    pub main: Vec<Vec<ConnectionTarget>>,
}

fn deserialize_main_connections<'de, D>(
    deserializer: D,
) -> std::result::Result<Vec<Vec<ConnectionTarget>>, D::Error>
where
    D: Deserializer<'de>,
{
    let slots = Vec::<Option<Vec<ConnectionTarget>>>::deserialize(deserializer)?;
    Ok(slots.into_iter().map(Option::unwrap_or_default).collect())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectionTarget {
    pub node: String,
    #[serde(rename = "type")]
    pub conn_type: String,
    #[serde(default)]
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowSettings {
    #[serde(rename = "executionOrder", default = "default_execution_order")]
    pub execution_order: String,
}

impl Default for WorkflowSettings {
    fn default() -> Self {
        Self {
            execution_order: default_execution_order(),
        }
    }
}

fn default_execution_order() -> String {
    "v1".to_string()
}
