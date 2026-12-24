//! External open-source audit tool discovery, safe read-only execution (no shell),
//! and off-repo storage (`$XDG_DATA_HOME/routeloom/<repo>/external-findings.json`).

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use axum::extract::{Query, State};
use axum::Json;
use rand::RngCore;
use routeloom_graph::{
    correlate_external_findings, parse_external_audit, prioritize_and_cap_findings, ProductGraph,
    MAX_EXTERNAL_FINDINGS,
};
use routeloom_model::{
    AuditReport, DaemonEvent, ExternalAuditFinding, ExternalAuditFormat, ExternalToolRunOutcome,
    ExternalToolStatus,
};
use routeloom_ports::SqlScanOptions;
use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use crate::error::ServerError;
use crate::probe_runner::{find_axe_core_script, validate_loopback_probe_url};
use crate::state::AppState;

const VERSION_TIMEOUT: Duration = Duration::from_secs(2);
const DEFAULT_RUN_TIMEOUT: Duration = Duration::from_secs(60);

struct ToolSpec {
    id: &'static str,
    name: &'static str,
    binary: &'static str,
    category: &'static str,
    license: &'static str,
    supports_sarif: bool,
    requires_url: bool,
    install_hint: &'static str,
}

const TOOL_SPECS: &[ToolSpec] = &[
    ToolSpec {
        id: "semgrep",
        name: "Semgrep OSS",
        category: "sast",
        binary: "semgrep",
        license: "LGPL-2.1",
        supports_sarif: true,
        requires_url: false,
        install_hint: "pipx install semgrep (ou brew install semgrep)",
    },
    ToolSpec {
        id: "gitleaks",
        name: "Gitleaks",
        category: "secrets",
        binary: "gitleaks",
        license: "MIT",
        supports_sarif: true,
        requires_url: false,
        install_hint: "brew install gitleaks (ou binary GitHub releases)",
    },
    ToolSpec {
        id: "osv-scanner",
        name: "OSV-Scanner",
        category: "dependencies",
        binary: "osv-scanner",
        license: "Apache-2.0",
        supports_sarif: true,
        requires_url: false,
        install_hint: "go install github.com/google/osv-scanner/cmd/osv-scanner@latest",
    },
    ToolSpec {
        id: "trivy",
        name: "Trivy",
        category: "dependencies",
        binary: "trivy",
        license: "Apache-2.0",
        supports_sarif: true,
        requires_url: false,
        install_hint: "brew install trivy (ou apt/yum repo Aqua Security)",
    },
    ToolSpec {
        id: "oxlint",
        name: "Oxlint",
        category: "lint",
        binary: "oxlint",
        license: "MIT",
        supports_sarif: true,
        requires_url: false,
        install_hint: "npm i -g oxlint (ou pnpm add -D oxlint)",
    },
    ToolSpec {
        id: "squawk",
        name: "Squawk",
        category: "sql",
        binary: "squawk",
        license: "GPL-3.0",
        supports_sarif: false,
        requires_url: false,
        install_hint: "npm i -g squawk-cli (ou cargo install squawk-cli)",
    },
    ToolSpec {
        id: "knip",
        name: "Knip",
        category: "dead_code",
        binary: "knip",
        license: "ISC",
        supports_sarif: false,
        requires_url: false,
        install_hint: "npm i -g knip (ou pnpm add -D knip)",
    },
    ToolSpec {
        id: "lighthouse",
        name: "Lighthouse",
        category: "performance",
        binary: "lighthouse",
        license: "Apache-2.0",
        supports_sarif: false,
        requires_url: true,
        install_hint: "npm i -g lighthouse",
    },
];

/// Persists correlated external audit findings outside the target Git repository.
pub struct ExternalAuditStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl ExternalAuditStore {
    /// Opens `external-findings.json` inside the off-repo `base_dir`.
    #[must_use]
    pub fn new_at(base_dir: &Path) -> Self {
        Self {
            path: base_dir.join("external-findings.json"),
            lock: Mutex::new(()),
        }
    }

    /// Returns the absolute off-repo path of `external-findings.json`.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads stored external findings (returning an empty vector if missing or unreadable).
    #[must_use]
    pub fn load_findings(&self) -> Vec<ExternalAuditFinding> {
        let Ok(_guard) = self.lock.lock() else {
            return Vec::new();
        };
        read_findings_unlocked(&self.path)
    }

