use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::ModelError;
use crate::hash::{compute_rev_hash, RevHash};
use crate::ids::{EntityId, PersonaId, SurfaceId};

/// Expected frequency with which a Persona uses the product.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum UsageFrequency {
    Daily,
    #[default]
    Weekly,
    Occasional,
}

/// Self-estimated comfort level with technical interfaces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum TechComfort {
    Low,
    #[default]
    Medium,
    High,
}

/// Business or emotional cost when a Persona encounters an error.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCost {
    Low,
    #[default]
    Medium,
    High,
}

/// Visibility / access level applied when previewing the canvas through a Persona lens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum PersonaAccessLevel {
    #[default]
    Allowed,
    Restricted,
    Paid,
    Blocked,
}

/// Real-world field constraints affecting how a Persona interacts with the product.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct FieldConstraints {
    pub device: String,
    pub environment: String,
    pub network: String,
    pub time_pressure: String,
    pub min_touch_target_px: u16,
    pub require_aaa_contrast: bool,
    pub offline_retry_required: bool,
}

/// Canonical Persona / Role archetype used for the canvas lens and usage scenarios.
///
/// Scalar fields precede map tables so TOML serialization never triggers `ValueAfterTable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Persona {
    pub id: PersonaId,
    pub name: String,
    pub role: String,
    #[serde(default)]
    pub plan: String,
    #[serde(default)]
    pub context: String,
    #[serde(default)]
    pub frequency: UsageFrequency,
    #[serde(default)]
    pub tech_comfort: TechComfort,
    #[serde(default)]
    pub error_cost: ErrorCost,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub rev_hash: RevHash,
    #[serde(default)]
    pub surface_access: BTreeMap<SurfaceId, PersonaAccessLevel>,
    #[serde(default)]
    pub validated_refs: BTreeMap<EntityId, RevHash>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub field_constraints: Option<FieldConstraints>,
}

#[derive(Serialize)]
struct PersonaSemanticView<'a> {
    name: &'a str,
    role: &'a str,
    plan: &'a str,
    context: &'a str,
    frequency: UsageFrequency,
    tech_comfort: TechComfort,
    error_cost: ErrorCost,
    surface_access: &'a BTreeMap<SurfaceId, PersonaAccessLevel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    field_constraints: Option<&'a FieldConstraints>,
}

impl Persona {
    /// Computes the semantic `rev_hash` over authoritative persona fields only.
    ///
    /// `id`, `validated_refs`, and timestamps are excluded.
    pub fn compute_semantic_hash(&self) -> Result<RevHash, ModelError> {
        let view = PersonaSemanticView {
            name: &self.name,
            role: &self.role,
            plan: &self.plan,
            context: &self.context,
            frequency: self.frequency,
            tech_comfort: self.tech_comfort,
            error_cost: self.error_cost,
            surface_access: &self.surface_access,
            field_constraints: self.field_constraints.as_ref(),
        };
        compute_rev_hash(&view)
    }

    /// Recomputes and stores `self.rev_hash` in place.
    pub fn refresh_rev_hash(&mut self) -> Result<&RevHash, ModelError> {
        self.rev_hash = self.compute_semantic_hash()?;
        Ok(&self.rev_hash)
    }

    /// Normalizes persona text fields for deterministic storage.
    pub fn normalize(&mut self) {
        self.name = self.name.trim().to_owned();
        self.role = self.role.trim().to_owned();
        self.plan = self.plan.trim().to_owned();
        self.context = self.context.trim().to_owned();
    }

    /// Validates required persona invariants.
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.name.trim().is_empty() {
            return Err(ModelError::InvalidPersona(format!(
                "persona `{}` name cannot be empty",
                self.id
            )));
        }
        if self.role.trim().is_empty() {
            return Err(ModelError::InvalidPersona(format!(
                "persona `{}` role cannot be empty",
                self.id
            )));
        }
        Ok(())
    }

    /// Returns the access level for `surface_id` (defaults to [`PersonaAccessLevel::Allowed`]).
    #[must_use]
    pub fn access_for(&self, surface_id: &SurfaceId) -> PersonaAccessLevel {
        self.surface_access
            .get(surface_id)
            .copied()
            .unwrap_or(PersonaAccessLevel::Allowed)
    }
}
