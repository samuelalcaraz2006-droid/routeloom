use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::decision::DecisionStatus;
use crate::hash::StaleStatus;
use crate::ids::{
    DecisionId, EntityId, ObjectId, PersonaId, ProposalId, RuleId, ScenarioId, SurfaceId,
};
use crate::persona::PersonaAccessLevel;
use crate::rule::RuleSeverity;
use crate::surface::{Fidelity, SurfaceArchetype, SurfaceStateKey, SurfaceStatus, WireframeBlock};

/// Entry for a Surface in the N1 macro context pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MacroSurfaceEntry {
    pub id: SurfaceId,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub route_pattern: Option<String>,
    pub fidelity: Fidelity,
    pub status: SurfaceStatus,
    pub missing_states: Vec<SurfaceStateKey>,
    pub stale: bool,
}

/// Entry for an active Decision in the N1 macro context pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MacroDecisionEntry {
    pub id: DecisionId,
    pub code: String,
    pub title: String,
    pub status: DecisionStatus,
    pub stale: bool,
}

/// Entry for a Persona in the N1 macro context pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MacroPersonaEntry {
    pub id: PersonaId,
    pub name: String,
    pub role: String,
    pub plan: String,
}

/// Entry for a usage Scenario in the N1 macro context pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MacroScenarioEntry {
    pub id: ScenarioId,
    pub code: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub persona_id: Option<PersonaId>,
    pub step_count: usize,
    pub stale: bool,
}

/// Entry for a `BusinessRule` (`RM-XXX`) in the N1 macro context pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MacroRuleEntry {
    pub id: RuleId,
    pub code: String,
    pub title: String,
    pub severity: RuleSeverity,
    pub stale: bool,
}

/// Entry for a `DomainObject` in the N1 macro context pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MacroObjectEntry {
    pub id: ObjectId,
    pub name: String,
    pub rls_persona_count: usize,
    pub stale: bool,
}

/// Level-1 ultra-light macro index pack (`<= 2 000` tokens target).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MacroIndexPack {
    pub surfaces: Vec<MacroSurfaceEntry>,
    pub active_decisions: Vec<MacroDecisionEntry>,
    #[serde(default)]
    pub personas: Vec<MacroPersonaEntry>,
    #[serde(default)]
    pub scenarios: Vec<MacroScenarioEntry>,
    #[serde(default)]
    pub rules: Vec<MacroRuleEntry>,
    #[serde(default)]
    pub objects: Vec<MacroObjectEntry>,
    pub stale_count: usize,
    pub missing_ref_count: usize,
    pub estimated_tokens: usize,
}

/// Priority bucket used when assembling a focused N2 context pack.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
pub enum ContextPriority {
    P1,
    P2,
    P3,
}

/// Single item embedded inside a Level-2 focused context pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ContextItem {
    pub id: EntityId,
    pub priority: ContextPriority,
    pub provenance: String,
    pub untrusted: bool,
    pub payload: serde_json::Value,
}

/// Level-2 focused context pack scoped around a target entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct FocusedContextPack {
    pub target_id: EntityId,
    pub items: Vec<ContextItem>,
    pub truncated_ids: Vec<EntityId>,
    pub estimated_tokens: usize,
}

/// Node impacted by a simulated Decision change (*Blast Radius*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ImpactedNode {
    pub id: EntityId,
    pub title: String,
    pub depth: usize,
}

/// Dry-run BFS impact report computed before modifying or superseding a Decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct BlastRadiusReport {
    pub decision_id: DecisionId,
    pub impacted: Vec<ImpactedNode>,
    pub total: usize,
}

/// Severity level for deterministic diagnostics (`routeloom check`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
}

/// Stable machine-readable diagnostic codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCode {
    MissingRef,
    DecisionCycle,
    DuplicateCode,
    StaleElement,
    DeadEndSurface,
    OrphanSurface,
    MissingState,
    ScenarioEmpty,
    ScenarioBlockedStep,
    ScenarioMissingStepState,
    ScenarioBrokenTransition,
    RlsUiAsymmetry,
    RuleUnbound,
    ObjectMissingRls,
    StaleTrackerTicket,
    SurfaceCognitiveOverload,
    WireframeUnrepresentedRule,
    WireframeOrphanBlock,
    ApiEndpointUnauthenticated,
    SurfaceWithoutE2e,
    LifecycleInvalidTransition,
    DestructiveSqlMigration,
}

