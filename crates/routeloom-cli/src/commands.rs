use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use chrono::Utc;
use routeloom_graph::{DiagnosticScope, ProductGraph};
use routeloom_model::{
    CodeBinding, DiagnosticCode, DiagnosticReport, DiagnosticSeverity, EntityId, Fidelity, RevHash,
    Surface, SurfaceEdge, SurfaceId, SurfaceStatus,
};
use routeloom_ports::{
    compute_scan_diff, DefaultTrackerExporter, ScanDiff, ScanOptions, ScanResult, ScannerPort,
    TrackerPort,
};
use routeloom_scanner_nextjs::NextjsScanner;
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
pub struct ScanApplySummary {
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub edges_wired: usize,
}

#[derive(Debug, Serialize)]
pub struct ScanOutput {
    pub initialized: bool,
    pub applied: bool,
    pub scan: ScanResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<ScanDiff>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apply_summary: Option<ScanApplySummary>,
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

    let (snapshot_opt, options) = if manifest_exists {
        let snapshot = store.load_snapshot()?;
        let opts = ScanOptions::from(&snapshot.manifest.scanners.nextjs);
        (Some(snapshot), opts)
    } else if apply {
        return Err(CliError::Store(
            routeloom_store::StoreError::NotInitialized(root.to_path_buf()),
        ));
    } else {
        (None, ScanOptions::default())
    };

    let scan = NextjsScanner.scan(root, &options)?;

    let Some(snapshot) = snapshot_opt else {
        return Ok(ScanOutput {
            initialized: false,
            applied: false,
            scan,
            diff: None,
            apply_summary: None,
        });
    };

    let diff = compute_scan_diff(&snapshot.surfaces, &scan);
    if !apply {
        return Ok(ScanOutput {
            initialized: true,
            applied: false,
            scan,
            diff: Some(diff),
            apply_summary: None,
        });
    }

    let apply_summary = apply_scan_results(&store, &snapshot.surfaces, &scan)?;
    Ok(ScanOutput {
        initialized: true,
        applied: true,
        scan,
        diff: Some(diff),
        apply_summary: Some(apply_summary),
    })
}

fn apply_scan_results(
    store: &RepoStore,
    existing: &BTreeMap<SurfaceId, Surface>,
    scan: &ScanResult,
) -> Result<ScanApplySummary, CliError> {
    let now = Utc::now();
    let placeholder_hash: RevHash = "00000000".parse()?;

    let mut by_route: BTreeMap<String, SurfaceId> = BTreeMap::new();
    let mut by_entry: BTreeMap<String, SurfaceId> = BTreeMap::new();
    for surface in existing.values() {
        if let Some(binding) = &surface.code_binding {
            by_route.insert(binding.route_pattern.clone(), surface.id.clone());
            by_entry.insert(binding.entry_file.as_str().to_owned(), surface.id.clone());
        }
    }

    // First pass: assign stable SurfaceIds for every discovered route so edges resolve in-pass.
    let mut working: BTreeMap<SurfaceId, (Surface, bool, bool)> = BTreeMap::new();
    let mut route_to_id = by_route.clone();
    let mut created = 0_usize;

    for discovered in &scan.surfaces {
        let matched_id = by_route
            .get(&discovered.route_pattern)
            .or_else(|| by_entry.get(discovered.entry_file.as_str()))
            .cloned();

        let binding = CodeBinding {
            route_pattern: discovered.route_pattern.clone(),
            entry_file: discovered.entry_file.clone(),
            fingerprint: discovered.fingerprint.clone(),
            origin: discovered.origin,
            confidence: discovered.confidence,
        };

        if let Some(id) = matched_id {
            let mut surface = existing[&id].clone();
            let before_binding = surface.code_binding.clone();
            let before_states = surface.states.clone();
            surface.code_binding = Some(binding);
            surface.status = SurfaceStatus::Existing;
            surface.states = discovered.states.clone();
            let changed = before_binding != surface.code_binding || before_states != surface.states;
            route_to_id.insert(discovered.route_pattern.clone(), id.clone());
            working.insert(id, (surface, false, changed));
        } else {
            let id = SurfaceId::generate();
            created += 1;
            let surface = Surface {
                id: id.clone(),
                title: discovered.title.clone(),
                summary: format!("Discovered route `{}`", discovered.route_pattern),
                kind: discovered.kind,
                channel: None,
                fidelity: Fidelity::LiveMockup,
                status: SurfaceStatus::Existing,
                archetype: None,
                code_binding: Some(binding),
                states: discovered.states.clone(),
                edges: Vec::new(),
                wireframe: None,
                validated_refs: BTreeMap::new(),
                created_at: now,
                updated_at: now,
                rev_hash: placeholder_hash.clone(),
            };
            route_to_id.insert(discovered.route_pattern.clone(), id.clone());
            working.insert(id, (surface, true, true));
        }
    }

    let edges_wired = wire_discovered_edges(scan, &route_to_id, &mut working);

    let mut updated = 0_usize;
    let mut unchanged = 0_usize;
    for (mut surface, is_new, changed) in working.into_values() {
        if is_new {
            store.save_surface(&mut surface)?;
        } else if changed {
            surface.updated_at = now;
            store.save_surface(&mut surface)?;
            updated += 1;
        } else {
            unchanged += 1;
        }
    }

    Ok(ScanApplySummary {
        created,
        updated,
        unchanged,
        edges_wired,
    })
}

fn wire_discovered_edges(
    scan: &ScanResult,
    route_to_id: &BTreeMap<String, SurfaceId>,
    working: &mut BTreeMap<SurfaceId, (Surface, bool, bool)>,
) -> usize {
    let mut edges_wired = 0_usize;
    for discovered in &scan.surfaces {
        let Some(src_id) = route_to_id.get(&discovered.route_pattern).cloned() else {
            continue;
        };
        let Some((surface, _is_new, changed)) = working.get_mut(&src_id) else {
            continue;
        };

        let mut existing_edge_keys: BTreeSet<(SurfaceId, routeloom_model::EdgeKind)> = surface
            .edges
            .iter()
            .map(|e| (e.target_id.clone(), e.kind))
            .collect();

        for edge in &discovered.edges {
            if edge.target_route == discovered.route_pattern {
                continue;
            }
            let Some(target_id) = route_to_id.get(&edge.target_route) else {
                continue;
            };
            let key = (target_id.clone(), edge.kind);
            if existing_edge_keys.insert(key) {
                surface.edges.push(SurfaceEdge {
                    target_id: target_id.clone(),
                    kind: edge.kind,
                    trigger: edge.trigger.clone(),
                    from_state: None,
                    to_state: None,
                    preserves_context: None,
                });
                edges_wired += 1;
                *changed = true;
            }
        }
    }
    edges_wired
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
) -> Result<CompileResult, CliError> {
    let store = RepoStore::new(root);
    let graph = ProductGraph::from_snapshot(store.load_snapshot()?);
    let bundle = graph.compile_product_spec();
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
