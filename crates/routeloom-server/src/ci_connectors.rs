//! Deep CI/Prod connectors & unified integrations control tower:
//! - Native Playwright JSON & `JUnit` XML report ingestion (`POST /api/signals/playwright`)
//! - Read-only Sentry API issue pull (`POST /api/signals/sentry-pull`, dry-run by default)
//! - 1-command GitHub Actions & `CODEOWNERS` generator (`GET /api/ci/preview`, `POST /api/ci/apply`)
//! - Unified Control Tower overview (`GET /api/integrations/overview`)

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::Json;
use reqwest::header::{AUTHORIZATION, USER_AGENT};
use routeloom_graph::{
    parse_junit_xml, parse_playwright_json, test_report_to_external_findings, ParsedTestSuiteReport,
};
use routeloom_model::{DaemonEvent, SurfaceId};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai_providers::{build_http_client, read_bounded_body, validate_openai_base_url};
use crate::ai_routes::{get_ai_config, AiConfigResponse};
use crate::compliance_signals::{ingest_signals_into_store, SignalIngestItem, SignalIngestRequest};
use crate::error::ServerError;
use crate::external_tools::{detect_external_tools, ToolsResponse};
use crate::hub_client::{probe_hub_status, HubStatusResponse};
use crate::probe_runner::find_axe_core_script;
use crate::state::AppState;
use crate::tracker_sync::{list_tracker_providers, TrackerProviderInfo};

const SENTRY_HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const WORKFLOW_REL_PATH: &str = ".github/workflows/routeloom-audit.yml";
const CODEOWNERS_REL_PATH: &str = ".github/CODEOWNERS";

// ---------------------------------------------------------------------------
// Playwright JSON / JUnit XML ingestion
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct PlaywrightImportRequest {
    #[serde(default = "default_playwright_format")]
    pub format: String,
    pub payload: String,
}

fn default_playwright_format() -> String {
    "json".to_owned()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaywrightImportResponse {
    pub runner: String,
    pub total_tests: usize,
    pub passed: usize,
    pub failed: usize,
    pub flaky: usize,
    pub skipped: usize,
    pub signals_ingested: usize,
    pub updated_surfaces: usize,
    pub unmatched_count: usize,
    pub external_findings_added: usize,
    pub surface_ids: Vec<SurfaceId>,
}

/// Parses a Playwright JSON or `JUnit` XML payload and converts non-passing tests into
/// correlated CI signals on matching surfaces plus `e2e` external audit findings.
pub fn parse_ci_test_report(format: &str, payload: &str) -> Result<ParsedTestSuiteReport, String> {
    match format.trim().to_ascii_lowercase().as_str() {
        "json" | "playwright" | "playwright-json" => parse_playwright_json(payload),
        "junit" | "xml" | "junit-xml" => parse_junit_xml(payload),
        other => Err(format!(
            "unsupported test report format `{other}` (expected `json` or `junit`)"
        )),
    }
}

/// `POST /api/signals/playwright` — ingests Playwright JSON or `JUnit` XML reports directly.
pub async fn post_signals_playwright(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PlaywrightImportRequest>,
) -> Result<Json<PlaywrightImportResponse>, ServerError> {
    if req.payload.trim().is_empty() {
        return Err(ServerError::BadRequest(
            "test report payload cannot be empty".to_owned(),
        ));
    }
    let parsed =
        parse_ci_test_report(&req.format, &req.payload).map_err(ServerError::BadRequest)?;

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
        items.push(SignalIngestItem {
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

    let (signal_res, ext_findings) = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        let snapshot = guard.snapshot().clone();
        let sig_res = ingest_signals_into_store(
            &state.store,
            &snapshot,
            &SignalIngestRequest {
                source: "ci".to_owned(),
                items,
            },
        )?;
        let ext = test_report_to_external_findings(&guard, Some(state.store.repo_root()), &parsed);
        (sig_res, ext)
    };

    let external_findings_added = ext_findings.len();
    if !ext_findings.is_empty() {
        let _ = state.external_audit.merge_findings(ext_findings)?;
    }

    if signal_res.updated_surfaces > 0 || external_findings_added > 0 {
        state.reload_graph()?;
        state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    }

    Ok(Json(PlaywrightImportResponse {
        runner: parsed.runner,
        total_tests: parsed.total_tests,
        passed: parsed.passed,
        failed: parsed.failed,
        flaky: parsed.flaky,
        skipped: parsed.skipped,
        signals_ingested: signal_res.signals_ingested,
        updated_surfaces: signal_res.updated_surfaces,
        unmatched_count: signal_res.unmatched_count,
        external_findings_added,
        surface_ids: signal_res.surface_ids,
    }))
}

// ---------------------------------------------------------------------------
// Sentry read-only issue pull
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct SentryPullRequest {
    pub org: String,
    pub project: String,
    #[serde(default = "default_sentry_base_url")]
    pub base_url: String,
    #[serde(default = "default_sentry_token_env")]
    pub token_env: String,
    #[serde(default = "default_true")]
    pub dry_run: bool,
}

fn default_sentry_base_url() -> String {
    "https://sentry.io".to_owned()
}

fn default_sentry_token_env() -> String {
    "SENTRY_AUTH_TOKEN".to_owned()
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentryPullResponse {
    pub dry_run: bool,
    pub issues_fetched: usize,
    pub signals_ingested: usize,
    pub updated_surfaces: usize,
    pub unmatched_count: usize,
    pub preview_items: Vec<SignalIngestItem>,
}

/// Validates a Sentry API base URL using strict SSRF rules (HTTPS or loopback HTTP only).
pub fn validate_sentry_base_url(raw: &str) -> Result<String, ServerError> {
    validate_openai_base_url(raw)
        .map(|u| format!("{}{}", u.origin_url(), u.path_prefix.trim_end_matches('/')))
        .map_err(|err| ServerError::BadRequest(format!("invalid Sentry base URL: {err}")))
}

fn validate_slug(value: &str, label: &str) -> Result<String, ServerError> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(ServerError::BadRequest(format!(
            "invalid Sentry {label} `{value}`"
        )));
    }
    Ok(trimmed.to_owned())
}

fn validate_env_name(name: &str) -> Result<String, ServerError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(ServerError::BadRequest(format!(
            "invalid token env variable name `{name}`"
        )));
    }
    Ok(trimmed.to_owned())
}