/// Single diagnostic entry emitted by `routeloom check` or MCP `read_diagnostics`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct DiagnosticItem {
    pub code: DiagnosticCode,
    pub severity: DiagnosticSeverity,
    pub entity_id: Option<EntityId>,
    pub message: String,
}

/// Full deterministic diagnostic report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct DiagnosticReport {
    pub items: Vec<DiagnosticItem>,
    pub error_count: usize,
    pub warning_count: usize,
}

/// Status wrapper returned alongside entities when serving `/api/graph` or `read_entity`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct EntityStatusSummary {
    pub id: EntityId,
    pub stale: StaleStatus,
}

/// Server-Sent Event payload streamed on `GET /api/events`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DaemonEvent {
    GraphUpdated { seq: u64 },
    LayoutUpdated { seq: u64 },
    ProposalAdded { seq: u64, proposal_id: ProposalId },
    ProposalUpdated { seq: u64, proposal_id: ProposalId },
    ScanCompleted { seq: u64, discovered_count: usize },
}

/// Layered engineering or product ticket synthesized by the deterministic compiler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct GeneratedTicket {
    pub code: String,
    pub title: String,
    pub description: String,
    pub layer: String,
    pub priority: String,
    pub entity_ids: Vec<EntityId>,
    pub labels: Vec<String>,
}

/// Deterministic offline bundle compiled from the semantic product graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct CompiledBundle {
    pub project_name: String,
    pub generated_at: DateTime<Utc>,
    pub spec_markdown: String,
    pub roadmap_markdown: String,
    pub tickets: Vec<GeneratedTicket>,
    pub diagnostic_summary: DiagnosticReport,
}

/// Information-architecture importance tier for a `DomainObject` on a given Surface.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
pub enum PageObjectRole {
    Pivot,
    Satellite,
    Technical,
}

/// Ranked domain object linked to a Surface for intra-page information architecture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PageObjectRanking {
    pub object_id: ObjectId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub table_name: Option<String>,
    pub role: PageObjectRole,
    pub field_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rls_enabled: Option<bool>,
    #[serde(default)]
    pub is_direct: bool,
    pub score: i32,
    pub reason: String,
}

/// Cognitive load budget summary for a Surface wireframe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PageCognitiveBudget {
    pub score: usize,
    pub level: String,
    pub p1_blocks: usize,
    pub p1_max: usize,
    pub primary_ctas: usize,
    pub object_count: usize,
    pub outgoing_business_edges: usize,
    pub divergent_personas: usize,
    pub warnings: Vec<String>,
}

/// Simulated visibility summary of a Surface's blocks for a single Persona.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PagePersonaPreview {
    pub persona_id: PersonaId,
    pub persona_name: String,
    pub role: String,
    pub ui_access: PersonaAccessLevel,
    pub visible_blocks: usize,
    pub read_only_blocks: usize,
    pub hidden_blocks: usize,
    pub hidden_reasons: Vec<String>,
}

/// Targeted ergonomic / IA question derived from the graph for a specific Surface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PageGrillQuestion {
    pub id: String,
    pub category: String,
    pub question: String,
    pub context: String,
}

/// Graph-driven intra-page information architecture blueprint (`P1 / P2 / P3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PageIaBlueprint {
    pub surface_id: SurfaceId,
    pub surface_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub route_pattern: Option<String>,
    pub inferred_archetype: SurfaceArchetype,
    pub incoming_context: Vec<String>,
    pub outgoing_targets: Vec<String>,
    pub ranked_objects: Vec<PageObjectRanking>,
    pub cognitive_budget: PageCognitiveBudget,
    pub proposed_blocks: Vec<WireframeBlock>,
    pub persona_previews: Vec<PagePersonaPreview>,
    pub grill_questions: Vec<PageGrillQuestion>,
    pub unrepresented_rules: Vec<String>,
    pub unrepresented_outgoing: Vec<String>,
}

/// Redesign parity comparison between a replacement Surface (e.g. V2) and its target (e.g. V1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct RedesignParityReport {
    pub replacement_id: SurfaceId,
    pub target_id: SurfaceId,
    pub replacement_title: String,
    pub target_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub replacement_route: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub target_route: Option<String>,
    pub is_suggested: bool,
    pub parity_score: usize,
    pub states_covered: usize,
    pub states_target_total: usize,
    pub missing_states_vs_target: Vec<SurfaceStateKey>,
    pub missing_objects_vs_target: Vec<String>,
    pub missing_rules_vs_target: Vec<String>,
    pub missing_outgoing_vs_target: Vec<String>,
}