    /// Replaces findings for every tool represented in `incoming` while preserving other tools,
    /// deduplicates by ID, writes atomically, and returns the merged list.
    pub fn merge_findings(
        &self,
        incoming: Vec<ExternalAuditFinding>,
    ) -> Result<Vec<ExternalAuditFinding>, ServerError> {
        let Ok(_guard) = self.lock.lock() else {
            return Err(ServerError::Conflict(
                "external audit store lock poisoned".to_owned(),
            ));
        };
        let mut by_id: BTreeMap<String, ExternalAuditFinding> = BTreeMap::new();
        for existing in read_findings_unlocked(&self.path) {
            by_id.insert(existing.id.clone(), existing);
        }
        for item in incoming {
            by_id.insert(item.id.clone(), item);
        }
        let merged =
            prioritize_and_cap_findings(by_id.into_values().collect(), MAX_EXTERNAL_FINDINGS);
        write_findings_unlocked(&self.path, &merged)?;
        Ok(merged)
    }

    /// Clears all stored findings, or only those matching `tool_filter` (case-insensitive).
    pub fn clear(&self, tool_filter: Option<&str>) -> Result<usize, ServerError> {
        let Ok(_guard) = self.lock.lock() else {
            return Err(ServerError::Conflict(
                "external audit store lock poisoned".to_owned(),
            ));
        };
        let remaining: Vec<ExternalAuditFinding> =
            match tool_filter.map(str::trim).filter(|s| !s.is_empty()) {
                Some(filter) => read_findings_unlocked(&self.path)
                    .into_iter()
                    .filter(|f| !f.tool.eq_ignore_ascii_case(filter))
                    .collect(),
                None => Vec::new(),
            };
        write_findings_unlocked(&self.path, &remaining)?;
        Ok(remaining.len())
    }
}

fn read_findings_unlocked(path: &Path) -> Vec<ExternalAuditFinding> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<ExternalAuditFinding>>(&raw).unwrap_or_default()
}

fn write_findings_unlocked(
    path: &Path,
    findings: &[ExternalAuditFinding],
) -> Result<(), ServerError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(findings)?;
    let mut nonce = [0_u8; 6];
    rand::rng().fill_bytes(&mut nonce);
    let tmp_name = format!(
        ".external-findings.{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}.tmp",
        nonce[0], nonce[1], nonce[2], nonce[3], nonce[4], nonce[5]
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, json)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Detects supported external open-source audit CLI binaries on `PATH` (read-only, no shell).
#[must_use]
pub fn detect_external_tools() -> Vec<ExternalToolStatus> {
    TOOL_SPECS
        .iter()
        .map(|spec| {
            let binary_path = find_in_path(spec.binary);
            let version = binary_path
                .as_deref()
                .and_then(|bin| probe_tool_version(bin, spec.id));
            ExternalToolStatus {
                id: spec.id.to_owned(),
                name: spec.name.to_owned(),
                category: spec.category.to_owned(),
                license: spec.license.to_owned(),
                installed: binary_path.is_some(),
                binary_path: binary_path.map(|p| p.to_string_lossy().into_owned()),
                version,
                supports_sarif: spec.supports_sarif,
                requires_url: spec.requires_url,
                install_hint: spec.install_hint.to_owned(),
            }
        })
        .collect()
}

/// Finds an executable binary on `PATH` without invoking a shell.
fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if candidate.is_file() && is_executable(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let win_cand = dir.join(format!("{binary}.{ext}"));
                if win_cand.is_file() {
                    return Some(win_cand);
                }
            }
        }
    }
    None
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

fn probe_tool_version(binary: &Path, tool_id: &str) -> Option<String> {
    let args: &[&str] = match tool_id {
        "gitleaks" => &["version"],
        _ => &["--version"],
    };
    let (status, stdout, _) = run_command_with_timeout(binary, args, None, VERSION_TIMEOUT).ok()?;
    if !status {
        return None;
    }
    stdout
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| {
            let trimmed = if line.len() > 48 { &line[..48] } else { line };
            trimmed.to_owned()
        })
}