/// Fetches unresolved issues from Sentry REST API in read-only mode (never stores the token).
pub async fn pull_sentry_issues(
    base_url: &str,
    org: &str,
    project: &str,
    token_env: &str,
    offline: bool,
) -> Result<Vec<SignalIngestItem>, ServerError> {
    if offline {
        return Err(ServerError::BadRequest(
            "Sentry live pull is disabled while daemon is running with --offline".to_owned(),
        ));
    }
    let clean_base = validate_sentry_base_url(base_url)?;
    let clean_org = validate_slug(org, "org")?;
    let clean_project = validate_slug(project, "project")?;
    let clean_env = validate_env_name(token_env)?;

    let token = env::var(&clean_env).map_err(|_| {
        ServerError::BadRequest(format!(
            "environment variable `{clean_env}` is not set (token is never stored on disk)"
        ))
    })?;
    if token.trim().is_empty() {
        return Err(ServerError::BadRequest(format!(
            "environment variable `{clean_env}` is empty"
        )));
    }

    let url = format!(
        "{clean_base}/api/0/projects/{clean_org}/{clean_project}/issues/?query=is:unresolved&limit=25"
    );
    let client = build_http_client(SENTRY_HTTP_TIMEOUT)
        .map_err(|err| ServerError::Conflict(format!("failed to build HTTP client: {err}")))?;
    let resp = client
        .get(&url)
        .header(AUTHORIZATION, format!("Bearer {}", token.trim()))
        .header(USER_AGENT, "routeloom/0.2.0")
        .send()
        .await
        .map_err(|err| ServerError::Conflict(format!("Sentry request failed: {err}")))?;

    let status = resp.status();
    let body_text = read_bounded_body(resp)
        .await
        .map_err(|err| ServerError::Conflict(format!("failed to read Sentry response: {err}")))?;
    if !status.is_success() {
        return Err(ServerError::Conflict(format!(
            "Sentry API returned HTTP {status}"
        )));
    }

    let issues: Vec<Value> = serde_json::from_str(&body_text)
        .map_err(|err| ServerError::Conflict(format!("invalid Sentry JSON response: {err}")))?;

    let mut items = Vec::with_capacity(issues.len());
    for issue in issues {
        let title = issue
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Sentry issue")
            .trim();
        let culprit = issue
            .get("culprit")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let level = issue
            .get("level")
            .and_then(Value::as_str)
            .unwrap_or("error")
            .to_ascii_lowercase();
        let severity = match level.as_str() {
            "fatal" | "error" => "error",
            "info" | "debug" => "info",
            _ => "warning",
        };
        let count = issue
            .get("count")
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
            })
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(1)
            .max(1);
        let route_pattern = extract_route_from_sentry(culprit, title);
        let summary = if culprit.is_empty() {
            title.to_owned()
        } else {
            format!("{title} ({culprit})")
        };

        items.push(SignalIngestItem {
            route_pattern,
            surface_id: None,
            rule_code: None,
            scenario_code: None,
            severity: severity.to_owned(),
            summary,
            count,
            cost_cents: None,
        });
    }

    Ok(items)
}

