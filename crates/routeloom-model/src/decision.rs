use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::ModelError;
use crate::hash::{compute_rev_hash, RevHash};
use crate::ids::{DecisionId, EntityId};

/// Lifecycle status of a Decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum DecisionStatus {
    #[default]
    Active,
    Superseded,
    Deprecated,
}

/// Single-source authoritative product, ergonomics, or architecture decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Decision {
    pub id: DecisionId,
    pub code: String,
    pub title: String,
    #[serde(default)]
    pub status: DecisionStatus,
    pub statement: String,
    #[serde(default)]
    pub rationale: String,
    #[serde(default)]
    pub alternatives_rejected: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub superseded_by: Option<DecisionId>,
    #[serde(default)]
    pub depends_on: Vec<DecisionId>,
    #[serde(default = "default_origin")]
    pub origin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reviewed_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub rev_hash: RevHash,
    #[serde(default)]
    pub validated_refs: BTreeMap<EntityId, RevHash>,
}

fn default_origin() -> String {
    "human".to_owned()
}

#[derive(Serialize)]
struct DecisionSemanticView<'a> {
    status: DecisionStatus,
    statement: &'a str,
    rationale: &'a str,
    alternatives_rejected: &'a [String],
    superseded_by: Option<&'a DecisionId>,
    depends_on: Vec<&'a DecisionId>,
}

impl Decision {
    /// Computes the semantic `rev_hash` over authoritative fields only.
    ///
    /// Metadata (`code`, `origin`, `reviewed_by`, timestamps, `validated_refs`) is excluded.
    pub fn compute_semantic_hash(&self) -> Result<RevHash, ModelError> {
        let mut sorted_deps: Vec<&DecisionId> = self.depends_on.iter().collect();
        sorted_deps.sort();
        let view = DecisionSemanticView {
            status: self.status,
            statement: &self.statement,
            rationale: &self.rationale,
            alternatives_rejected: &self.alternatives_rejected,
            superseded_by: self.superseded_by.as_ref(),
            depends_on: sorted_deps,
        };
        compute_rev_hash(&view)
    }

    /// Recomputes and stores `self.rev_hash` in place.
    pub fn refresh_rev_hash(&mut self) -> Result<&RevHash, ModelError> {
        self.rev_hash = self.compute_semantic_hash()?;
        Ok(&self.rev_hash)
    }

    /// Normalizes ordering of dependency lists for canonical TOML serialization.
    pub fn normalize(&mut self) {
        self.depends_on.sort();
        self.depends_on.dedup();
    }

    /// Validates structural invariants of this Decision.
    pub fn validate(&self) -> Result<(), ModelError> {
        let expected = self.compute_semantic_hash()?;
        if self.rev_hash != expected {
            return Err(ModelError::InvalidRevHash(format!(
                "{} (expected {expected})",
                self.rev_hash
            )));
        }
        Ok(())
    }
}