/// Executes a single supported external audit tool strictly in read-only mode without a shell.
#[allow(clippy::too_many_lines)]
pub fn run_external_tool(
    tool_id: &str,
    repo_root: &Path,
    loopback_url: Option<&str>,
    graph: &ProductGraph,
) -> Result<(ExternalToolRunOutcome, Vec<ExternalAuditFinding>), ServerError> {
    let started = Instant::now();
    let spec = TOOL_SPECS
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case(tool_id.trim()))
        .ok_or_else(|| ServerError::BadRequest(format!("unsupported external tool `{tool_id}`")))?;

    let Some(binary) = find_in_path(spec.binary) else {
        return Ok((
            ExternalToolRunOutcome {
                tool_id: spec.id.to_owned(),
                ran: false,
                findings_count: 0,
                duration_ms: 0,
                error: Some(format!(
                    "`{}` not installed ({})",
                    spec.binary, spec.install_hint
                )),
            },
            Vec::new(),
        ));
    };

    let tmp_dir = TempDir::new()?;
    let (args, output_file, format) = match spec.id {
        "semgrep" => (
            vec!["scan", "--sarif", "--quiet", "--metrics=off", "."]
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            None,
            ExternalAuditFormat::Sarif,
        ),
        "gitleaks" => {
            let out = tmp_dir.path().join("gitleaks.sarif");
            // Audit the active working tree (`dir`) so cleaned historical commits do not penalize HEAD;
            // full git history remains audited by `gitleaks detect` in CI.
            let cmd_args = vec![
                "dir".to_owned(),
                ".".to_owned(),
                "--no-banner".to_owned(),
                "--redact".to_owned(),
                "--report-format".to_owned(),
                "sarif".to_owned(),
                "--report-path".to_owned(),
                out.to_string_lossy().into_owned(),
            ];
            (cmd_args, Some(out), ExternalAuditFormat::Sarif)
        }
        "osv-scanner" => (
            vec![
                "scan".to_owned(),
                "--recursive".to_owned(),
                "--format".to_owned(),
                "sarif".to_owned(),
                ".".to_owned(),
            ],
            None,
            ExternalAuditFormat::Sarif,
        ),
        "trivy" => (
            vec![
                "fs".to_owned(),
                "--format".to_owned(),
                "sarif".to_owned(),
                "--quiet".to_owned(),
                ".".to_owned(),
            ],
            None,
            ExternalAuditFormat::Sarif,
        ),
        "oxlint" => (
            vec!["--format".to_owned(), "sarif".to_owned(), ".".to_owned()],
            None,
            ExternalAuditFormat::Sarif,
        ),
        "squawk" => {
            let mig_dir = [
                "supabase/migrations",
                "migrations",
                "prisma/migrations",
                "drizzle",
            ]
            .into_iter()
            .map(|d| repo_root.join(d))
            .find(|p| p.is_dir());
            let Some(dir) = mig_dir else {
                return Ok((
                    ExternalToolRunOutcome {
                        tool_id: spec.id.to_owned(),
                        ran: false,
                        findings_count: 0,
                        duration_ms: 0,
                        error: Some("no SQL migrations directory found".to_owned()),
                    },
                    Vec::new(),
                ));
            };
            (
                vec![
                    "--reporter=json".to_owned(),
                    dir.to_string_lossy().into_owned(),
                ],
                None,
                ExternalAuditFormat::Sarif,
            )
        }
        "knip" => (
            vec![
                "--reporter".to_owned(),
                "json".to_owned(),
                "--no-progress".to_owned(),
            ],
            None,
            ExternalAuditFormat::Knip,
        ),
        "lighthouse" => {
            let Some(raw_url) = loopback_url.filter(|s| !s.trim().is_empty()) else {
                return Ok((
                    ExternalToolRunOutcome {
                        tool_id: spec.id.to_owned(),
                        ran: false,
                        findings_count: 0,
                        duration_ms: 0,
                        error: Some("lighthouse requires a loopback --url".to_owned()),
                    },
                    Vec::new(),
                ));
            };
            let validated = validate_loopback_probe_url(raw_url)?;
            let out = tmp_dir.path().join("lighthouse.json");
            (
                vec![
                    validated.url,
                    "--output=json".to_owned(),
                    format!("--output-path={}", out.to_string_lossy()),
                    "--chrome-flags=--headless=new --no-sandbox --disable-gpu".to_owned(),
                    "--quiet".to_owned(),
                ],
                Some(out),
                ExternalAuditFormat::Lighthouse,
            )
        }
        _ => {
            return Err(ServerError::BadRequest(format!(
                "unsupported external tool `{}`",
                spec.id
            )));
        }
    };

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let run_res =
        run_command_with_timeout(&binary, &arg_refs, Some(repo_root), DEFAULT_RUN_TIMEOUT);
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let (_ok, stdout, stderr) = match run_res {
        Ok(tuple) => tuple,
        Err(err) => {
            return Ok((
                ExternalToolRunOutcome {
                    tool_id: spec.id.to_owned(),
                    ran: false,
                    findings_count: 0,
                    duration_ms,
                    error: Some(err),
                },
                Vec::new(),
            ));
        }
    };

    let raw_payload = if let Some(out_path) = output_file {
        fs::read_to_string(&out_path).unwrap_or_else(|_| stdout.clone())
    } else {
        stdout
    };

    if raw_payload.trim().is_empty() {
        let err_msg = if stderr.trim().is_empty() {
            "tool produced empty output".to_owned()
        } else {
            stderr.lines().next().unwrap_or("tool error").to_owned()
        };
        return Ok((
            ExternalToolRunOutcome {
                tool_id: spec.id.to_owned(),
                ran: true,
                findings_count: 0,
                duration_ms,
                error: Some(err_msg),
            },
            Vec::new(),
        ));
    }

    // Normalize tool-specific JSON outputs (Squawk JSON -> SARIF 2.1.0, strip Knip preamble).
    let normalized_payload = if spec.id == "squawk" {
        squawk_json_to_sarif(&raw_payload).unwrap_or_else(|| raw_payload.clone())
    } else if spec.id == "knip" {
        raw_payload
            .find('{')
            .map_or_else(|| raw_payload.clone(), |idx| raw_payload[idx..].to_owned())
    } else {
        raw_payload
    };

    // Linters commonly exit non-zero when findings exist, so always parse output before erroring.
    match parse_external_audit(format, &normalized_payload, Some(spec.id), loopback_url) {
        Ok(parsed) => {
            let correlated = correlate_external_findings(graph, Some(repo_root), parsed);
            Ok((
                ExternalToolRunOutcome {
                    tool_id: spec.id.to_owned(),
                    ran: true,
                    findings_count: correlated.len(),
                    duration_ms,
                    error: None,
                },
                correlated,
            ))
        }
        Err(parse_err) => Ok((
            ExternalToolRunOutcome {
                tool_id: spec.id.to_owned(),
                ran: true,
                findings_count: 0,
                duration_ms,
                error: Some(parse_err),
            },
            Vec::new(),
        )),
    }
}

