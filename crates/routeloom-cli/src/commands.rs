use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use routeloom_graph::{CompileOptions, DiagnosticScope, ProductGraph};
use routeloom_model::{
    DiagnosticCode, DiagnosticReport, DiagnosticSeverity, DomProbeFinding, EntityId, SurfaceId,
};
use routeloom_ports::{
    DefaultTrackerExporter, ScanDiff, ScanOptions, ScanResult, ScannerPort, SqlScanOptions,
    SqlScanResult, TrackerPort,
};
use routeloom_scanner_multistack::{scan_multistack, MultistackScanSummary};
use routeloom_scanner_nextjs::NextjsScanner;
use routeloom_server::{
    ingest_signals_into_store, run_full_ingestion, IngestionApplySummary, SignalIngestRequest,
    SignalIngestResponse,
};
use routeloom_store::{
    apply_loom_pack, list_loom_packs, CorruptFileError, LoomPackApplyResult, LoomPackMeta,
    RepoStore,
};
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
    Multistack(#[from] routeloom_scanner_multistack::MultistackScanError),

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

pub fn run_loom_pack_list() -> Vec<LoomPackMeta> {
    list_loom_packs()
}

pub fn run_loom_pack_apply(root: &Path, pack_id: &str) -> Result<LoomPackApplyResult, CliError> {
    let store = RepoStore::new(root);
    Ok(apply_loom_pack(&store, pack_id)?)
}

pub fn run_scan_multistack(root: &Path) -> Result<MultistackScanSummary, CliError> {
    Ok(scan_multistack(root)?)
}

pub fn run_compliance_export(root: &Path) -> Result<routeloom_graph::ComplianceReport, CliError> {
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    Ok(graph.build_compliance_report())
}

pub fn run_signals_import(root: &Path, file: &Path) -> Result<SignalIngestResponse, CliError> {
    let raw = fs::read_to_string(file)?;
    let req: SignalIngestRequest = serde_json::from_str(&raw)?;
    let store = RepoStore::new(root);
    let snapshot = store.load_snapshot()?;
    Ok(ingest_signals_into_store(&store, &snapshot, &req)?)
}

pub fn run_signals_import_playwright(
    root: &Path,
    file: &Path,
    format: &str,
) -> Result<routeloom_server::PlaywrightImportResponse, CliError> {
    let raw = fs::read_to_string(file)?;
    let parsed = routeloom_server::parse_ci_test_report(format, &raw).map_err(CliError::Usage)?;
    let store = RepoStore::new(root);
    let snapshot = store.load_snapshot()?;
    let graph = ProductGraph::from_snapshot(snapshot.clone());

    let mut items = Vec::new();
    for case in &parsed.cases {
        let severity = match case.status.as_str() {
            "failed" => "error",
            "flaky" | "skipped" => "warning",
            _ => continue,
        };
        let summary = case.error_message.as_deref().map_or_else(
            || format!("[{}] {}", case.status.to_uppercase(), case.title),
            |err| format!("[{}] {}: {err}", case.status.to_uppercase(), case.title),
        );
        items.push(routeloom_server::SignalIngestItem {
            route_pattern: case.route_hints.first().cloned(),
            surface_id: None,
            rule_code: case.rule_codes.first().cloned(),
            scenario_code: case.scenario_codes.first().cloned(),
            severity: severity.to_owned(),
            summary,
            count: 1,
            cost_cents: None,
        });
    }

    let sig_res = ingest_signals_into_store(
        &store,
        &snapshot,
        &SignalIngestRequest {
            source: "ci".to_owned(),
            items,
        },
    )?;
    let ext = routeloom_graph::test_report_to_external_findings(&graph, Some(root), &parsed);
    let external_findings_added = ext.len();
    if !ext.is_empty() {
        if let Some(ext_store) = open_external_audit_store(root) {
            let _ = ext_store.merge_findings(ext)?;
        }
    }

    Ok(routeloom_server::PlaywrightImportResponse {
        runner: parsed.runner,
        total_tests: parsed.total_tests,
        passed: parsed.passed,
        failed: parsed.failed,
        flaky: parsed.flaky,
        skipped: parsed.skipped,
        signals_ingested: sig_res.signals_ingested,
        updated_surfaces: sig_res.updated_surfaces,
        unmatched_count: sig_res.unmatched_count,
        external_findings_added,
        surface_ids: sig_res.surface_ids,
    })
}

pub fn run_signals_pull_sentry(
    root: &Path,
    base_url: &str,
    org: &str,
    project: &str,
    token_env: &str,
    dry_run: bool,
) -> Result<routeloom_server::SentryPullResponse, CliError> {
    let rt = tokio::runtime::Runtime::new()?;
    let preview_items = rt.block_on(routeloom_server::pull_sentry_issues(
        base_url, org, project, token_env, false,
    ))?;
    let issues_fetched = preview_items.len();

    if dry_run {
        return Ok(routeloom_server::SentryPullResponse {
            dry_run: true,
            issues_fetched,
            signals_ingested: 0,
            updated_surfaces: 0,
            unmatched_count: 0,
            preview_items,
        });
    }

    let store = RepoStore::new(root);
    let snapshot = store.load_snapshot()?;
    let res = ingest_signals_into_store(
        &store,
        &snapshot,
        &SignalIngestRequest {
            source: "sentry".to_owned(),
            items: preview_items.clone(),
        },
    )?;
    Ok(routeloom_server::SentryPullResponse {
        dry_run: false,
        issues_fetched,
        signals_ingested: res.signals_ingested,
        updated_surfaces: res.updated_surfaces,
        unmatched_count: res.unmatched_count,
        preview_items,
    })
}

pub fn run_ci_init(
    root: &Path,
    owners: &str,
    force: bool,
    dry_run: bool,
) -> Result<
    (
        routeloom_server::CiTemplatesPreview,
        Option<routeloom_server::CiApplyResult>,
    ),
    CliError,
> {
    let preview = routeloom_server::generate_ci_templates(root, owners);
    let applied = if dry_run {
        None
    } else {
        Some(routeloom_server::apply_ci_templates(root, owners, force)?)
    };
    Ok((preview, applied))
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

/// Options controlling external open-source tool execution and report imports during `audit`.
#[derive(Debug, Default)]
pub struct AuditCliOptions {
    pub with_tools: bool,
    pub tool_filter: Vec<String>,
    pub url: Option<String>,
    pub import_sarif: Vec<std::path::PathBuf>,
    pub import_lighthouse: Option<std::path::PathBuf>,
    pub import_knip: Option<std::path::PathBuf>,
    pub import_axe: Option<std::path::PathBuf>,
    pub no_stored_external: bool,
}

/// Lists detected external open-source audit tools and stored finding stats.
pub fn run_tools(root: &Path) -> routeloom_server::ToolsResponse {
    let tools = routeloom_server::detect_external_tools();
    let axe_core_available = routeloom_server::find_axe_core_script(Some(root)).is_some();
    let stored = open_external_audit_store(root).map_or_default(|s| s.load_findings());
    let stored_tools: Vec<String> = stored
        .iter()
        .map(|f| f.tool.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    routeloom_server::ToolsResponse {
        tools,
        stored_findings_count: stored.len(),
        stored_tools,
        axe_core_available,
    }
}

fn open_external_audit_store(root: &Path) -> Option<routeloom_server::ExternalAuditStore> {
    let store = RepoStore::new(root);
    let snap = store.load_snapshot().ok()?;
    let project_id = snap.manifest.project.id.as_str();
    let profiles = routeloom_server::PreviewProfileStore::for_project(project_id).ok()?;
    Some(routeloom_server::ExternalAuditStore::new_at(
        profiles.repo_dir(),
    ))
}

pub fn run_audit_with_options(
    root: &Path,
    opts: &AuditCliOptions,
) -> Result<routeloom_model::AuditReport, CliError> {
    let store = RepoStore::new(root);
    let migration_lints =
        routeloom_scanner_sql::lint_sql_migrations(root, &SqlScanOptions::default());
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);

    let ext_store = open_external_audit_store(root);
    let mut incoming = Vec::new();

    for path in &opts.import_sarif {
        let raw = fs::read_to_string(path).map_err(|err| {
            CliError::Usage(format!(
                "failed to read SARIF file `{}`: {err}",
                path.display()
            ))
        })?;
        let parsed = routeloom_graph::parse_sarif(&raw, None)
            .map_err(|err| CliError::Usage(format!("{}: {err}", path.display())))?;
        incoming.extend(parsed);
    }
    if let Some(path) = &opts.import_lighthouse {
        let raw = fs::read_to_string(path).map_err(|err| {
            CliError::Usage(format!(
                "failed to read Lighthouse JSON `{}`: {err}",
                path.display()
            ))
        })?;
        let parsed = routeloom_graph::parse_lighthouse_json(&raw)
            .map_err(|err| CliError::Usage(format!("{}: {err}", path.display())))?;
        incoming.extend(parsed);
    }
    if let Some(path) = &opts.import_knip {
        let raw = fs::read_to_string(path).map_err(|err| {
            CliError::Usage(format!(
                "failed to read Knip JSON `{}`: {err}",
                path.display()
            ))
        })?;
        let parsed = routeloom_graph::parse_knip_json(&raw)
            .map_err(|err| CliError::Usage(format!("{}: {err}", path.display())))?;
        incoming.extend(parsed);
    }
    if let Some(path) = &opts.import_axe {
        let raw = fs::read_to_string(path).map_err(|err| {
            CliError::Usage(format!(
                "failed to read axe JSON `{}`: {err}",
                path.display()
            ))
        })?;
        let parsed = routeloom_graph::parse_axe_json(&raw, opts.url.as_deref())
            .map_err(|err| CliError::Usage(format!("{}: {err}", path.display())))?;
        incoming.extend(parsed);
    }

    if opts.with_tools {
        let selected: Vec<String> = if opts.tool_filter.is_empty() {
            let has_url = opts.url.as_deref().is_some_and(|u| !u.trim().is_empty());
            routeloom_server::detect_external_tools()
                .into_iter()
                .filter(|t| t.installed && (!t.requires_url || has_url))
                .map(|t| t.id)
                .collect()
        } else {
            opts.tool_filter.clone()
        };
        for tool_id in selected {
            match routeloom_server::run_external_tool(&tool_id, root, opts.url.as_deref(), &graph) {
                Ok((outcome, findings)) => {
                    if let Some(err) = outcome.error {
                        eprintln!("warn: external tool `{}`: {err}", outcome.tool_id);
                    }
                    incoming.extend(findings);
                }
                Err(err) => {
                    eprintln!("warn: external tool `{tool_id}`: {err}");
                }
            }
        }
    }

    let external_findings = if !incoming.is_empty() {
        let correlated = routeloom_graph::correlate_external_findings(&graph, Some(root), incoming);
        if let Some(ref s) = ext_store {
            if let Ok(merged) = s.merge_findings(correlated.clone()) {
                routeloom_graph::correlate_external_findings(&graph, Some(root), merged)
            } else {
                correlated
            }
        } else {
            correlated
        }
    } else if opts.no_stored_external {
        Vec::new()
    } else {
        let stored = ext_store.map_or_default(|s| s.load_findings());
        routeloom_graph::correlate_external_findings(&graph, Some(root), stored)
    };

    Ok(graph.build_audit_report_full(migration_lints, external_findings))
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

pub fn run_diff_ratchet(
    root: &Path,
    base_ref: &str,
) -> Result<routeloom_model::RatchetReport, CliError> {
    let store = RepoStore::new(root);
    let head = ProductGraph::from_snapshot(store.load_snapshot()?);
    let stored_external = open_external_audit_store(root).map_or_default(|s| s.load_findings());
    let correlated_external =
        routeloom_graph::correlate_external_findings(&head, Some(root), stored_external);
    if let Some(base_snap) = routeloom_store::load_snapshot_from_git_ref(root, base_ref)? {
        let base = ProductGraph::from_snapshot(base_snap);
        Ok(routeloom_graph::ratchet::evaluate_ratchet_with_external(
            &base,
            &head,
            base_ref,
            Some(root),
            &correlated_external,
        ))
    } else {
        // No baseline snapshot at `base_ref`: compare head against itself so static
        // repository checks still run without emitting a false score regression.
        let mut report = routeloom_graph::ratchet::evaluate_ratchet_with_external(
            &head,
            &head,
            base_ref,
            Some(root),
            &correlated_external,
        );
        report.markdown = format!(
            "_Note: no `.routeloom/manifest.toml` snapshot found at Git ref `{base_ref}`; baseline set to current score._\n\n{}",
            report.markdown
        );
        Ok(report)
    }
}

pub fn run_verify_contract(
    root: &Path,
    target: &str,
    base_hash: &str,
) -> Result<routeloom_model::ContractVerifyReport, CliError> {
    let trimmed_target = target.trim();
    if trimmed_target.is_empty() {
        return Err(CliError::Usage("target cannot be empty".to_owned()));
    }
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    let (current_hash, markdown) = if let Ok(surface_id) = trimmed_target.parse::<SurfaceId>() {
        let contract = graph.compile_page_contract(&surface_id)?;
        (contract.contract_hash, contract.markdown)
    } else {
        let contract = graph.compile_feature_contract(trimmed_target)?;
        (contract.contract_hash, contract.markdown)
    };
    Ok(routeloom_graph::ratchet::verify_contract(
        trimmed_target,
        base_hash,
        &current_hash,
        &markdown,
    ))
}

pub fn run_slice(root: &Path, zone: &str) -> Result<routeloom_model::FeatureSlicePlan, CliError> {
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    Ok(graph.compute_feature_slices(zone)?)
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

pub fn run_probe_run(
    root: &Path,
    url: &str,
    explicit_surface: Option<&str>,
) -> Result<routeloom_server::ProbeRunReport, CliError> {
    let report = routeloom_server::run_dom_probe_with_root(url, Some(root))?;
    if let Some(raw_id) = explicit_surface {
        let sid: SurfaceId = raw_id.parse()?;
        let store = RepoStore::new(root);
        let snapshot = store.load_snapshot()?;
        let mut surface = snapshot.surfaces.get(&sid).cloned().ok_or_else(|| {
            CliError::Usage(format!("surface `{sid}` not found in .routeloom/surfaces/"))
        })?;
        surface.dom_probe_findings.clone_from(&report.findings);
        surface.updated_at = chrono::Utc::now();
        store.save_surface(&mut surface)?;
    }
    Ok(report)
}

/// Summary emitted by `routeloom probe import`.
#[derive(Debug, Serialize)]
pub struct ProbeImportOutput {
    pub surfaces_updated: usize,
    pub findings_imported: usize,
    pub surface_ids: Vec<SurfaceId>,
    pub unmatched_keys: Vec<String>,
}

/// Imports `DomProbeFinding` entries from a JSON file into matching surfaces.
///
/// Supported JSON shapes:
/// - Array of findings (with optional `surface_id` or `route_pattern` per entry; or plain
///   `DomProbeFinding` objects when `--surface <surf_id>` is supplied).
/// - Map keyed by `surface_id` or `route_pattern` -> `Vec<DomProbeFinding>`.
/// - Object `{ "findings": [...], "surface_id"?: "...", "route_pattern"?: "..." }`.
pub fn run_probe_import(
    root: &Path,
    file: &Path,
    explicit_surface: Option<&str>,
    replace: bool,
) -> Result<ProbeImportOutput, CliError> {
    let raw = fs::read_to_string(file)?;
    let value: Value = serde_json::from_str(&raw)?;

    let store = RepoStore::new(root);
    let snapshot = store.load_snapshot()?;

    let mut by_route: BTreeMap<String, SurfaceId> = BTreeMap::new();
    for surface in snapshot.surfaces.values() {
        if let Some(binding) = &surface.code_binding {
            by_route.insert(binding.route_pattern.trim().to_owned(), surface.id.clone());
        }
    }

    let resolve_surface = |key: &str| -> Option<SurfaceId> {
        let trimmed = key.trim();
        if let Ok(sid) = trimmed.parse::<SurfaceId>() {
            if snapshot.surfaces.contains_key(&sid) {
                return Some(sid);
            }
        }
        by_route.get(trimmed).cloned()
    };

    let default_target = match explicit_surface {
        Some(raw_id) => {
            let sid: SurfaceId = raw_id.parse()?;
            if !snapshot.surfaces.contains_key(&sid) {
                return Err(CliError::Usage(format!(
                    "surface `{sid}` not found in .routeloom/surfaces/"
                )));
            }
            Some(sid)
        }
        None => None,
    };

    let mut grouped: BTreeMap<SurfaceId, Vec<DomProbeFinding>> = BTreeMap::new();
    let mut unmatched_keys: Vec<String> = Vec::new();
    collect_probe_findings(
        value,
        default_target.as_ref(),
        &resolve_surface,
        &mut grouped,
        &mut unmatched_keys,
    )?;

    unmatched_keys.sort();
    unmatched_keys.dedup();

    let mut surface_ids = Vec::new();
    let mut findings_imported = 0_usize;
    let now = chrono::Utc::now();

    for (sid, findings) in grouped {
        let Some(mut surface) = snapshot.surfaces.get(&sid).cloned() else {
            continue;
        };
        findings_imported += findings.len();
        if replace {
            surface.dom_probe_findings = findings;
        } else {
            surface.dom_probe_findings.extend(findings);
        }
        surface.updated_at = now;
        store.save_surface(&mut surface)?;
        surface_ids.push(sid);
    }

    Ok(ProbeImportOutput {
        surfaces_updated: surface_ids.len(),
        findings_imported,
        surface_ids,
        unmatched_keys,
    })
}

fn collect_probe_findings(
    value: Value,
    default_target: Option<&SurfaceId>,
    resolve_surface: &impl Fn(&str) -> Option<SurfaceId>,
    grouped: &mut BTreeMap<SurfaceId, Vec<DomProbeFinding>>,
    unmatched_keys: &mut Vec<String>,
) -> Result<(), CliError> {
    match value {
        Value::Array(items) => collect_probe_array(
            items,
            None,
            default_target,
            resolve_surface,
            grouped,
            unmatched_keys,
        ),
        Value::Object(map) => {
            if let Some(findings_val) = map.get("findings") {
                let top_key = map
                    .get("surface_id")
                    .and_then(Value::as_str)
                    .or_else(|| map.get("route_pattern").and_then(Value::as_str));
                let Value::Array(items) = findings_val.clone() else {
                    return Err(CliError::Usage(
                        "`findings` field must be a JSON array".to_owned(),
                    ));
                };
                collect_probe_array(
                    items,
                    top_key,
                    default_target,
                    resolve_surface,
                    grouped,
                    unmatched_keys,
                )
            } else {
                for (key, findings_val) in map {
                    let findings: Vec<DomProbeFinding> = serde_json::from_value(findings_val)?;
                    if let Some(sid) = resolve_surface(&key).or_else(|| default_target.cloned()) {
                        grouped.entry(sid).or_default().extend(findings);
                    } else {
                        unmatched_keys.push(key);
                    }
                }
                Ok(())
            }
        }
        _ => Err(CliError::Usage(
            "probe import JSON must be an array or object".to_owned(),
        )),
    }
}

fn collect_probe_array(
    items: Vec<Value>,
    top_key: Option<&str>,
    default_target: Option<&SurfaceId>,
    resolve_surface: &impl Fn(&str) -> Option<SurfaceId>,
    grouped: &mut BTreeMap<SurfaceId, Vec<DomProbeFinding>>,
    unmatched_keys: &mut Vec<String>,
) -> Result<(), CliError> {
    for item in items {
        let key = item
            .get("surface_id")
            .and_then(Value::as_str)
            .or_else(|| item.get("route_pattern").and_then(Value::as_str))
            .or(top_key)
            .map(str::to_owned);
        let finding: DomProbeFinding = serde_json::from_value(item)?;
        match key {
            Some(k) => match resolve_surface(&k) {
                Some(sid) => grouped.entry(sid).or_default().push(finding),
                None => unmatched_keys.push(k),
            },
            None => {
                if let Some(sid) = default_target.cloned() {
                    grouped.entry(sid).or_default().push(finding);
                } else {
                    return Err(CliError::Usage(
                        "missing `surface_id`/`route_pattern` and no `--surface` provided"
                            .to_owned(),
                    ));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::{TimeZone, Utc};
    use routeloom_model::{
        BindingConfidence, BindingOrigin, CodeBinding, DomainObject, Fidelity, ObjectField,
        ObjectId, RelativePath, RevHash, Surface, SurfaceId, SurfaceKind, SurfaceStates,
        SurfaceStatus,
    };
    use tempfile::TempDir;

    use super::*;

    fn ts() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 24, 12, 0, 0)
            .single()
            .expect("ts")
    }

    #[test]
    fn compliance_export_and_signals_import_roundtrip() {
        let dir = TempDir::new().expect("tempdir");
        let store = RepoStore::new(dir.path());
        store.init("cli-p6b", "CLI compliance test").expect("init");

        let mut obj = DomainObject {
            id: "obj_01j00000000000000000000099"
                .parse::<ObjectId>()
                .expect("obj id"),
            name: "Account".to_owned(),
            description: String::new(),
            table_name: Some("accounts".to_owned()),
            rls_enabled: Some(false),
            created_at: ts(),
            updated_at: ts(),
            rev_hash: "00000000".parse::<RevHash>().expect("hash"),
            endpoints: Vec::new(),
            fields: vec![ObjectField {
                name: "email".to_owned(),
                field_type: "text".to_owned(),
                required: true,
                notes: String::new(),
            }],
            raw_policies: Vec::new(),
            endpoint_audits: Vec::new(),
            rls_matrix: BTreeMap::new(),
            validated_refs: BTreeMap::new(),
            lifecycle: None,
        };
        store.save_object(&mut obj).expect("save obj");

        let surf_id = "surf_01j00000000000000000000099"
            .parse::<SurfaceId>()
            .expect("surf id");
        let mut surface = Surface {
            id: surf_id.clone(),
            title: "Account Settings".to_owned(),
            summary: String::new(),
            kind: SurfaceKind::Page,
            channel: None,
            fidelity: Fidelity::LiveMockup,
            status: SurfaceStatus::Existing,
            archetype: None,
            zone: Some("settings".to_owned()),
            external_entry: false,
            object_refs: vec![obj.id.clone()],
            direct_object_refs: vec![obj.id.clone()],
            replaces_surface_id: None,
            code_binding: Some(CodeBinding {
                route_pattern: "/settings/account".to_owned(),
                entry_file: RelativePath::try_from("app/settings/account/page.tsx".to_owned())
                    .expect("path"),
                fingerprint: "fp1".to_owned(),
                origin: BindingOrigin::Manual,
                confidence: BindingConfidence::Exact,
            }),
            states: SurfaceStates::default(),
            edges: Vec::new(),
            signals: Vec::new(),
            dom_probe_findings: Vec::new(),
            wireframe: None,
            validated_refs: BTreeMap::new(),
            created_at: ts(),
            updated_at: ts(),
            rev_hash: "00000000".parse::<RevHash>().expect("hash"),
        };
        store.save_surface(&mut surface).expect("save surface");

        let report = run_compliance_export(dir.path()).expect("compliance export");
        assert_eq!(report.project_name, "cli-p6b");
        assert_eq!(report.pii_without_rls_count, 1);
        assert!(report.audit_trail_markdown.contains("`email`"));

        let signal_file = dir.path().join("signals.json");
        fs::write(
            &signal_file,
            serde_json::json!({
                "source": "lcp",
                "items": [{
                    "route_pattern": "/settings/account",
                    "severity": "warning",
                    "summary": "LCP 3.8s on mobile",
                    "count": 7
                }]
            })
            .to_string(),
        )
        .expect("write signals");

        let res = run_signals_import(dir.path(), &signal_file).expect("signals import");
        assert_eq!(res.updated_surfaces, 1);
        assert_eq!(res.unmatched_count, 0);
        assert_eq!(res.signals_ingested, 1);

        let snap = store.load_snapshot().expect("reload");
        assert_eq!(snap.surfaces[&surf_id].signals.len(), 1);
        assert_eq!(snap.surfaces[&surf_id].signals[0].source, "lcp");
    }
}