fn extract_route_from_sentry(culprit: &str, title: &str) -> Option<String> {
    for source in [culprit, title] {
        for raw in source.split_whitespace() {
            let tok = raw.trim_matches(|c: char| matches!(c, '(' | ')' | ',' | ';' | '"' | '\''));
            if tok.starts_with('/') && tok.len() >= 2 && !tok.starts_with("//") {
                return Some(
                    tok.split(['?', '#'])
                        .next()
                        .unwrap_or(tok)
                        .trim_end_matches('/')
                        .to_owned(),
                );
            }
        }
    }
    None
}

/// `POST /api/signals/sentry-pull` — read-only pull from Sentry API (`dry_run: true` default).
pub async fn post_signals_sentry_pull(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SentryPullRequest>,
) -> Result<Json<SentryPullResponse>, ServerError> {
    let preview_items = pull_sentry_issues(
        &req.base_url,
        &req.org,
        &req.project,
        &req.token_env,
        state.offline,
    )
    .await?;
    let issues_fetched = preview_items.len();

    if req.dry_run {
        return Ok(Json(SentryPullResponse {
            dry_run: true,
            issues_fetched,
            signals_ingested: 0,
            updated_surfaces: 0,
            unmatched_count: 0,
            preview_items,
        }));
    }

    let snapshot = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        guard.snapshot().clone()
    };
    let ingest_res = ingest_signals_into_store(
        &state.store,
        &snapshot,
        &SignalIngestRequest {
            source: "sentry".to_owned(),
            items: preview_items.clone(),
        },
    )?;
    if ingest_res.updated_surfaces > 0 {
        state.reload_graph()?;
        state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    }

    Ok(Json(SentryPullResponse {
        dry_run: false,
        issues_fetched,
        signals_ingested: ingest_res.signals_ingested,
        updated_surfaces: ingest_res.updated_surfaces,
        unmatched_count: ingest_res.unmatched_count,
        preview_items,
    }))
}

// ---------------------------------------------------------------------------
// 1-command GitHub Actions + CODEOWNERS generator (`routeloom ci init`)
// ---------------------------------------------------------------------------

