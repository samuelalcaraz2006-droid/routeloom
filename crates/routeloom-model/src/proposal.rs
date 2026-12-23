use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ids::{DecisionId, ObjectId, PersonaId, ProposalId, SurfaceId};
use crate::rule::RuleSeverity;
use crate::scenario::ScenarioStep;
use crate::surface::{
    Fidelity, OffAppChannel, SurfaceArchetype, SurfaceEdge, SurfaceKind, SurfaceStates,
    SurfaceStatus, WireframeBlock,
};

/// Analysis lens used when emitting a Proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum ProposalLens {
    Explorer,
    Ergonomics,
    Simulator,
    Security,
}

/// Category of quarantined AI or scanner proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum ProposalKind {
    Finding,
    GhostSurface,
    DecisionDraft,
    EdgeProposal,
    ReconcileSuggestion,
    PersonaDraft,
    RuleDraft,
    ScenarioDraft,
    WireframeProposal,
}

/// Review state of a Proposal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum ProposalState {
    #[default]
    Pending,
    Accepted,
    Rejected,
}

/// Target element(s) referenced by a Proposal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ProposalTargetRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub surface_id: Option<SurfaceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub decision_id: Option<DecisionId>,
}

/// Strongly typed structured patch validated before human acceptance (TOML-safe, no null values).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ProposalPatch {
    AddFinding {
        message: String,
    },
    CreateSurface {
        title: String,
        #[serde(default)]
        summary: String,
        kind: SurfaceKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        channel: Option<OffAppChannel>,
        #[serde(default)]
        fidelity: Fidelity,
        #[serde(default)]
        status: SurfaceStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        archetype: Option<SurfaceArchetype>,
    },
    UpdateSurface {
        surface_id: SurfaceId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        summary: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        fidelity: Option<Fidelity>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        archetype: Option<SurfaceArchetype>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        states: Option<SurfaceStates>,
    },
    CreateDecision {
        code: String,
        title: String,
        statement: String,
        #[serde(default)]
        rationale: String,
        #[serde(default)]
        alternatives_rejected: Vec<String>,
        #[serde(default)]
        depends_on: Vec<DecisionId>,
    },
    AddEdge {
        source_surface_id: SurfaceId,
        edge: SurfaceEdge,
    },
    ReconcileSurface {
        surface_id: SurfaceId,
        note: String,
    },
    CreatePersona {
        name: String,
        role: String,
        #[serde(default)]
        plan: String,
        #[serde(default)]
        context: String,
    },
    CreateBusinessRule {
        code: String,
        title: String,
        statement: String,
        #[serde(default)]
        severity: RuleSeverity,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        object_id: Option<ObjectId>,
        #[serde(default)]
        surface_ids: Vec<SurfaceId>,
    },
    CreateScenario {
        code: String,
        title: String,
        #[serde(default)]
        goal: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        persona_id: Option<PersonaId>,
        #[serde(default)]
        steps: Vec<ScenarioStep>,
    },
    UpdateWireframe {
        surface_id: SurfaceId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        archetype: Option<SurfaceArchetype>,
        #[serde(default)]
        blocks: Vec<WireframeBlock>,
    },
}

/// Quarantined suggestion emitted by an AI agent (`local/proposals/` or `staged-proposals/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Proposal {
    pub id: ProposalId,
    pub author: String,
    pub lens: ProposalLens,
    pub kind: ProposalKind,
    pub title: String,
    pub rationale: String,
    #[serde(default)]
    pub state: ProposalState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rejection_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub target_ref: ProposalTargetRef,
    pub patch: ProposalPatch,
}