const SQUAWK_RECENT_MIGRATIONS: usize = 5;

fn squawk_json_to_sarif(raw: &str) -> Option<String> {
    let start = raw.find('[')?;
    let items: Vec<serde_json::Value> = serde_json::from_str(&raw[start..]).ok()?;

    // Keep original severity only on the most recent SQL migration files; downgrade older
    // already-applied migrations to `note` (Info) so they remain visible without distorting scores.
    let mut unique_files: BTreeSet<String> = BTreeSet::new();
    for item in &items {
        if let Some(f) = item.get("file").and_then(serde_json::Value::as_str) {
            if !f.is_empty() {
                unique_files.insert(f.to_owned());
            }
        }
    }
    let recent_files: BTreeSet<String> = unique_files
        .into_iter()
        .rev()
        .take(SQUAWK_RECENT_MIGRATIONS)
        .collect();

    let mut results = Vec::with_capacity(items.len());
    for item in items {
        let rule_id = item
            .get("rule_name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("squawk-rule");
        let file = item
            .get("file")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let is_recent = file.is_empty() || recent_files.contains(file);
        let level_raw = item
            .get("level")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("Warning");
        let level = if is_recent {
            match level_raw.to_ascii_lowercase().as_str() {
                "error" => "error",
                "info" | "note" => "note",
                _ => "warning",
            }
        } else {
            "note"
        };
        let msg = item
            .get("message")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(rule_id);
        let help = item.get("help").and_then(serde_json::Value::as_str);
        let prefix = if is_recent { "" } else { "[historique] " };
        let full_msg = match help {
            Some(h) if !h.trim().is_empty() => format!("{prefix}{msg} ({h})"),
            _ => format!("{prefix}{msg}"),
        };
        let line = item
            .get("line")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(1)
            .max(1);
        results.push(serde_json::json!({
            "ruleId": rule_id,
            "level": level,
            "message": { "text": full_msg },
            "locations": [{
                "physicalLocation": {
                    "artifactLocation": { "uri": file },
                    "region": { "startLine": line }
                }
            }]
        }));
    }
    let sarif = serde_json::json!({
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": { "name": "squawk" } },
            "results": results
        }]
    });
    serde_json::to_string(&sarif).ok()
}