#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedStack {
    pub has_js_ts: bool,
    pub has_pnpm: bool,
    pub has_rust: bool,
    pub has_supabase_migrations: bool,
    pub has_playwright: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiTemplatesPreview {
    pub detected_stack: DetectedStack,
    pub workflow_path: String,
    pub workflow_content: String,
    pub workflow_exists: bool,
    pub codeowners_path: String,
    pub codeowners_content: String,
    pub codeowners_exists: bool,
    pub codeowners_protects_routeloom: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CiApplyRequest {
    #[serde(default)]
    pub owners: Option<String>,
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiApplyResult {
    pub workflow_written: bool,
    pub codeowners_written: bool,
    pub workflow_path: String,
    pub codeowners_path: String,
    pub skipped: Vec<String>,
}

/// Detects the repository stack in read-only mode to tailor the generated CI workflow.
#[must_use]
pub fn detect_repo_stack(repo_root: &Path) -> DetectedStack {
    DetectedStack {
        has_js_ts: repo_root.join("package.json").is_file(),
        has_pnpm: repo_root.join("pnpm-lock.yaml").is_file(),
        has_rust: repo_root.join("Cargo.toml").is_file(),
        has_supabase_migrations: repo_root.join("supabase/migrations").is_dir(),
        has_playwright: repo_root.join("playwright.config.ts").is_file()
            || repo_root.join("playwright.config.js").is_file()
            || repo_root.join("apps/web/playwright.config.ts").is_file(),
    }
}

/// Generates ready-to-use GitHub Actions workflow and `CODEOWNERS` content for `repo_root`.
#[must_use]
pub fn generate_ci_templates(repo_root: &Path, owners: &str) -> CiTemplatesPreview {
    let clean_owners = owners.trim();
    let owner_handle = if clean_owners.is_empty() {
        "@team/product"
    } else {
        clean_owners
    };
    let stack = detect_repo_stack(repo_root);
    let workflow_exists = repo_root.join(WORKFLOW_REL_PATH).is_file();
    let codeowners_file = repo_root.join(CODEOWNERS_REL_PATH);
    let codeowners_exists = codeowners_file.is_file();
    let codeowners_protects_routeloom = fs::read_to_string(&codeowners_file).is_ok_and(|raw| {
        raw.lines().any(|line| {
            let t = line.trim();
            !t.starts_with('#') && t.contains(".routeloom")
        })
    });

    let oxlint_step = if stack.has_js_ts {
        "      - name: Run oxlint (SARIF)\n        run: npx --yes oxlint --format sarif . > oxlint.sarif || true\n\n"
    } else {
        ""
    };
    let import_oxlint_flag = if stack.has_js_ts {
        " \\\n            --import-sarif oxlint.sarif"
    } else {
        ""
    };

    let workflow_content = format!(
        r#"name: RouteLoom Product Truth Audit

on:
  pull_request:
    branches: [main, staging]
  workflow_dispatch:

permissions:
  contents: read
  security-events: write

jobs:
  audit:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0

      - name: Run gitleaks (redacted SARIF)
        run: |
          curl -fsSL https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_linux_x64.tar.gz | tar -xz gitleaks
          ./gitleaks detect --no-banner --redact --source . --report-format sarif --report-path gitleaks.sarif || true

      - name: Run osv-scanner (SARIF)
        run: |
          curl -fsSL -o osv-scanner https://github.com/google/osv-scanner/releases/latest/download/osv-scanner_linux_amd64
          chmod +x osv-scanner
          ./osv-scanner scan --recursive --format sarif . > osv.sarif || true

{oxlint_step}      - name: Run RouteLoom audit & anti-cheat ratchet
        run: |
          routeloom audit \
            --import-sarif gitleaks.sarif \
            --import-sarif osv.sarif{import_oxlint_flag} \
            --format md >> "$GITHUB_STEP_SUMMARY"
          if [ -n "${{{{ github.base_ref }}}}" ]; then
            routeloom diff "origin/${{{{ github.base_ref }}}}" --ci --ratchet
          fi
"#
    );

    let codeowners_content = format!(
        "# Protect canonical RouteLoom product truth from unreviewed edits.\n\
.routeloom/ {owner_handle}\n\
# Allow agent-staged proposals to be opened without blocking PR creation.\n\
.routeloom/staged-proposals/\n"
    );

    CiTemplatesPreview {
        detected_stack: stack,
        workflow_path: WORKFLOW_REL_PATH.to_owned(),
        workflow_content,
        workflow_exists,
        codeowners_path: CODEOWNERS_REL_PATH.to_owned(),
        codeowners_content,
        codeowners_exists,
        codeowners_protects_routeloom,
    }
}

/// Writes `.github/workflows/routeloom-audit.yml` and `.github/CODEOWNERS` idempotently.
pub fn apply_ci_templates(
    repo_root: &Path,
    owners: &str,
    force: bool,
) -> Result<CiApplyResult, ServerError> {
    let preview = generate_ci_templates(repo_root, owners);
    let wf_path = repo_root.join(&preview.workflow_path);
    let co_path = repo_root.join(&preview.codeowners_path);

    let mut workflow_written = false;
    let mut codeowners_written = false;
    let mut skipped = Vec::new();

    if !wf_path.exists() || force {
        if let Some(parent) = wf_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&wf_path, &preview.workflow_content)?;
        workflow_written = true;
    } else {
        skipped.push(preview.workflow_path.clone());
    }

    if !co_path.exists() {
        if let Some(parent) = co_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&co_path, &preview.codeowners_content)?;
        codeowners_written = true;
    } else if !preview.codeowners_protects_routeloom {
        let mut existing = fs::read_to_string(&co_path)?;
        if !existing.ends_with('\n') {
            existing.push('\n');
        }
        existing.push('\n');
        existing.push_str(&preview.codeowners_content);
        fs::write(&co_path, existing)?;
        codeowners_written = true;
    } else if force {
        fs::write(&co_path, &preview.codeowners_content)?;
        codeowners_written = true;
    } else {
        skipped.push(preview.codeowners_path.clone());
    }

    Ok(CiApplyResult {
        workflow_written,
        codeowners_written,
        workflow_path: preview.workflow_path,
        codeowners_path: preview.codeowners_path,
        skipped,
    })
}