/// Implementation complexity tier controlling governance and verification strictness.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum TaskTier {
    Tier1Scoped,
    #[default]
    Tier2MultiLayer,
    Tier3Architecture,
}

/// Self-contained Markdown implementation brief ready to paste into a coding agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct PageImplementationContract {
    pub surface_id: SurfaceId,
    pub surface_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub route_pattern: Option<String>,
    pub markdown: String,
    pub estimated_tokens: usize,
    #[serde(default)]
    pub contract_hash: String,
    #[serde(default)]
    pub task_tier: TaskTier,
}

/// Aggregated readiness metrics for a product zone (feature area).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct FeatureReadinessSummary {
    pub zone: String,
    pub surface_count: usize,
    pub intent_covered: usize,
    pub states_covered_pct: usize,
    pub wireframe_count: usize,
    pub rls_protected_objects: usize,
    pub total_objects: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub parity_avg: Option<usize>,
    pub readiness_score: usize,
    #[serde(default)]
    pub is_sandbox: bool,
    #[serde(default)]
    pub sandbox_count: usize,
    #[serde(default)]
    pub product_uncertainty: usize,
    #[serde(default)]
    pub blast_radius_score: usize,
    #[serde(default)]
    pub risk_tier: String,
}

/// Self-contained multi-surface Markdown implementation contract for an entire product zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct FeatureImplementationContract {
    pub zone: String,
    pub surface_count: usize,
    pub markdown: String,
    pub estimated_tokens: usize,
    #[serde(default)]
    pub contract_hash: String,
    #[serde(default)]
    pub task_tier: TaskTier,
}

/// Static WCAG 2.1 contrast check between two CSS color tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ContrastCheckResult {
    pub fg_token: String,
    pub bg_token: String,
    pub fg_value: String,
    pub bg_value: String,
    pub ratio_x100: u32,
    pub aa_normal: bool,
    pub aa_large: bool,
    pub aaa_normal: bool,
}

/// Single scoring axis in the multi-axis product audit report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AuditAxisScore {
    pub key: String,
    pub label: String,
    pub score: u8,
    pub summary: String,
    pub issues_count: usize,
}

/// Prioritized, actionable remediation item linking back to the right Studio view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AuditActionItem {
    pub id: String,
    pub severity: DiagnosticSeverity,
    pub axis: String,
    pub title: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub entity_id: Option<EntityId>,
    pub target_tab: String,
}

/// Aggregated API route security summary across linked domain objects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ApiEndpointSummary {
    pub method: String,
    pub path: String,
    pub source_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub auth_guard: Option<String>,
    pub uses_admin_client: bool,
    pub is_public_webhook: bool,
    pub object_ids: Vec<ObjectId>,
    pub risk: String,
}

/// Supported external open-source audit report formats.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
pub enum ExternalAuditFormat {
    Sarif,
    Lighthouse,
    Knip,
    AxeCore,
}

/// Normalized finding imported from an external open-source audit tool and correlated with the graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ExternalAuditFinding {
    pub id: String,
    pub tool: String,
    pub format: ExternalAuditFormat,
    pub rule_id: String,
    pub axis: String,
    pub severity: DiagnosticSeverity,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub line: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub help_url: Option<String>,
    #[serde(default)]
    pub surface_ids: Vec<SurfaceId>,
    #[serde(default)]
    pub object_ids: Vec<ObjectId>,
    #[serde(default)]
    pub zones: Vec<String>,
}

/// Availability status of a supported external open-source audit CLI tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ExternalToolStatus {
    pub id: String,
    pub name: String,
    pub category: String,
    pub license: String,
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub binary_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub version: Option<String>,
    pub supports_sarif: bool,
    pub requires_url: bool,
    pub install_hint: String,
}

/// Execution summary for a single external open-source audit tool invocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ExternalToolRunOutcome {
    pub tool_id: String,
    pub ran: bool,
    pub findings_count: usize,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
}

/// Comprehensive multi-axis `SaaS` readiness and audit report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AuditReport {
    pub project_name: String,
    pub generated_at: DateTime<Utc>,
    pub global_score: u8,
    pub axes: Vec<AuditAxisScore>,
    pub action_items: Vec<AuditActionItem>,
    pub contrast_checks: Vec<ContrastCheckResult>,
    pub api_endpoints: Vec<ApiEndpointSummary>,
    pub e2e_covered_surfaces: usize,
    pub e2e_target_surfaces: usize,
    pub untested_surface_ids: Vec<SurfaceId>,
    #[serde(default)]
    pub migration_lints: Vec<MigrationLintFinding>,
    #[serde(default)]
    pub external_findings: Vec<ExternalAuditFinding>,
    #[serde(default)]
    pub external_tools_used: Vec<String>,
    pub markdown_brief: String,
}

