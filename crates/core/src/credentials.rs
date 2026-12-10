use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CredentialRef {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct CredentialStore {
    entries: HashMap<String, Value>,
}

impl CredentialStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, key: impl Into<String>, value: Value) {
        self.entries.insert(key.into(), value);
    }

    pub fn from_json_str(raw: &str) -> crate::Result<Self> {
        let entries: HashMap<String, Value> = serde_json::from_str(raw)?;
        Ok(Self { entries })
    }

    pub fn resolve(&self, cred_ref: &CredentialRef) -> Option<&Value> {
        self.entries.get(&cred_ref.name).or_else(|| {
            cred_ref
                .id
                .as_deref()
                .and_then(|id| self.entries.get(id))
        })
    }
}
