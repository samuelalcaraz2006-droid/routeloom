use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use routeloom_graph::{CompileOptions, DiagnosticScope, ProductGraph};
use routeloom_model::{DiagnosticCode, DiagnosticReport, DiagnosticSeverity, EntityId, SurfaceId};
use routeloom_ports::{
    DefaultTrackerExporter, ScanDiff, ScanOptions, ScanResult, ScannerPort, SqlScanOptions,
    SqlScanResult, TrackerPort,
};
use routeloom_scanner_nextjs::NextjsScanner;
use routeloom_server::{run_full_ingestion, IngestionApplySummary};
use routeloom_store::{CorruptFileError, RepoStore};
use serde::Serialize;
use serde_json::{json, Value};
use thiserror::Error;

/// Errors returned by CLI commands.
#[derive(Debug, Error)]
pub enum CliError {
    #[error(transparent)]
    Store(#[from] routeloom_store::StoreError),

    #[error(transparent)]
    Graph(#[from] routeloom_graph::GraphError),

    #[error(transparent)]
    Port(#[from] routeloom_ports::PortError),

    #[error(transparent)]
    Model(#[from] routeloom_model::ModelError),

    #[error(transparent)]
    Server(#[from] routeloom_server::ServerError),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error("JSON serialization failed: {0}")]
    Json(#[from] serde_json::Error),

    #[error("{0}")]
    Usage(String),
}

#[derive(Debug, Serialize)]
pub struct InitOutput {
    pub project_id: String,
    pub name: String,
    pub routeloom_dir: String,
}

#[derive(Debug, Serialize)]
pub struct ScanOutput {
    pub initialized: bool,
    pub applied: bool,
    pub scan: ScanResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<ScanDiff>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sql_scan: Option<SqlScanResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apply_summary: Option<IngestionApplySummary>,
}

#[derive(Debug, Serialize)]
pub struct CheckOutput {
    pub report: DiagnosticReport,
    pub parse_errors: Vec<SerializableCorruptError>,
}

#[derive(Debug, Serialize)]
pub struct SerializableCorruptError {
    pub relative_path: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

impl From<&CorruptFileError> for SerializableCorruptError {
    fn from(err: &CorruptFileError) -> Self {
        Self {
            relative_path: err.relative_path.clone(),
            line: err.line,
            column: err.column,
            message: err.message.clone(),
        }
    }
}

pub fn run_init(
    root: &Path,
    name: Option<String>,
    description: Option<String>,
) -> Result<InitOutput, CliError> {
    let store = RepoStore::new(root);
    let project_name = name.unwrap_or_else(|| {
        root.canonicalize()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "routeloom-project".to_owned())
    });
    let manifest = store.init(project_name, description.unwrap_or_default())?;
    Ok(InitOutput {
        project_id: manifest.project.id.to_string(),
        name: manifest.project.name,
        routeloom_dir: store.routeloom_dir().display().to_string(),
    })
}

pub fn run_scan(root: &Path, apply: bool) -> Result<ScanOutput, CliError> {
    let store = RepoStore::new(root);
    let manifest_exists = store.routeloom_dir().join("manifest.toml").is_file();

    if manifest_exists {
        let snapshot = store.load_snapshot()?;
        let (scan, diff, sql_scan, apply_summary) = run_full_ingestion(&store, &snapshot, apply)?;
        return Ok(ScanOutput {
            initialized: true,
            applied: apply,
            scan,
            diff: Some(diff),
            sql_scan,
            apply_summary,
        });
    }

    if apply {
        return Err(CliError::Store(
            routeloom_store::StoreError::NotInitialized(root.to_path_buf()),
        ));
    }

    let scan = NextjsScanner.scan(root, &ScanOptions::default())?;
    Ok(ScanOutput {
        initialized: false,
        applied: false,
        scan,
        diff: None,
        sql_scan: None,
        apply_summary: None,
    })
}

pub fn run_check(root: &Path, scope: DiagnosticScope) -> Result<CheckOutput, CliError> {
    let store = RepoStore::new(root);
    let snapshot = store.load_snapshot()?;
    let parse_errors: Vec<SerializableCorruptError> = snapshot
        .parse_errors
        .iter()
        .map(SerializableCorruptError::from)
        .collect();
    let graph = ProductGraph::from_snapshot(snapshot);
    let report = graph.run_diagnostics(scope);
    Ok(CheckOutput {
        report,
        parse_errors,
    })
}

pub fn run_pack_macro(root: &Path) -> Result<routeloom_model::MacroIndexPack, CliError> {
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    Ok(graph.build_macro_index_pack())
}

pub fn run_pack_focused(
    root: &Path,
    entity_id: &str,
    max_tokens: usize,
) -> Result<routeloom_model::FocusedContextPack, CliError> {
    let parsed_id: EntityId = entity_id.parse()?;
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    Ok(graph.build_focused_context_pack(&parsed_id, max_tokens)?)
}

#[derive(Debug, Serialize)]
pub struct StageOutput {
    pub staged: Vec<String>,
}

pub fn run_proposal_stage(
    root: &Path,
    proposal_id: Option<&str>,
    stage_all: bool,
) -> Result<StageOutput, CliError> {
    let store = RepoStore::new(root);
    let mut staged = Vec::new();

    if stage_all {
        let snapshot = store.load_snapshot()?;
        for loaded in snapshot.proposals.values() {
            if loaded.origin == routeloom_store::ProposalOrigin::Local
                && loaded.proposal.state == routeloom_model::ProposalState::Pending
            {
                let path = store.stage_proposal(&loaded.proposal.id)?;
                staged.push(path.display().to_string());
            }
        }
    } else if let Some(id_raw) = proposal_id {
        let id: routeloom_model::ProposalId = id_raw.parse()?;
        let path = store.stage_proposal(&id)?;
        staged.push(path.display().to_string());
    } else {
        return Err(CliError::Usage(
            "provide a proposal ID or pass `--all`".to_owned(),
        ));
    }

    Ok(StageOutput { staged })
}

pub fn run_dev(root: &Path, port: u16, offline: bool, no_ai: bool) -> Result<(), CliError> {
    let rt = tokio::runtime::Runtime::new()?;
    let mut cfg = routeloom_server::ServerConfig::new(root);
    cfg.port = port;
    cfg.offline = offline;
    cfg.no_ai = no_ai;
    rt.block_on(routeloom_server::serve_until_ctrl_c(cfg))?;
    Ok(())
}

pub fn run_mcp(root: &Path, explicit_mode: Option<routeloom_mcp::McpMode>) -> Result<(), CliError> {
    let mode = if let Some(m) = explicit_mode {
        m
    } else {
        let store = RepoStore::new(root);
        match store.load_snapshot() {
            Ok(snapshot) => match snapshot.manifest.ai.mcp_default_mode {
                routeloom_model::McpDefaultMode::Propose => routeloom_mcp::McpMode::Propose,
                routeloom_model::McpDefaultMode::ReadOnly => routeloom_mcp::McpMode::ReadOnly,
            },
            Err(_) => routeloom_mcp::McpMode::ReadOnly,
        }
    };
    let rt = tokio::runtime::Runtime::new()?;
    let mut server = routeloom_mcp::McpServer::new(root, mode);
    rt.block_on(server.run_stdio())?;
    Ok(())
}

pub fn run_pack_entity(
    root: &Path,
    entity_id: &str,
) -> Result<routeloom_graph::EntityPack, CliError> {
    let parsed_id: EntityId = entity_id.parse()?;
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    Ok(graph.build_entity_pack(&parsed_id)?)
}

pub fn run_pack_ingestion(root: &Path) -> Result<Value, CliError> {
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    Ok(graph.build_ingestion_pack())
}

pub fn run_pack_page_ia(root: &Path, surface_id: &str) -> Result<Value, CliError> {
    let parsed_id: SurfaceId = surface_id.parse()?;
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    Ok(graph.build_page_ia_pack(&parsed_id)?)
}

pub fn run_pack_page_contract(
    root: &Path,
    surface_id: &str,
) -> Result<routeloom_model::PageImplementationContract, CliError> {
    let parsed_id: SurfaceId = surface_id.parse()?;
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    Ok(graph.compile_page_contract(&parsed_id)?)
}

pub fn run_pack_feature_contract(
    root: &Path,
    zone: &str,
) -> Result<routeloom_model::FeatureImplementationContract, CliError> {
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    Ok(graph.compile_feature_contract(zone)?)
}

pub fn run_audit(root: &Path) -> Result<routeloom_model::AuditReport, CliError> {
    let store = RepoStore::new(root);
    let migration_lints =
        routeloom_scanner_sql::lint_sql_migrations(root, &SqlScanOptions::default());
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    Ok(graph.build_audit_report_with_migrations(migration_lints))
}

pub fn run_diff(root: &Path, base_ref: &str) -> Result<routeloom_model::GraphDiffReport, CliError> {
    let store = RepoStore::new(root);
    let head = ProductGraph::from_snapshot(store.load_snapshot()?);
    match routeloom_store::load_snapshot_from_git_ref(root, base_ref)? {
        Some(base_snap) => {
            let base = ProductGraph::from_snapshot(base_snap);
            Ok(routeloom_graph::compute_graph_diff(base_ref, &base, &head))
        }
        None => Ok(routeloom_model::GraphDiffReport {
            base_ref: base_ref.to_owned(),
            available: false,
            note: Some(format!(
                "No `.routeloom/manifest.toml` snapshot found at Git ref `{base_ref}`."
            )),
            added_surfaces: Vec::new(),
            removed_surfaces: Vec::new(),
            added_objects: Vec::new(),
            removed_objects: Vec::new(),
            added_decisions: Vec::new(),
            added_scenarios: Vec::new(),
            missing_states_delta: 0,
            rls_covered_delta: 0,
            errors_delta: 0,
            warnings_delta: 0,
            score_delta: 0,
            markdown: format!("No `.routeloom/` snapshot found at `{base_ref}`."),
        }),
    }
}

/// Output format selected for `routeloom compile`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompileFormat {
    Markdown,
    LinearJson,
    All,
}

/// Result returned by `run_compile` (either written files or stdout payload).
#[derive(Debug)]
pub struct CompileResult {
    pub project_name: String,
    pub ticket_count: usize,
    pub written_files: Vec<String>,
    pub stdout_content: Option<String>,
}

pub fn run_compile(
    root: &Path,
    out_dir: Option<&Path>,
    format: CompileFormat,
    only_gaps: bool,
) -> Result<CompileResult, CliError> {
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    let bundle = graph.compile_product_spec_with_options(CompileOptions { only_gaps });
    let exporter = DefaultTrackerExporter;
    let ticket_count = bundle.tickets.len();
    let project_name = bundle.project_name.clone();

    if let Some(dir) = out_dir {
        fs::create_dir_all(dir)?;
        let mut written_files = Vec::new();
        if matches!(format, CompileFormat::Markdown | CompileFormat::All) {
            let spec_path = dir.join("SPEC.md");
            fs::write(&spec_path, &bundle.spec_markdown)?;
            written_files.push(spec_path.display().to_string());

            let roadmap_path = dir.join("ROADMAP.md");
            fs::write(&roadmap_path, &bundle.roadmap_markdown)?;
            written_files.push(roadmap_path.display().to_string());
        }
        if matches!(format, CompileFormat::LinearJson | CompileFormat::All) {
            let backlog_json = exporter.export_linear_json(&bundle)?;
            let linear_path = dir.join("linear-backlog.json");
            fs::write(&linear_path, backlog_json)?;
            written_files.push(linear_path.display().to_string());
        }
        return Ok(CompileResult {
            project_name,
            ticket_count,
            written_files,
            stdout_content: None,
        });
    }

    let stdout_content = match format {
        CompileFormat::Markdown | CompileFormat::All => exporter.export_markdown(&bundle),
        CompileFormat::LinearJson => exporter.export_linear_json(&bundle)?,
    };
    Ok(CompileResult {
        project_name,
        ticket_count,
        written_files: Vec::new(),
        stdout_content: Some(stdout_content),
    })
}

/// Formats deterministic `routeloom check` diagnostics as a valid SARIF 2.1.0 document.
#[must_use]
pub fn format_check_sarif(out: &CheckOutput) -> Value {
    let mut rules_map: BTreeMap<&'static str, (&'static str, &'static str)> = BTreeMap::new();
    let mut results = Vec::new();

    for err in &out.parse_errors {
        rules_map.insert(
            "corrupt_toml",
            ("Corrupt or unreadable TOML file under .routeloom/", "error"),
        );
        let uri = format!(".routeloom/{}", err.relative_path);
        let mut physical = json!({
            "artifactLocation": { "uri": uri }
        });
        if let Some(line) = err.line {
            let mut region = json!({ "startLine": line });
            if let Some(col) = err.column {
                region["startColumn"] = json!(col);
            }
            physical["region"] = region;
        }
        results.push(json!({
            "ruleId": "corrupt_toml",
            "level": "error",
            "message": { "text": err.message },
            "locations": [{ "physicalLocation": physical }],
        }));
    }

    for item in &out.report.items {
        let rule_id = diagnostic_code_id(item.code);
        let level = sarif_level(item.severity);
        rules_map
            .entry(rule_id)
            .or_insert_with(|| (diagnostic_code_summary(item.code), level));
        let uri = item
            .entity_id
            .as_ref()
            .map_or_else(|| ".routeloom/manifest.toml".to_owned(), entity_sarif_uri);
        results.push(json!({
            "ruleId": rule_id,
            "level": level,
            "message": { "text": item.message },
            "locations": [{
                "physicalLocation": {
                    "artifactLocation": { "uri": uri }
                }
            }],
        }));
    }

    let rules: Vec<Value> = rules_map
        .into_iter()
        .map(|(id, (desc, level))| {
            json!({
                "id": id,
                "shortDescription": { "text": desc },
                "defaultConfiguration": { "level": level },
            })
        })
        .collect();

    json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "RouteLoom",
                    "version": env!("CARGO_PKG_VERSION"),
                    "informationUri": "https://github.com/samuelalcaraz2006-droid/routeloom",
                    "rules": rules,
                }
            },
            "results": results,
        }]
    })
}