fn run_command_with_timeout(
    binary: &Path,
    args: &[&str],
    cwd: Option<&Path>,
    timeout: Duration,
) -> Result<(bool, String, String), String> {
    let mut cmd = Command::new(binary);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("failed to spawn `{}`: {err}", binary.display()))?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let stdout_handle = thread::spawn(move || {
        let mut buf = String::new();
        if let Some(mut pipe) = stdout_pipe.take() {
            let _ = std::io::Read::read_to_string(&mut pipe, &mut buf);
        }
        buf
    });
    let stderr_handle = thread::spawn(move || {
        let mut buf = String::new();
        if let Some(mut pipe) = stderr_pipe.take() {
            let _ = std::io::Read::read_to_string(&mut pipe, &mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("timed out after {}s", timeout.as_secs()));
            }
            Ok(None) => thread::sleep(Duration::from_millis(40)),
            Err(err) => return Err(format!("failed waiting on child process: {err}")),
        }
    };

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();
    Ok((status.success(), stdout, stderr))
}

// ---------------------------------------------------------------------------
// HTTP handlers
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct ToolsResponse {
    pub tools: Vec<ExternalToolStatus>,
    pub stored_findings_count: usize,
    pub stored_tools: Vec<String>,
    pub axe_core_available: bool,
}

