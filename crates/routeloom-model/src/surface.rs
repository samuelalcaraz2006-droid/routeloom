use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::ModelError;
use crate::hash::{compute_rev_hash, RevHash};
use crate::ids::{EntityId, ObjectId, PersonaId, RelativePath, SurfaceId};

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_false(value: &bool) -> bool {
    !*value
}

/// Container kind represented by a Surface card on the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceKind {
    Page,
    Drawer,
    Modal,
    Command,
    OffApp,
}

/// Communication channel required for `off_app` surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum OffAppChannel {
    Email,
    Notification,
    Webhook,
    Billing,
}

/// Progressive fidelity level of a Surface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum Fidelity {
    #[default]
    Intention,
    Wireframe,
    LiveMockup,
    Shipped,
}

/// Existence status of a Surface relative to the codebase.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceStatus {
    #[default]
    Ghost,
    Sandbox,
    Existing,
    Deprecated,
}

/// Ergonomic archetype used to load targeted empathy criteria.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceArchetype {
    Editor,
    Dashboard,
    BulkList,
    ConfirmModal,
    Settings,
}

/// Coverage level of a Surface state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum StateCoverage {
    #[default]
    Missing,
    Draft,
    Covered,
    Na,
}

/// Named sub-states owned by a Surface card.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceStateKey {
    Normal,
    Empty,
    Loading,
    Error,
    Unauthorized,
}

/// Origin of a `CodeBinding`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "kebab-case")]
pub enum BindingOrigin {
    ScannerNextjs,
    ScannerEmail,
    Manual,
}

/// Match confidence of a `CodeBinding`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
pub enum BindingConfidence {
    Exact,
    Heuristic,
    Manual,
}

/// Link between a conceptual Surface and an implementation file in the target repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct CodeBinding {
    pub route_pattern: String,
    pub entry_file: RelativePath,
    pub fingerprint: String,
    pub origin: BindingOrigin,
    pub confidence: BindingConfidence,
}

/// Coverage summary for the five canonical UI states.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct SurfaceStates {
    #[serde(default)]
    pub normal: StateCoverage,
    #[serde(default)]
    pub empty: StateCoverage,
    #[serde(default)]
    pub loading: StateCoverage,
    #[serde(default)]
    pub error: StateCoverage,
    #[serde(default)]
    pub unauthorized: StateCoverage,
}

/// Semantic kind of relationship between two Surfaces.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    Navigation,
    NavigationChrome,
    DataImpact,
    ErgonomicProposal,
}

/// Directed edge from a Surface to another Surface.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
pub struct SurfaceEdge {
    pub target_id: SurfaceId,
    pub kind: EdgeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub trigger: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from_state: Option<SurfaceStateKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub to_state: Option<SurfaceStateKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preserves_context: Option<bool>,
}

/// Reading priority of a semantic wireframe block.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
pub enum ReadingPriority {
    P1,
    P2,
    P3,
}

/// Low-fidelity semantic wireframe block enriched with graph provenance (`Page IA`).
///
/// All new fields are optional scalars/primitive arrays so existing TOML files stay valid and
/// never trigger `ValueAfterTable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct WireframeBlock {
    pub block_type: String,
    pub label: String,
    pub intent: String,
    pub priority: ReadingPriority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub constraint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub placement: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub target_surface_id: Option<SurfaceId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graph_refs: Vec<EntityId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_for_personas: Vec<PersonaId>,
}

/// Semantic wireframe specification attached to a Surface (optional in V0.1).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct WireframeSpec {
    #[serde(default)]
    pub blocks: Vec<WireframeBlock>,
}

/// Real-world field signal attached to a Surface (support ticket, analytics, error telemetry).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
pub struct SurfaceSignal {
    pub id: String,
    pub source: String,
    pub severity: String,
    pub summary: String,
    pub count: u32,
}

/// Automated DOM/viewport probe finding attached to a Surface.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
pub struct DomProbeFinding {
    pub viewport: String,
    pub kind: String,
    pub selector: String,
    pub severity: String,
    pub message: String,
}

/// Full interaction container represented as one node on the RouteLoom canvas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Surface {
    pub id: SurfaceId,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub kind: SurfaceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub channel: Option<OffAppChannel>,
    #[serde(default)]
    pub fidelity: Fidelity,
    #[serde(default)]
    pub status: SurfaceStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub archetype: Option<SurfaceArchetype>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub zone: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub external_entry: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub object_refs: Vec<ObjectId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub direct_object_refs: Vec<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub replaces_surface_id: Option<SurfaceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub code_binding: Option<CodeBinding>,
    #[serde(default)]
    pub states: SurfaceStates,
    #[serde(default)]
    pub edges: Vec<SurfaceEdge>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signals: Vec<SurfaceSignal>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dom_probe_findings: Vec<DomProbeFinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub wireframe: Option<WireframeSpec>,
    #[serde(default)]
    pub validated_refs: BTreeMap<EntityId, RevHash>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub rev_hash: RevHash,
}

#[derive(Serialize)]
struct SurfaceSemanticView<'a> {
    title: &'a str,
    summary: &'a str,
    kind: SurfaceKind,
    channel: Option<OffAppChannel>,
    fidelity: Fidelity,
    status: SurfaceStatus,
    archetype: Option<SurfaceArchetype>,
    states: &'a SurfaceStates,
    edges: Vec<&'a SurfaceEdge>,
    wireframe: Option<&'a WireframeSpec>,
}

impl Surface {
    /// Computes the semantic `rev_hash` over authoritative product fields only.
    ///
    /// `id`, `code_binding`, timestamps, `validated_refs`, and visual layout are excluded.
    pub fn compute_semantic_hash(&self) -> Result<RevHash, ModelError> {
        let mut sorted_edges: Vec<&SurfaceEdge> = self.edges.iter().collect();
        sorted_edges.sort();
        let view = SurfaceSemanticView {
            title: &self.title,
            summary: &self.summary,
            kind: self.kind,
            channel: self.channel,
            fidelity: self.fidelity,
            status: self.status,
            archetype: self.archetype,
            states: &self.states,
            edges: sorted_edges,
            wireframe: self.wireframe.as_ref(),
        };
        compute_rev_hash(&view)
    }

    /// Recomputes and stores `self.rev_hash` in place.
    pub fn refresh_rev_hash(&mut self) -> Result<&RevHash, ModelError> {
        self.rev_hash = self.compute_semantic_hash()?;
        Ok(&self.rev_hash)
    }

    /// Normalizes ordering of edges and object references for deterministic serialization.
    pub fn normalize(&mut self) {
        self.edges.sort();
        self.edges.dedup();
        self.object_refs.sort();
        self.object_refs.dedup();
        self.direct_object_refs.sort();
        self.direct_object_refs.dedup();
    }

    /// Validates domain invariants (e.g. `off_app` surfaces must specify a channel).
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.kind == SurfaceKind::OffApp && self.channel.is_none() {
            return Err(ModelError::MissingOffAppChannel(self.id.to_string()));
        }
        Ok(())
    }
}