const fn sarif_level(severity: DiagnosticSeverity) -> &'static str {
    match severity {
        DiagnosticSeverity::Error => "error",
        DiagnosticSeverity::Warning => "warning",
        DiagnosticSeverity::Info => "note",
    }
}

const fn diagnostic_code_id(code: DiagnosticCode) -> &'static str {
    match code {
        DiagnosticCode::MissingRef => "missing_ref",
        DiagnosticCode::DecisionCycle => "decision_cycle",
        DiagnosticCode::DuplicateCode => "duplicate_code",
        DiagnosticCode::StaleElement => "stale_element",
        DiagnosticCode::DeadEndSurface => "dead_end_surface",
        DiagnosticCode::OrphanSurface => "orphan_surface",
        DiagnosticCode::MissingState => "missing_state",
        DiagnosticCode::ScenarioEmpty => "scenario_empty",
        DiagnosticCode::ScenarioBlockedStep => "scenario_blocked_step",
        DiagnosticCode::ScenarioMissingStepState => "scenario_missing_step_state",
        DiagnosticCode::ScenarioBrokenTransition => "scenario_broken_transition",
        DiagnosticCode::RlsUiAsymmetry => "rls_ui_asymmetry",
        DiagnosticCode::RuleUnbound => "rule_unbound",
        DiagnosticCode::ObjectMissingRls => "object_missing_rls",
        DiagnosticCode::StaleTrackerTicket => "stale_tracker_ticket",
        DiagnosticCode::SurfaceCognitiveOverload => "surface_cognitive_overload",
        DiagnosticCode::WireframeUnrepresentedRule => "wireframe_unrepresented_rule",
        DiagnosticCode::WireframeOrphanBlock => "wireframe_orphan_block",
        DiagnosticCode::ApiEndpointUnauthenticated => "api_endpoint_unauthenticated",
        DiagnosticCode::SurfaceWithoutE2e => "surface_without_e2e",
        DiagnosticCode::LifecycleInvalidTransition => "lifecycle_invalid_transition",
        DiagnosticCode::DestructiveSqlMigration => "destructive_sql_migration",
    }
}