#[derive(Debug, Deserialize)]
pub struct ImportExternalAuditRequest {
    pub format: ExternalAuditFormat,
    pub payload: String,
    #[serde(default)]
    pub tool_name: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ImportExternalAuditResponse {
    pub imported_count: usize,
    pub total_stored: usize,
    pub findings: Vec<ExternalAuditFinding>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RunExternalToolsRequest {
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RunExternalToolsResponse {
    pub outcomes: Vec<ExternalToolRunOutcome>,
    pub total_findings: usize,
    pub report: AuditReport,
}

#[derive(Debug, Default, Deserialize)]
pub struct ClearExternalAuditQuery {
    #[serde(default)]
    pub tool: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ClearExternalAuditResponse {
    pub remaining: usize,
}

/// `GET /api/tools` — lists detected open-source audit CLI tools, `axe-core` availability,
/// and stored external finding statistics.
pub async fn get_tools(State(state): State<Arc<AppState>>) -> Json<ToolsResponse> {
    let repo_root = state.store.repo_root().to_path_buf();
    let tools = tokio::task::spawn_blocking(detect_external_tools)
        .await
        .unwrap_or_default();
    let stored = state.external_audit.load_findings();
    let stored_tools: Vec<String> = stored
        .iter()
        .map(|f| f.tool.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let axe_core_available = find_axe_core_script(Some(&repo_root)).is_some();

    Json(ToolsResponse {
        tools,
        stored_findings_count: stored.len(),
        stored_tools,
        axe_core_available,
    })
}

/// `POST /api/audit/import` — parses a SARIF 2.1.0 / Lighthouse / Knip / `axe-core` payload,
/// correlates findings onto the product graph, and persists them off-repo.
pub async fn post_audit_import(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportExternalAuditRequest>,
) -> Result<Json<ImportExternalAuditResponse>, ServerError> {
    if req.payload.trim().is_empty() {
        return Err(ServerError::BadRequest(
            "audit import payload cannot be empty".to_owned(),
        ));
    }

    let parsed = parse_external_audit(
        req.format,
        &req.payload,
        req.tool_name.as_deref(),
        req.url.as_deref(),
    )
    .map_err(ServerError::BadRequest)?;

    let correlated = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        correlate_external_findings(&guard, Some(state.store.repo_root()), parsed)
    };
    let imported_count = correlated.len();
    let merged = state.external_audit.merge_findings(correlated.clone())?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });

    Ok(Json(ImportExternalAuditResponse {
        imported_count,
        total_stored: merged.len(),
        findings: correlated,
    }))
}

/// `POST /api/audit/run-tools` — runs requested (or all installed) external open-source audit
/// tools in read-only mode, merges correlated findings, and returns the updated [`AuditReport`].
pub async fn post_audit_run_tools(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RunExternalToolsRequest>,
) -> Result<Json<RunExternalToolsResponse>, ServerError> {
    let repo_root = state.store.repo_root().to_path_buf();
    let graph_snapshot = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        guard.snapshot().clone()
    };

    let selected_ids: Vec<String> = if let Some(list) = req.tools.filter(|l| !l.is_empty()) {
        list
    } else {
        let has_url = req.url.as_deref().is_some_and(|u| !u.trim().is_empty());
        detect_external_tools()
            .into_iter()
            .filter(|t| t.installed && (!t.requires_url || has_url))
            .map(|t| t.id)
            .collect()
    };

    let loopback_url = req.url;
    let (outcomes, fresh_findings) = tokio::task::spawn_blocking(move || {
        let graph = ProductGraph::from_snapshot(graph_snapshot);
        let mut outcomes = Vec::new();
        let mut all_findings = Vec::new();
        for tool_id in selected_ids {
            match run_external_tool(&tool_id, &repo_root, loopback_url.as_deref(), &graph) {
                Ok((outcome, findings)) => {
                    outcomes.push(outcome);
                    all_findings.extend(findings);
                }
                Err(err) => outcomes.push(ExternalToolRunOutcome {
                    tool_id,
                    ran: false,
                    findings_count: 0,
                    duration_ms: 0,
                    error: Some(err.to_string()),
                }),
            }
        }
        (outcomes, all_findings)
    })
    .await
    .map_err(|err| ServerError::Conflict(format!("external tools task panicked: {err}")))?;

    let merged = if fresh_findings.is_empty() {
        state.external_audit.load_findings()
    } else {
        state.external_audit.merge_findings(fresh_findings)?
    };

    let migration_lints = routeloom_scanner_sql::lint_sql_migrations(
        state.store.repo_root(),
        &SqlScanOptions::default(),
    );
    let report = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        let correlated = correlate_external_findings(&guard, Some(state.store.repo_root()), merged);
        guard.build_audit_report_full(migration_lints, correlated)
    };
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });

    Ok(Json(RunExternalToolsResponse {
        outcomes,
        total_findings: report.external_findings.len(),
        report,
    }))
}