/// `GET /api/ci/preview` — previews generated GitHub Actions workflow and `CODEOWNERS`.
pub async fn get_ci_preview(State(state): State<Arc<AppState>>) -> Json<CiTemplatesPreview> {
    Json(generate_ci_templates(
        state.store.repo_root(),
        "@team/product",
    ))
}

/// `POST /api/ci/apply` — writes `.github/workflows/routeloom-audit.yml` and `.github/CODEOWNERS`.
pub async fn post_ci_apply(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CiApplyRequest>,
) -> Result<Json<CiApplyResult>, ServerError> {
    let owners = req.owners.as_deref().unwrap_or("@team/product");
    Ok(Json(apply_ci_templates(
        state.store.repo_root(),
        owners,
        req.force,
    )?))
}

// ---------------------------------------------------------------------------
// Unified Integrations Control Tower (`GET /api/integrations/overview`)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct CiAndProdOverview {
    pub has_workflow: bool,
    pub has_codeowners: bool,
    pub codeowners_protects_routeloom: bool,
    pub ci_signals_count: usize,
    pub sentry_signals_count: usize,
    pub detected_stack: DetectedStack,
}

#[derive(Debug, Serialize)]
pub struct McpOverview {
    pub readonly_tools_count: usize,
    pub propose_tools_count: usize,
    pub repo_root: String,
    pub claude_code_json: String,
    pub antigravity_json: String,
}

#[derive(Debug, Serialize)]
pub struct IntegrationsOverviewResponse {
    pub audit_tools: ToolsResponse,
    pub ai: AiConfigResponse,
    pub trackers: Vec<TrackerProviderInfo>,
    pub tracker_links_count: usize,
    pub hub: HubStatusResponse,
    pub ci_and_prod: CiAndProdOverview,
    pub mcp: McpOverview,
}

/// `GET /api/integrations/overview` — aggregates live status across all 6 integration pillars.
pub async fn get_integrations_overview(
    State(state): State<Arc<AppState>>,
) -> Result<Json<IntegrationsOverviewResponse>, ServerError> {
    let repo_root = state.store.repo_root().to_path_buf();
    let repo_root_str = repo_root.to_string_lossy().into_owned();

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
    let audit_tools = ToolsResponse {
        tools,
        stored_findings_count: stored.len(),
        stored_tools,
        axe_core_available,
    };

    let Json(ai) = get_ai_config(State(Arc::clone(&state))).await;
    let Json(trackers) = list_tracker_providers(State(Arc::clone(&state))).await;
    let hub = probe_hub_status(&state.hub_client, Some(state.project_id.clone())).await;

    let (tracker_links_count, ci_signals_count, sentry_signals_count) = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        let mut by_source: BTreeMap<String, usize> = BTreeMap::new();
        for s in guard.surfaces().values() {
            for sig in &s.signals {
                *by_source.entry(sig.source.clone()).or_insert(0) += 1;
            }
        }
        (
            guard.snapshot().tracker_links.links.len(),
            *by_source.get("ci").unwrap_or(&0),
            *by_source.get("sentry").unwrap_or(&0),
        )
    };

    let ci_preview = generate_ci_templates(&repo_root, "@team/product");
    let ci_and_prod = CiAndProdOverview {
        has_workflow: ci_preview.workflow_exists,
        has_codeowners: ci_preview.codeowners_exists,
        codeowners_protects_routeloom: ci_preview.codeowners_protects_routeloom,
        ci_signals_count,
        sentry_signals_count,
        detected_stack: ci_preview.detected_stack,
    };

    let mcp_cfg = json!({
        "mcpServers": {
            "routeloom": {
                "command": "routeloom",
                "args": ["--root", repo_root_str, "mcp", "--mcp-mode", "propose"]
            }
        }
    });
    let mcp_ro_cfg = json!({
        "mcpServers": {
            "routeloom": {
                "command": "routeloom",
                "args": ["--root", repo_root_str, "mcp", "--mcp-mode", "read-only"]
            }
        }
    });
    let mcp = McpOverview {
        readonly_tools_count: 15,
        propose_tools_count: 16,
        repo_root: repo_root_str,
        claude_code_json: serde_json::to_string_pretty(&mcp_cfg).unwrap_or_default(),
        antigravity_json: serde_json::to_string_pretty(&mcp_ro_cfg).unwrap_or_default(),
    };

    Ok(Json(IntegrationsOverviewResponse {
        audit_tools,
        ai,
        trackers,
        tracker_links_count,
        hub,
        ci_and_prod,
        mcp,
    }))
}
