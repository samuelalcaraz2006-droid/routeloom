use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::ModelError;
use crate::ids::EntityId;

/// Short semantic revision hash: first 8 lowercase hex characters of `blake3`.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(try_from = "String", into = "String")]
#[ts(type = "string")]
pub struct RevHash(#[schemars(with = "String")] String);

impl RevHash {
    /// Returns the 8-character lowercase hex digest.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for RevHash {
    type Error = ModelError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 8
            || !value
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(ModelError::InvalidRevHash(value));
        }
        Ok(Self(value))
    }
}

impl FromStr for RevHash {
    type Err = ModelError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_owned())
    }
}

impl From<RevHash> for String {
    fn from(value: RevHash) -> Self {
        value.0
    }
}

impl fmt::Display for RevHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Computes the deterministic 8-hex-char `blake3` digest of a serializable semantic projection.
///
/// Object keys are sorted recursively to ensure hash stability across runs and platforms.
pub fn compute_rev_hash<T: Serialize>(semantic_view: &T) -> Result<RevHash, ModelError> {
    let mut value = serde_json::to_value(semantic_view)
        .map_err(|e| ModelError::Serialization(e.to_string()))?;
    sort_json_value(&mut value);
    let canonical =
        serde_json::to_vec(&value).map_err(|e| ModelError::Serialization(e.to_string()))?;
    let digest = blake3::hash(&canonical);
    let hex = digest.to_hex();
    RevHash::try_from(hex[..8].to_owned())
}

fn sort_json_value(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<(String, serde_json::Value)> =
                std::mem::take(map).into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            for (k, mut v) in entries {
                sort_json_value(&mut v);
                map.insert(k, v);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                sort_json_value(item);
            }
        }
        _ => {}
    }
}

/// Reason why a dependent entity is computed as "À réconcilier".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum StaleReason {
    TargetSuperseded,
    TargetDeprecated,
    HashMismatch,
}

/// Details of a single out-of-date reference computed in memory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct StaleDetail {
    pub target_id: EntityId,
    pub reason: StaleReason,
    pub validated_rev: RevHash,
    pub current_rev: Option<RevHash>,
}

/// Computed in-memory reconciliation state (never persisted to disk).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum StaleStatus {
    Fresh,
    Stale { reasons: Vec<StaleDetail> },
}