/// `DELETE /api/audit/external` — clears stored external findings (optionally filtered by `?tool=`).
pub async fn delete_audit_external(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ClearExternalAuditQuery>,
) -> Result<Json<ClearExternalAuditResponse>, ServerError> {
    let remaining = state.external_audit.clear(query.tool.as_deref())?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(ClearExternalAuditResponse { remaining }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_audit_store_merges_and_clears_atomically() {
        let dir = TempDir::new().expect("tmp dir");
        let store = ExternalAuditStore::new_at(dir.path());
        assert_eq!(store.load_findings(), []);

        let f1 = ExternalAuditFinding {
            id: "ef_1".to_owned(),
            tool: "semgrep".to_owned(),
            format: ExternalAuditFormat::Sarif,
            rule_id: "rule-1".to_owned(),
            axis: "security".to_owned(),
            severity: routeloom_model::DiagnosticSeverity::Error,
            message: "msg1".to_owned(),
            file_path: None,
            line: None,
            url: None,
            help_url: None,
            surface_ids: Vec::new(),
            object_ids: Vec::new(),
            zones: Vec::new(),
        };
        let f2 = ExternalAuditFinding {
            id: "ef_2".to_owned(),
            tool: "gitleaks".to_owned(),
            format: ExternalAuditFormat::Sarif,
            rule_id: "rule-2".to_owned(),
            axis: "security".to_owned(),
            severity: routeloom_model::DiagnosticSeverity::Error,
            message: "msg2".to_owned(),
            file_path: None,
            line: None,
            url: None,
            help_url: None,
            surface_ids: Vec::new(),
            object_ids: Vec::new(),
            zones: Vec::new(),
        };

        let merged = store.merge_findings(vec![f1, f2]).expect("merge");
        assert_eq!(merged.len(), 2);

        let remaining = store.clear(Some("semgrep")).expect("clear semgrep");
        assert_eq!(remaining, 1);
        assert_eq!(store.load_findings()[0].tool, "gitleaks");

        let remaining_all = store.clear(None).expect("clear all");
        assert_eq!(remaining_all, 0);
    }

    #[cfg(unix)]
    #[test]
    fn run_command_with_timeout_captures_stdout_on_nonzero_exit_and_kills_on_timeout() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().expect("tmp dir");
        let script = dir.path().join("emit_sarif.sh");
        fs::write(&script, "#!/bin/sh\necho '{\"runs\":[]}'\nexit 1\n").expect("write script");
        let mut perms = fs::metadata(&script).expect("meta").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&script, perms).expect("chmod");

        let (ok, stdout, _) =
            run_command_with_timeout(&script, &[], None, Duration::from_secs(5)).expect("run");
        assert!(!ok);
        assert!(stdout.contains("\"runs\""));

        let slow = dir.path().join("slow.sh");
        fs::write(&slow, "#!/bin/sh\nsleep 10\n").expect("write slow");
        let mut perms2 = fs::metadata(&slow).expect("meta").permissions();
        perms2.set_mode(0o755);
        fs::set_permissions(&slow, perms2).expect("chmod");

        let err = run_command_with_timeout(&slow, &[], None, Duration::from_millis(200))
            .expect_err("should time out");
        assert!(err.contains("timed out"));
    }

    #[test]
    fn converts_squawk_json_array_into_valid_sarif_findings() {
        let raw = r#"[{"file":"/repo/supabase/migrations/001_init.sql","line":13,"level":"Warning","message":"missing lock_timeout","help":"set lock_timeout","rule_name":"require-lock-timeout"}]"#;
        let sarif = squawk_json_to_sarif(raw).expect("squawk sarif");
        let parsed = parse_external_audit(ExternalAuditFormat::Sarif, &sarif, Some("squawk"), None)
            .expect("parse squawk sarif");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].tool, "squawk");
        assert_eq!(parsed[0].axis, "security");
        assert_eq!(parsed[0].rule_id, "require-lock-timeout");
        assert_eq!(parsed[0].line, Some(13));
        assert!(parsed[0].message.contains("set lock_timeout"));
        assert_eq!(
            parsed[0].severity,
            routeloom_model::DiagnosticSeverity::Warning
        );

        let multi = r#"[
            {"file":"/repo/supabase/migrations/001.sql","line":1,"level":"Warning","message":"old","rule_name":"r1"},
            {"file":"/repo/supabase/migrations/002.sql","line":1,"level":"Warning","message":"m2","rule_name":"r1"},
            {"file":"/repo/supabase/migrations/003.sql","line":1,"level":"Warning","message":"m3","rule_name":"r1"},
            {"file":"/repo/supabase/migrations/004.sql","line":1,"level":"Warning","message":"m4","rule_name":"r1"},
            {"file":"/repo/supabase/migrations/005.sql","line":1,"level":"Warning","message":"m5","rule_name":"r1"},
            {"file":"/repo/supabase/migrations/006.sql","line":1,"level":"Warning","message":"m6","rule_name":"r1"}
        ]"#;
        let sarif_multi = squawk_json_to_sarif(multi).expect("squawk multi");
        let parsed_multi = parse_external_audit(
            ExternalAuditFormat::Sarif,
            &sarif_multi,
            Some("squawk"),
            None,
        )
        .expect("parse multi");
        assert_eq!(parsed_multi.len(), 6);
        assert_eq!(
            parsed_multi[0].severity,
            routeloom_model::DiagnosticSeverity::Info
        );
        assert!(parsed_multi[0].message.starts_with("[historique] "));
        assert_eq!(
            parsed_multi[5].severity,
            routeloom_model::DiagnosticSeverity::Warning
        );
    }
}