const fn diagnostic_code_summary(code: DiagnosticCode) -> &'static str {
    match code {
        DiagnosticCode::MissingRef => "Referenced entity does not exist",
        DiagnosticCode::DecisionCycle => "Normative cycle detected among decisions",
        DiagnosticCode::DuplicateCode => "Duplicate entity code detected",
        DiagnosticCode::StaleElement => "Entity requires reconciliation with updated references",
        DiagnosticCode::DeadEndSurface => "Surface has no outgoing navigation links",
        DiagnosticCode::OrphanSurface => "Surface has no incoming or outgoing links",
        DiagnosticCode::MissingState => "Surface is missing required UI state coverage",
        DiagnosticCode::ScenarioEmpty => "Scenario defines no steps",
        DiagnosticCode::ScenarioBlockedStep => {
            "Scenario step accesses a surface blocked for its persona"
        }
        DiagnosticCode::ScenarioMissingStepState => "Scenario step targets a missing UI state",
        DiagnosticCode::ScenarioBrokenTransition => {
            "Scenario transitions between unlinked surfaces"
        }
        DiagnosticCode::RlsUiAsymmetry => {
            "Asymmetry between UI persona access and DomainObject RLS matrix"
        }
        DiagnosticCode::RuleUnbound => "BusinessRule is not bound to any DomainObject or Surface",
        DiagnosticCode::ObjectMissingRls => {
            "DomainObject has an empty RLS matrix while personas exist"
        }
        DiagnosticCode::StaleTrackerTicket => {
            "Active tracker ticket points to a stale RouteLoom entity"
        }
        DiagnosticCode::SurfaceCognitiveOverload => {
            "Surface exceeds recommended cognitive load or P1 block budget"
        }
        DiagnosticCode::WireframeUnrepresentedRule => {
            "Surface business rule is not referenced by any wireframe block"
        }
        DiagnosticCode::WireframeOrphanBlock => {
            "Wireframe block references a missing graph entity or persona"
        }
        DiagnosticCode::ApiEndpointUnauthenticated => {
            "API endpoint has no detected authentication guard or webhook verification"
        }
        DiagnosticCode::SurfaceWithoutE2e => {
            "Interactive surface is not covered by any E2E scenario"
        }
        DiagnosticCode::LifecycleInvalidTransition => {
            "DomainObject lifecycle state machine contains invalid transitions or states"
        }
        DiagnosticCode::DestructiveSqlMigration => {
            "SQL migration contains a destructive operation violating Expand/Contract"
        }
    }
}

fn entity_sarif_uri(id: &EntityId) -> String {
    let dir = match id.prefix() {
        "dec" => "decisions",
        "surf" => "surfaces",
        "pers" => "personas",
        "scen" => "scenarios",
        "rm" => "rules",
        "obj" => "objects",
        "prop" => "local/proposals",
        _ => return ".routeloom/manifest.toml".to_owned(),
    };
    format!(".routeloom/{dir}/{}.toml", id.as_str())
}
