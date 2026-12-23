use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::ModelError;
use crate::hash::{compute_rev_hash, RevHash};
use crate::ids::{EntityId, PersonaId, ScenarioId, SurfaceId};
use crate::surface::SurfaceStateKey;

const fn default_step_state() -> SurfaceStateKey {
    SurfaceStateKey::Normal
}

/// Ordered step in a human-paced usage Scenario / Walkthrough.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ScenarioStep {
    pub surface_id: SurfaceId,
    #[serde(default = "default_step_state")]
    pub state: SurfaceStateKey,
    pub action: String,
    #[serde(default)]
    pub expected_outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub friction_note: Option<String>,
}

/// Usage Scenario connecting a Persona to an ordered sequence of Surface steps.
///
/// Scalar fields precede array/map tables so TOML serialization never triggers `ValueAfterTable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Scenario {
    pub id: ScenarioId,
    pub code: String,
    pub title: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub persona_id: Option<PersonaId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub rev_hash: RevHash,
    #[serde(default)]
    pub steps: Vec<ScenarioStep>,
    #[serde(default)]
    pub validated_refs: BTreeMap<EntityId, RevHash>,
}

#[derive(Serialize)]
struct ScenarioSemanticView<'a> {
    title: &'a str,
    goal: &'a str,
    persona_id: Option<&'a PersonaId>,
    steps: &'a [ScenarioStep],
}

impl Scenario {
    /// Computes the semantic `rev_hash` over authoritative scenario fields only.
    ///
    /// Step ordering is semantically significant. `id`, `code`, `validated_refs`, and timestamps
    /// are excluded.
    pub fn compute_semantic_hash(&self) -> Result<RevHash, ModelError> {
        let view = ScenarioSemanticView {
            title: &self.title,
            goal: &self.goal,
            persona_id: self.persona_id.as_ref(),
            steps: &self.steps,
        };
        compute_rev_hash(&view)
    }

    /// Recomputes and stores `self.rev_hash` in place.
    pub fn refresh_rev_hash(&mut self) -> Result<&RevHash, ModelError> {
        self.rev_hash = self.compute_semantic_hash()?;
        Ok(&self.rev_hash)
    }

    /// Normalizes scenario text fields while preserving step order.
    pub fn normalize(&mut self) {
        self.code = self.code.trim().to_owned();
        self.title = self.title.trim().to_owned();
        self.goal = self.goal.trim().to_owned();
        for step in &mut self.steps {
            step.action = step.action.trim().to_owned();
            step.expected_outcome = step.expected_outcome.trim().to_owned();
            if let Some(note) = &mut step.friction_note {
                let trimmed = note.trim();
                if trimmed.is_empty() {
                    step.friction_note = None;
                } else {
                    *note = trimmed.to_owned();
                }
            }
        }
    }

    /// Validates required scenario invariants.
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.code.trim().is_empty() {
            return Err(ModelError::InvalidScenario(format!(
                "scenario `{}` code cannot be empty",
                self.id
            )));
        }
        if self.title.trim().is_empty() {
            return Err(ModelError::InvalidScenario(format!(
                "scenario `{}` title cannot be empty",
                self.id
            )));
        }
        Ok(())
    }
}
