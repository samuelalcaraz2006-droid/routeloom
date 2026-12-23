use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::ModelError;
use crate::hash::{compute_rev_hash, RevHash};
use crate::ids::{EntityId, ObjectId, RuleId, SurfaceId};

/// Normative enforcement strength of a `BusinessRule` (`RM-XXX`).
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    JsonSchema,
    TS,
)]
#[serde(rename_all = "snake_case")]
pub enum RuleSeverity {
    #[default]
    Must,
    Should,
    Info,
}

/// Authoritative business rule (`RM-XXX`) optionally bound to a `DomainObject` and Surfaces.
///
/// Scalar fields precede array/map tables so TOML serialization never triggers `ValueAfterTable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct BusinessRule {
    pub id: RuleId,
    pub code: String,
    pub title: String,
    pub statement: String,
    #[serde(default)]
    pub severity: RuleSeverity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub object_id: Option<ObjectId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub rev_hash: RevHash,
    #[serde(default)]
    pub surface_ids: Vec<SurfaceId>,
    #[serde(default)]
    pub validated_refs: BTreeMap<EntityId, RevHash>,
}

#[derive(Serialize)]
struct BusinessRuleSemanticView<'a> {
    title: &'a str,
    statement: &'a str,
    severity: RuleSeverity,
    object_id: Option<&'a ObjectId>,
    surface_ids: Vec<&'a SurfaceId>,
}

impl BusinessRule {
    /// Computes the semantic `rev_hash` over authoritative rule fields only.
    ///
    /// `surface_ids` are sorted for order-independent hashing. `id`, `code`, `validated_refs`,
    /// and timestamps are excluded.
    pub fn compute_semantic_hash(&self) -> Result<RevHash, ModelError> {
        let mut sorted_surfaces: Vec<&SurfaceId> = self.surface_ids.iter().collect();
        sorted_surfaces.sort();
        sorted_surfaces.dedup();
        let view = BusinessRuleSemanticView {
            title: &self.title,
            statement: &self.statement,
            severity: self.severity,
            object_id: self.object_id.as_ref(),
            surface_ids: sorted_surfaces,
        };
        compute_rev_hash(&view)
    }

    /// Recomputes and stores `self.rev_hash` in place.
    pub fn refresh_rev_hash(&mut self) -> Result<&RevHash, ModelError> {
        self.rev_hash = self.compute_semantic_hash()?;
        Ok(&self.rev_hash)
    }

    /// Normalizes text fields and canonically sorts/deduplicates `surface_ids`.
    pub fn normalize(&mut self) {
        self.code = self.code.trim().to_owned();
        self.title = self.title.trim().to_owned();
        self.statement = self.statement.trim().to_owned();
        self.surface_ids.sort();
        self.surface_ids.dedup();
    }

    /// Validates required business rule invariants.
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.code.trim().is_empty() {
            return Err(ModelError::InvalidRule(format!(
                "business rule `{}` code cannot be empty",
                self.id
            )));
        }
        if self.title.trim().is_empty() {
            return Err(ModelError::InvalidRule(format!(
                "business rule `{}` title cannot be empty",
                self.id
            )));
        }
        if self.statement.trim().is_empty() {
            return Err(ModelError::InvalidRule(format!(
                "business rule `{}` statement cannot be empty",
                self.id
            )));
        }
        Ok(())
    }
}