/// Off-Git user guidance profile controlling UI explanations and socratic guardrails.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum GuidanceProfile {
    Guided,
    #[default]
    Standard,
    Expert,
}

/// Personal preferences persisted outside the Git repository (`$XDG_DATA_HOME/routeloom/`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct UserPreferences {
    #[serde(default)]
    pub guidance_profile: GuidanceProfile,
}

/// Risk-ranked review digest for a product zone (feature wave).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct WaveDigestItem {
    pub zone: String,
    pub risk_tier: String,
    pub surface_count: usize,
    pub sandbox_count: usize,
    pub readiness_score: usize,
    pub product_uncertainty: usize,
    pub blast_radius_score: usize,
    pub pending_proposals: usize,
    pub critical_findings: usize,
    pub summary: String,
}

/// Static Expand/Contract lint finding emitted from SQL migration files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MigrationLintFinding {
    pub file: String,
    pub line: usize,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub table_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub column_name: Option<String>,
    pub severity: DiagnosticSeverity,
    pub message: String,
    pub expand_contract_hint: String,
    #[serde(default)]
    pub impacted_surface_ids: Vec<SurfaceId>,
}

/// Semantic delta between a base Git ref snapshot and the current product graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct GraphDiffReport {
    pub base_ref: String,
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
    pub added_surfaces: Vec<String>,
    pub removed_surfaces: Vec<String>,
    pub added_objects: Vec<String>,
    pub removed_objects: Vec<String>,
    pub added_decisions: Vec<String>,
    pub added_scenarios: Vec<String>,
    pub missing_states_delta: i32,
    pub rls_covered_delta: i32,
    pub errors_delta: i32,
    pub warnings_delta: i32,
    pub score_delta: i32,
    pub markdown: String,
}

/// Freshness verification report comparing a previously issued contract hash against current state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ContractVerifyReport {
    pub target: String,
    pub base_hash: String,
    pub current_hash: String,
    pub up_to_date: bool,
    pub delta_summary: Vec<String>,
    pub delta_markdown: String,
}

/// Single regression or anti-cheating violation emitted by the ratchet gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct RatchetViolation {
    pub kind: String,
    pub severity: DiagnosticSeverity,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file: Option<String>,
}

/// Anti-regression ratchet report comparing current repository health against a base Git ref.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct RatchetReport {
    pub base_ref: String,
    pub passed: bool,
    pub base_score: i32,
    pub current_score: i32,
    pub violations: Vec<RatchetViolation>,
    pub markdown: String,
}

/// Ordered execution wave of surfaces that can be implemented together safely.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct SliceWave {
    pub wave_index: usize,
    pub parallel_safe: bool,
    pub surface_ids: Vec<SurfaceId>,
    pub titles: Vec<String>,
    pub shared_objects: Vec<String>,
    pub rationale: String,
}

/// Dependency-aware slicing plan partitioning a feature zone into parallelizable waves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct FeatureSlicePlan {
    pub zone: String,
    pub total_surfaces: usize,
    pub waves: Vec<SliceWave>,
    pub markdown: String,
}

/// Single recorded `AgentOps` execution telemetry entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AgentOpsRun {
    pub id: String,
    pub task_tier: TaskTier,
    pub target: String,
    pub one_shot: bool,
    pub iterations: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub failure_reason: Option<String>,
    pub timestamp: DateTime<Utc>,
}

/// Aggregated `AgentOps` effectiveness metrics across recorded implementation runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AgentOpsMetrics {
    pub total_runs: usize,
    pub one_shot_count: usize,
    pub one_shot_rate_pct: u8,
    pub by_tier: BTreeMap<String, usize>,
    pub top_failure_reasons: Vec<String>,
    pub recent_runs: Vec<AgentOpsRun>,
}

/// Structured A/B architectural duel request proposing two alternatives and a winner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ProposalDuelRequest {
    pub title: String,
    pub code: String,
    pub option_a_title: String,
    pub option_a_statement: String,
    pub option_b_title: String,
    pub option_b_statement: String,
    pub winner: String,
    pub rationale: String,
}
