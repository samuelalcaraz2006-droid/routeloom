//! Canonical domain model, ULID identifiers, `rev_hash` calculation,
//! and schema/type contract exports for RouteLoom.

pub mod decision;
pub mod design;
pub mod error;
pub mod hash;
pub mod ids;
pub mod layout;
pub mod manifest;
pub mod object;
pub mod persona;
pub mod proposal;
pub mod protocol;
pub mod rule;
pub mod scenario;
pub mod surface;
pub mod tracker;

use std::collections::BTreeMap;

use schemars::schema::RootSchema;
use schemars::schema_for;

pub use decision::{Decision, DecisionStatus};
pub use design::{
    ApprovedRegistryEntry, ArtDirectionBrief, DesignComponentRef, DesignContract, DesignToken,
    DesignTokenCategory, ExpressivenessLevel, MotionProfile,
};
pub use error::ModelError;
pub use hash::{compute_rev_hash, RevHash, StaleDetail, StaleReason, StaleStatus};
pub use ids::{
    DecisionId, EntityId, ObjectId, PersonaId, ProjectId, ProposalId, RelativePath, RuleId,
    ScenarioId, SurfaceId,
};
pub use layout::{CanvasLayout, CanvasNodeLayout, CanvasNote};
pub use manifest::{
    AiConfig, BackendScannerConfig, DesignScannerConfig, Manifest, McpDefaultMode, NetworkPolicy,
    NextjsScannerConfig, ProjectMeta, ScannersConfig, SecurityConfig, SqlScannerConfig,
    TrackersConfig,
};
pub use object::{
    ApiEndpointAudit, DomainObject, LifecycleTransition, ObjectField, ObjectLifecycle,
    RlsPermissions, SqlPolicySummary,
};
pub use persona::{
    ErrorCost, FieldConstraints, Persona, PersonaAccessLevel, TechComfort, UsageFrequency,
};
pub use proposal::{
    Proposal, ProposalKind, ProposalLens, ProposalPatch, ProposalState, ProposalTargetRef,
};
pub use protocol::{
    AgentOpsMetrics, AgentOpsRun, ApiEndpointSummary, AuditActionItem, AuditAxisScore, AuditReport,
    BlastRadiusReport, CompiledBundle, ContextItem, ContextPriority, ContractVerifyReport,
    ContrastCheckResult, DaemonEvent, DiagnosticCode, DiagnosticItem, DiagnosticReport,
    DiagnosticSeverity, EntityStatusSummary, ExternalAuditFinding, ExternalAuditFormat,
    ExternalToolRunOutcome, ExternalToolStatus, FeatureImplementationContract,
    FeatureReadinessSummary, FeatureSlicePlan, FocusedContextPack, GeneratedTicket,
    GraphDiffReport, GuidanceProfile, ImpactedNode, MacroDecisionEntry, MacroIndexPack,
    MacroObjectEntry, MacroPersonaEntry, MacroRuleEntry, MacroScenarioEntry, MacroSurfaceEntry,
    MigrationLintFinding, PageCognitiveBudget, PageGrillQuestion, PageIaBlueprint,
    PageImplementationContract, PageObjectRanking, PageObjectRole, PagePersonaPreview,
    ProposalDuelRequest, RatchetReport, RatchetViolation, RedesignParityReport, SliceWave,
    TaskTier, UserPreferences, WaveDigestItem,
};
pub use rule::{BusinessRule, RuleSeverity};
pub use scenario::{Scenario, ScenarioStep};
pub use surface::{
    BindingConfidence, BindingOrigin, CodeBinding, DomProbeFinding, EdgeKind, Fidelity,
    OffAppChannel, ReadingPriority, StateCoverage, Surface, SurfaceArchetype, SurfaceEdge,
    SurfaceKind, SurfaceSignal, SurfaceStateKey, SurfaceStates, SurfaceStatus, WireframeBlock,
    WireframeSpec,
};
pub use tracker::{TrackerLink, TrackerLinksFile, TrackerProvider, TrackerTicketStatus};

/// Current canonical schema version written to `.routeloom/manifest.toml`.
pub const SCHEMA_VERSION: u32 = 1;

/// Returns every canonical V1 JSON Schema keyed by base filename (without `.schema.json`).
#[must_use]
pub fn all_json_schemas() -> BTreeMap<&'static str, RootSchema> {
    BTreeMap::from([
        ("manifest", schema_for!(Manifest)),
        ("decision", schema_for!(Decision)),
        ("surface", schema_for!(Surface)),
        ("layout", schema_for!(CanvasLayout)),
        ("proposal", schema_for!(Proposal)),
        ("persona", schema_for!(Persona)),
        ("scenario", schema_for!(Scenario)),
        ("rule", schema_for!(BusinessRule)),
        ("object", schema_for!(DomainObject)),
        ("tracker-links", schema_for!(TrackerLinksFile)),
        ("compiled-bundle", schema_for!(CompiledBundle)),
        ("macro-index-pack", schema_for!(MacroIndexPack)),
        ("focused-context-pack", schema_for!(FocusedContextPack)),
        ("blast-radius-report", schema_for!(BlastRadiusReport)),
        ("diagnostic-report", schema_for!(DiagnosticReport)),
        ("daemon-event", schema_for!(DaemonEvent)),
        ("page-ia-blueprint", schema_for!(PageIaBlueprint)),
        ("design-contract", schema_for!(DesignContract)),
        (
            "approved-registry-entry",
            schema_for!(ApprovedRegistryEntry),
        ),
        ("redesign-parity-report", schema_for!(RedesignParityReport)),
        (
            "page-implementation-contract",
            schema_for!(PageImplementationContract),
        ),
        (
            "feature-readiness-summary",
            schema_for!(FeatureReadinessSummary),
        ),
        (
            "feature-implementation-contract",
            schema_for!(FeatureImplementationContract),
        ),
        ("audit-report", schema_for!(AuditReport)),
        ("graph-diff-report", schema_for!(GraphDiffReport)),
        ("user-preferences", schema_for!(UserPreferences)),
        ("wave-digest-item", schema_for!(WaveDigestItem)),
        ("contract-verify-report", schema_for!(ContractVerifyReport)),
        ("ratchet-report", schema_for!(RatchetReport)),
        ("feature-slice-plan", schema_for!(FeatureSlicePlan)),
        ("agent-ops-metrics", schema_for!(AgentOpsMetrics)),
        ("external-audit-finding", schema_for!(ExternalAuditFinding)),
        ("external-tool-status", schema_for!(ExternalToolStatus)),
        (
            "external-tool-run-outcome",
            schema_for!(ExternalToolRunOutcome),
        ),
    ])
}
