use routeloom_model::{ProposalKind, ProposalLens, ProposalPatch, ProposalTargetRef, SurfaceKind};
use schemars::{schema_for, JsonSchema};
use serde::Deserialize;
use serde_json::{json, Value};

/// Access mode governing whether `propose_change` is exposed and allowed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum McpMode {
    #[default]
    Propose,
    ReadOnly,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadMacroIndexParams {}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadIngestionPackParams {}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadPageIaPackParams {
    pub surface_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadPageContractParams {
    pub surface_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadFeatureContractParams {
    pub zone: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadFeatureSlicesParams {
    pub zone: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyContractParams {
    pub target: String,
    pub base_hash: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadAuditReportParams {
    #[serde(default)]
    pub format: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListAuditToolsParams {}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadComplianceReportParams {
    #[serde(default)]
    pub format: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRatchetCheckParams {
    #[serde(default)]
    pub base_ref: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadContextPackParams {
    pub target_id: String,
    #[serde(default)]
    pub max_tokens: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadEntityParams {
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadDiagnosticsParams {
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SimulateBlastRadiusParams {
    pub decision_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposeChangeParams {
    pub lens: ProposalLens,
    pub kind: ProposalKind,
    #[serde(default)]
    pub target_ref: ProposalTargetRef,
    pub title: String,
    pub rationale: String,
    pub patch: ProposalPatch,
    #[serde(default)]
    pub author: Option<String>,
}

/// Validates domain invariants on a quarantined [`ProposalPatch`] before persisting.
pub fn validate_proposal_patch(patch: &ProposalPatch) -> Result<(), String> {
    match patch {
        ProposalPatch::AddFinding { message } if message.trim().is_empty() => {
            Err("finding message cannot be empty".to_owned())
        }
        ProposalPatch::CreateSurface { title, .. } if title.trim().is_empty() => {
            Err("surface title cannot be empty".to_owned())
        }
        ProposalPatch::CreateSurface {
            kind: SurfaceKind::OffApp,
            channel: None,
            ..
        } => Err("off_app surface requires a channel".to_owned()),
        ProposalPatch::CreateDecision {
            code,
            title,
            statement,
            ..
        } if code.trim().is_empty() || title.trim().is_empty() || statement.trim().is_empty() => {
            Err("decision code, title, and statement cannot be empty".to_owned())
        }
        ProposalPatch::CreatePersona { name, role, .. }
            if name.trim().is_empty() || role.trim().is_empty() =>
        {
            Err("persona name and role cannot be empty".to_owned())
        }
        ProposalPatch::CreateBusinessRule {
            code,
            title,
            statement,
            ..
        } if code.trim().is_empty() || title.trim().is_empty() || statement.trim().is_empty() => {
            Err("business rule code, title, and statement cannot be empty".to_owned())
        }
        ProposalPatch::CreateScenario { code, title, .. }
            if code.trim().is_empty() || title.trim().is_empty() =>
        {
            Err("scenario code and title cannot be empty".to_owned())
        }
        ProposalPatch::UpdateWireframe { blocks, .. } if blocks.is_empty() => {
            Err("wireframe update must contain at least one block".to_owned())
        }
        ProposalPatch::UpdateWireframe { blocks, .. }
            if blocks.iter().any(|b| b.label.trim().is_empty()) =>
        {
            Err("wireframe block label cannot be empty".to_owned())
        }
        _ => Ok(()),
    }
}

/// Emits the MCP `tools/list` schema payload matching [`McpMode`].
#[must_use]
pub fn tool_definitions(mode: McpMode) -> Value {
    let mut tools = vec![
        json!({
            "name": "read_macro_index",
            "description": "Returns the Level-1 ultra-light macro index pack (<= 2 000 tokens target).",
            "inputSchema": schema_for!(ReadMacroIndexParams),
        }),
        json!({
            "name": "read_ingestion_pack",
            "description": "Returns a compact onboarding/ingestion pack summarizing zones, objects, personas, and surfaces without intent (<= 3 000 tokens target).",
            "inputSchema": schema_for!(ReadIngestionPackParams),
        }),
        json!({
            "name": "read_page_ia_pack",
            "description": "Returns a compact intra-page information architecture pack for a Surface (archetype, cognitive budget, ranked objects, grill questions, persona divergences; <= 2 500 tokens target).",
            "inputSchema": schema_for!(ReadPageIaPackParams),
        }),
        json!({
            "name": "read_page_contract",
            "description": "Returns a self-contained Markdown implementation brief ready for a coding agent (route, P1/P2/P3 layout, direct domain objects, RLS matrix, business rules, missing states, and Design System tokens).",
            "inputSchema": schema_for!(ReadPageContractParams),
        }),
        json!({
            "name": "read_feature_contract",
            "description": "Returns a self-contained multi-surface Markdown implementation brief for an entire product zone (readiness metrics, surfaces, outgoing business edges, wireframe blocks, direct domain objects, RLS matrix, business rules, missing states, parity gaps, and Design System tokens).",
            "inputSchema": schema_for!(ReadFeatureContractParams),
        }),
        json!({
            "name": "read_feature_slices",
            "description": "Partitions active surfaces of a product zone into collision-free parallelizable implementation waves based on shared direct domain objects and direct transitions.",
            "inputSchema": schema_for!(ReadFeatureSlicesParams),
        }),
        json!({
            "name": "verify_contract",
            "description": "Verifies whether a previously issued contract hash (`base_hash`) for a Surface ID (`surf_*`) or zone name is still up to date against the current product graph.",
            "inputSchema": schema_for!(VerifyContractParams),
        }),
        json!({
            "name": "read_audit_report",
            "description": "Returns the 6-axis SaaS readiness and audit report (security/RLS/API auth, UI states, ergonomics, E2E coverage, WCAG contrast, product truth, plus correlated open-source tool findings) as Markdown brief or structured JSON.",
            "inputSchema": schema_for!(ReadAuditReportParams),
        }),
        json!({
            "name": "list_audit_tools",
            "description": "Lists supported external open-source audit CLI tools (Semgrep, Gitleaks, OSV-Scanner, Trivy, Oxlint, Squawk, Knip, Lighthouse) detected on PATH, axe-core availability, and stored external finding counts.",
            "inputSchema": schema_for!(ListAuditToolsParams),
        }),
        json!({
            "name": "read_compliance_report",
            "description": "Returns the deterministic PII/RGPD compliance classification and immutable Git audit trail as JSON or Markdown (`format: \"md\"`).",
            "inputSchema": schema_for!(ReadComplianceReportParams),
        }),
        json!({
            "name": "run_ratchet_check",
            "description": "Evaluates the anti-regression ratchet gate against `base_ref` (default `HEAD`), checking audit score regression, weakened RLS, removed API guards, permissive SQL policies, skipped E2E tests, direct `.routeloom/` edits, and external security errors.",
            "inputSchema": schema_for!(RunRatchetCheckParams),
        }),
        json!({
            "name": "read_context_pack",
            "description": "Returns a Level-2 focused context pack scoped around target_id (active decisions only, P1/P2/P3).",
            "inputSchema": schema_for!(ReadContextPackParams),
        }),
        json!({
            "name": "read_entity",
            "description": "Returns the Level-3 complete unit fiche for a Decision, Surface, Persona, Scenario, BusinessRule, DomainObject, or Proposal.",
            "inputSchema": schema_for!(ReadEntityParams),
        }),
        json!({
            "name": "read_diagnostics",
            "description": "Returns deterministic product diagnostics matching `routeloom check`.",
            "inputSchema": schema_for!(ReadDiagnosticsParams),
        }),
        json!({
            "name": "simulate_blast_radius",
            "description": "Dry-run BFS impact analysis before modifying or superseding a Decision.",
            "inputSchema": schema_for!(SimulateBlastRadiusParams),
        }),
    ];

    if mode == McpMode::Propose {
        tools.push(json!({
            "name": "propose_change",
            "description": "Writes a quarantined Proposal (state=pending) in .routeloom/local/proposals/ without modifying official files.",
            "inputSchema": schema_for!(ProposeChangeParams),
        }));
    }

    Value::Array(tools)
}
