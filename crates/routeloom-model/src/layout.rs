use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::ModelError;
use crate::ids::EntityId;

/// Free-form sticky note persisted in `.routeloom/canvas/layout.toml` (excluded from `rev_hash`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct CanvasNote {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub text: String,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub zone: Option<String>,
    pub created_at: String,
}

/// Visual geometry persisted in `.routeloom/canvas/layout.toml` (excluded from `rev_hash`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct CanvasLayout {
    #[serde(default)]
    pub nodes: BTreeMap<EntityId, CanvasNodeLayout>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<CanvasNote>,
}

impl CanvasLayout {
    /// Rejects non-finite coordinates (`NaN`, `±inf`) and empty note identifiers before saving.
    pub fn validate(&self) -> Result<(), ModelError> {
        for (id, node) in &self.nodes {
            if !node.x.is_finite() || !node.y.is_finite() {
                return Err(ModelError::NonFiniteCoordinate(id.to_string()));
            }
        }
        for note in &self.notes {
            if note.id.trim().is_empty() {
                return Err(ModelError::InvalidCanvasNote(
                    "note id cannot be empty".to_owned(),
                ));
            }
            if !note.x.is_finite() || !note.y.is_finite() {
                return Err(ModelError::NonFiniteCoordinate(note.id.clone()));
            }
        }
        Ok(())
    }
}

/// Visual placement and collapse state for a single canvas node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct CanvasNodeLayout {
    pub x: f64,
    pub y: f64,
    #[serde(default = "default_collapsed")]
    pub collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub group: Option<String>,
}

const fn default_collapsed() -> bool {
    true
}
