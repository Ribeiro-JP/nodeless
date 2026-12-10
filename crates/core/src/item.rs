use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub json: Value,
    #[serde(rename = "pairedItem", skip_serializing_if = "Option::is_none")]
    pub paired_item: Option<usize>,
}

impl Item {
    pub fn new(json: Value) -> Self {
        Self {
            json,
            paired_item: None,
        }
    }

    pub fn empty() -> Self {
        Self {
            json: Value::Object(Map::new()),
            paired_item: None,
        }
    }

    pub fn with_paired_item(json: Value, paired_item: usize) -> Self {
        Self {
            json,
            paired_item: Some(paired_item),
        }
    }
}
