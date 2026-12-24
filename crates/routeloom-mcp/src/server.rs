use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::Utc;
use http::Method;
use routeloom_graph::{DiagnosticScope, ProductGraph, DEFAULT_FOCUSED_PACK_BUDGET};
use routeloom_model::{DecisionId, EntityId, Proposal, ProposalId, ProposalState, SurfaceId};
use routeloom_store::RepoStore;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::bridge::LoopbackBridge;
use crate::tools::{
    tool_definitions, validate_proposal_patch, McpMode, ProposeChangeParams, ReadAuditReportParams,
    ReadComplianceReportParams, ReadContextPackParams, ReadDiagnosticsParams, ReadEntityParams,
    ReadFeatureContractParams, ReadFeatureSlicesParams, ReadIngestionPackParams,
    ReadMacroIndexParams, ReadPageContractParams, ReadPageIaPackParams, RunRatchetCheckParams,
    SimulateBlastRadiusParams, VerifyContractParams,
};

/// Hard maximum incoming JSON-RPC request size (`64 KiB`).
pub const MAX_REQUEST_BYTES: usize = 64 * 1024;

/// Default sliding-window request rate limit per minute.
pub const DEFAULT_RATE_LIMIT_PER_MIN: usize = 60;

const RATE_WINDOW: Duration = Duration::from_secs(60);

/// JSON-RPC 2.0 MCP server strictly isolated from auth storage and official entity writes.
pub struct McpServer {
    store: RepoStore,
    mode: McpMode,
    max_requests_per_min: usize,
    request_timestamps: VecDeque<Instant>,
}

impl McpServer {
    /// Creates an MCP server bound to `repo_root` with the specified [`McpMode`].
    #[must_use]
    pub fn new(repo_root: impl Into<PathBuf>, mode: McpMode) -> Self {
        Self {
            store: RepoStore::new(repo_root),
            mode,
            max_requests_per_min: DEFAULT_RATE_LIMIT_PER_MIN,
            request_timestamps: VecDeque::new(),
        }
    }

    /// Overrides the sliding-window per-minute rate limit.
    #[must_use]
    pub const fn with_rate_limit(mut self, max_requests_per_min: usize) -> Self {
        self.max_requests_per_min = max_requests_per_min;
        self
    }

    /// Serves newline-delimited JSON-RPC 2.0 messages on `stdin`/`stdout`.
    ///
    /// Diagnostics are written strictly to `stderr`; `stdout` contains only JSON-RPC frames.
    pub async fn run_stdio(&mut self) -> std::io::Result<()> {
        let stdin = tokio::io::stdin();
        let mut reader = BufReader::new(stdin);
        let mut stdout = tokio::io::stdout();
        let mut buf = Vec::with_capacity(4096);

        loop {
            buf.clear();
            let read_res = read_capped_line(&mut reader, &mut buf, MAX_REQUEST_BYTES + 16).await?;
            if !read_res {
                break;
            }
            let line = String::from_utf8_lossy(&buf);
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(response) = self.handle_line(trimmed).await {
                stdout.write_all(response.as_bytes()).await?;
                stdout.write_all(b"\n").await?;
                stdout.flush().await?;
            }
        }
        Ok(())
    }

    /// Processes a single JSON-RPC 2.0 line and returns an optional serialized response.
    pub async fn handle_line(&mut self, line: &str) -> Option<String> {
        if line.len() > MAX_REQUEST_BYTES {
            return Some(rpc_error(
                &Value::Null,
                -32600,
                "request exceeds 64 KiB maximum size",
            ));
        }

        if !self.check_rate_limit() {
            return Some(rpc_error(
                &Value::Null,
                -32029,
                "rate limit exceeded (max requests per minute)",
            ));
        }

        let parsed: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(err) => {
                return Some(rpc_error(
                    &Value::Null,
                    -32700,
                    &format!("invalid JSON: {err}"),
                ));
            }
        };

        let id = parsed.get("id").cloned().unwrap_or(Value::Null);
        let is_notification = parsed.get("id").is_none();

        if parsed.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Some(rpc_error(&id, -32600, "jsonrpc version must be \"2.0\""));
        }
        let Some(method) = parsed.get("method").and_then(Value::as_str) else {
            return Some(rpc_error(&id, -32600, "missing method"));
        };
        let params = parsed.get("params").cloned().unwrap_or_else(|| json!({}));

        match method {
            "notifications/initialized" => None,
            "ping" => (!is_notification).then(|| rpc_result(&id, &json!({}))),
            "initialize" => Some(rpc_result(
                &id,
                &json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {
                        "tools": { "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "routeloom-mcp",
                        "version": env!("CARGO_PKG_VERSION"),
                    }
                }),
            )),
            "tools/list" => Some(rpc_result(
                &id,
                &json!({ "tools": tool_definitions(self.mode) }),
            )),
            "tools/call" => {
                let res = self.handle_tool_call(&id, &params).await;
                Some(res)
            }
            _ if is_notification => None,
            _ => Some(rpc_error(
                &id,
                -32601,
                &format!("unknown method `{method}`"),
            )),
        }
    }

    async fn handle_tool_call(&self, id: &Value, params: &Value) -> String {
        let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
            return rpc_error(id, -32602, "missing tool name");
        };
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));

        let outcome = match tool_name {
            "read_macro_index" => self.call_read_macro_index(args).await,
            "read_ingestion_pack" => self.call_read_ingestion_pack(args).await,
            "read_page_ia_pack" => self.call_read_page_ia_pack(args).await,
            "read_page_contract" => self.call_read_page_contract(args).await,
            "read_feature_contract" => self.call_read_feature_contract(args).await,
            "read_feature_slices" => self.call_read_feature_slices(args),
            "verify_contract" => self.call_verify_contract(args),
            "read_audit_report" => self.call_read_audit_report(args).await,
            "list_audit_tools" => self.call_list_audit_tools().await,
            "read_compliance_report" => self.call_read_compliance_report(args).await,
            "run_ratchet_check" => self.call_run_ratchet_check(args).await,
            "read_context_pack" => self.call_read_context_pack(args).await,
            "read_entity" => self.call_read_entity(args).await,
            "read_diagnostics" => self.call_read_diagnostics(args).await,
            "simulate_blast_radius" => self.call_simulate_blast_radius(args).await,
            "propose_change" => self.call_propose_change(args).await,
            other => Err((-32602, format!("unknown tool `{other}`"))),
        };

        match outcome {
            Ok(payload) => {
                let text =
                    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_owned());
                rpc_result(
                    id,
                    &json!({
                        "content": [{ "type": "text", "text": text }],
                        "structuredContent": payload,
                        "isError": false,
                    }),
                )
            }
            Err((code, message)) => rpc_error(id, code, &message),
        }
    }

    async fn call_read_macro_index(&self, args: Value) -> Result<Value, (i64, String)> {
        let _params: ReadMacroIndexParams = parse_args(args)?;
        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            if let Ok((status, val)) = bridge.request(Method::GET, "/api/packs/macro", None).await {
                if status.is_success() {
                    return Ok(val);
                }
            }
        }
        let graph = self.load_graph()?;
        serde_json::to_value(graph.build_macro_index_pack())
            .map_err(|err| (-32603, err.to_string()))
    }

    async fn call_read_ingestion_pack(&self, args: Value) -> Result<Value, (i64, String)> {
        let _params: ReadIngestionPackParams = parse_args(args)?;
        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            if let Ok((status, val)) = bridge
                .request(Method::GET, "/api/packs/ingestion", None)
                .await
            {
                if status.is_success() {
                    return Ok(val);
                }
            }
        }
        let graph = self.load_graph()?;
        Ok(graph.build_ingestion_pack())
    }

    async fn call_read_page_ia_pack(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: ReadPageIaPackParams = parse_args(args)?;
        let surface_id: SurfaceId = params
            .surface_id
            .parse()
            .map_err(|err: routeloom_model::ModelError| (-32602, err.to_string()))?;

        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            let uri = format!("/api/packs/page-ia/{surface_id}");
            if let Ok((status, val)) = bridge.request(Method::GET, &uri, None).await {
                if status.is_success() {
                    return Ok(val);
                }
            }
        }
        let graph = self.load_graph()?;
        graph
            .build_page_ia_pack(&surface_id)
            .map_err(|err| (-32602, err.to_string()))
    }

    async fn call_read_page_contract(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: ReadPageContractParams = parse_args(args)?;
        let surface_id: SurfaceId = params
            .surface_id
            .parse()
            .map_err(|err: routeloom_model::ModelError| (-32602, err.to_string()))?;

        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            let uri = format!("/api/surfaces/{surface_id}/page-contract");
            if let Ok((status, val)) = bridge.request(Method::GET, &uri, None).await {
                if status.is_success() {
                    return Ok(val);
                }
            }
        }
        let graph = self.load_graph()?;
        let mut contract = graph
            .compile_page_contract(&surface_id)
            .map_err(|err| (-32602, err.to_string()))?;
        let project_id = graph.snapshot().manifest.project.id.as_str().to_owned();
        let stored_external = routeloom_server::PreviewProfileStore::for_project(&project_id)
            .map_or_default(|p| {
                routeloom_server::ExternalAuditStore::new_at(p.repo_dir()).load_findings()
            });
        if !stored_external.is_empty() {
            let correlated = routeloom_graph::correlate_external_findings(
                &graph,
                Some(self.store.repo_root()),
                stored_external,
            );
            contract.markdown = routeloom_graph::append_external_findings_to_markdown(
                contract.markdown,
                &surface_id,
                &correlated,
            );
        }
        serde_json::to_value(contract).map_err(|err| (-32603, err.to_string()))
    }

    async fn call_read_feature_contract(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: ReadFeatureContractParams = parse_args(args)?;
        let zone = params.zone.trim();
        if zone.is_empty() {
            return Err((-32602, "zone cannot be empty".to_owned()));
        }

        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            let encoded = encode_query_component(zone);
            let uri = format!("/api/feature-contract?zone={encoded}");
            if let Ok((status, val)) = bridge.request(Method::GET, &uri, None).await {
                if status.is_success() {
                    return Ok(val);
                }
            }
        }
        let graph = self.load_graph()?;
        let contract = graph
            .compile_feature_contract(zone)
            .map_err(|err| (-32602, err.to_string()))?;
        serde_json::to_value(contract).map_err(|err| (-32603, err.to_string()))
    }

    fn call_read_feature_slices(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: ReadFeatureSlicesParams = parse_args(args)?;
        let zone = params.zone.trim();
        if zone.is_empty() {
            return Err((-32602, "zone cannot be empty".to_owned()));
        }
        let graph = self.load_graph()?;
        let plan = graph
            .compute_feature_slices(zone)
            .map_err(|err| (-32602, err.to_string()))?;
        serde_json::to_value(plan).map_err(|err| (-32603, err.to_string()))
    }

    fn call_verify_contract(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: VerifyContractParams = parse_args(args)?;
        let target = params.target.trim();
        if target.is_empty() {
            return Err((-32602, "target cannot be empty".to_owned()));
        }
        let base_hash = params.base_hash.trim();
        if base_hash.is_empty() {
            return Err((-32602, "base_hash cannot be empty".to_owned()));
        }
        let graph = self.load_graph()?;
        let (current_hash, markdown) = if let Ok(surface_id) = target.parse::<SurfaceId>() {
            let contract = graph
                .compile_page_contract(&surface_id)
                .map_err(|err| (-32602, err.to_string()))?;
            (contract.contract_hash, contract.markdown)
        } else {
            let contract = graph
                .compile_feature_contract(target)
                .map_err(|err| (-32602, err.to_string()))?;
            (contract.contract_hash, contract.markdown)
        };
        let report =
            routeloom_graph::ratchet::verify_contract(target, base_hash, &current_hash, &markdown);
        serde_json::to_value(report).map_err(|err| (-32603, err.to_string()))
    }

    async fn call_read_audit_report(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: ReadAuditReportParams = parse_args(args)?;
        let want_json = params
            .format
            .as_deref()
            .is_some_and(|f| f.eq_ignore_ascii_case("json"));

        let report_val = if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            if let Ok((status, val)) = bridge.request(Method::GET, "/api/audit", None).await {
                if status.is_success() {
                    Some(val)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let val = if let Some(v) = report_val {
            v
        } else {
            let migration_lints = routeloom_scanner_sql::lint_sql_migrations(
                self.store.repo_root(),
                &routeloom_ports::SqlScanOptions::default(),
            );
            let graph = self.load_graph()?;
            let project_id = graph.snapshot().manifest.project.id.as_str().to_owned();
            let stored_external = routeloom_server::PreviewProfileStore::for_project(&project_id)
                .map_or_default(|p| {
                    routeloom_server::ExternalAuditStore::new_at(p.repo_dir()).load_findings()
                });
            let correlated = routeloom_graph::correlate_external_findings(
                &graph,
                Some(self.store.repo_root()),
                stored_external,
            );
            serde_json::to_value(graph.build_audit_report_full(migration_lints, correlated))
                .map_err(|err| (-32603, err.to_string()))?
        };

        if want_json {
            Ok(val)
        } else {
            let md = val
                .get("markdown_brief")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Ok(json!({
                "global_score": val.get("global_score"),
                "markdown_brief": md,
            }))
        }
    }

    async fn call_list_audit_tools(&self) -> Result<Value, (i64, String)> {
        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            if let Ok((status, val)) = bridge.request(Method::GET, "/api/tools", None).await {
                if status.is_success() {
                    return Ok(val);
                }
            }
        }
        let repo_root = self.store.repo_root().to_path_buf();
        let tools = tokio::task::spawn_blocking(routeloom_server::detect_external_tools)
            .await
            .map_err(|err| (-32603, err.to_string()))?;
        let axe_core_available = routeloom_server::find_axe_core_script(Some(&repo_root)).is_some();
        let stored = self
            .load_graph()
            .ok()
            .and_then(|g| {
                let project_id = g.snapshot().manifest.project.id.as_str().to_owned();
                routeloom_server::PreviewProfileStore::for_project(&project_id).ok()
            })
            .map_or_default(|p| {
                routeloom_server::ExternalAuditStore::new_at(p.repo_dir()).load_findings()
            });
        let stored_tools: Vec<String> = stored
            .iter()
            .map(|f| f.tool.clone())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        Ok(json!({
            "tools": tools,
            "stored_findings_count": stored.len(),
            "stored_tools": stored_tools,
            "axe_core_available": axe_core_available,
        }))
    }

    async fn call_read_compliance_report(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: ReadComplianceReportParams = parse_args(args)?;
        let want_md = params
            .format
            .as_deref()
            .is_some_and(|f| f.eq_ignore_ascii_case("md"));

        let val = if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            if let Ok((status, resp)) = bridge.request(Method::GET, "/api/compliance", None).await {
                if status.is_success() {
                    Some(resp)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let report_val = if let Some(v) = val {
            v
        } else {
            let graph = self.load_graph()?;
            serde_json::to_value(graph.build_compliance_report())
                .map_err(|err| (-32603, err.to_string()))?
        };

        if want_md {
            Ok(json!({
                "pii_without_rls_count": report_val.get("pii_without_rls_count"),
                "audit_trail_markdown": report_val
                    .get("audit_trail_markdown")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            }))
        } else {
            Ok(report_val)
        }
    }

    async fn call_run_ratchet_check(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: RunRatchetCheckParams = parse_args(args)?;
        let base_ref = params
            .base_ref
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("HEAD")
            .to_owned();
        if base_ref.len() > 128
            || base_ref.starts_with('-')
            || base_ref.contains("..")
            || base_ref
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || c == '\0')
        {
            return Err((-32602, format!("invalid base_ref `{base_ref}`")));
        }

        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            let uri = format!("/api/ratchet?base={base_ref}");
            if let Ok((status, resp)) = bridge.request(Method::GET, &uri, None).await {
                if status.is_success() {
                    return Ok(resp);
                }
            }
        }

        let head = self.load_graph()?;
        let project_id = head.snapshot().manifest.project.id.as_str().to_owned();
        let stored_external = routeloom_server::PreviewProfileStore::for_project(&project_id)
            .map_or_default(|p| {
                routeloom_server::ExternalAuditStore::new_at(p.repo_dir()).load_findings()
            });
        let correlated = routeloom_graph::correlate_external_findings(
            &head,
            Some(self.store.repo_root()),
            stored_external,
        );
        let base_graph =
            match routeloom_store::load_snapshot_from_git_ref(self.store.repo_root(), &base_ref) {
                Ok(Some(snap)) => ProductGraph::from_snapshot(snap),
                _ => ProductGraph::from_snapshot(head.snapshot().clone()),
            };
        let report = routeloom_graph::ratchet::evaluate_ratchet_with_external(
            &base_graph,
            &head,
            &base_ref,
            Some(self.store.repo_root()),
            &correlated,
        );
        serde_json::to_value(report).map_err(|err| (-32603, err.to_string()))
    }

    async fn call_read_context_pack(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: ReadContextPackParams = parse_args(args)?;
        let target_id: EntityId = params
            .target_id
            .parse()
            .map_err(|err: routeloom_model::ModelError| (-32602, err.to_string()))?;
        let budget = params.max_tokens.unwrap_or(DEFAULT_FOCUSED_PACK_BUDGET);

        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            let uri = format!("/api/packs/focused?target={target_id}&budget={budget}");
            if let Ok((status, val)) = bridge.request(Method::GET, &uri, None).await {
                if status.is_success() {
                    return Ok(val);
                }
            }
        }
        let graph = self.load_graph()?;
        let pack = graph
            .build_focused_context_pack(&target_id, budget)
            .map_err(|err| (-32602, err.to_string()))?;
        serde_json::to_value(pack).map_err(|err| (-32603, err.to_string()))
    }

    async fn call_read_entity(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: ReadEntityParams = parse_args(args)?;
        let entity_id: EntityId = params
            .id
            .parse()
            .map_err(|err: routeloom_model::ModelError| (-32602, err.to_string()))?;

        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            let uri = format!("/api/packs/entity/{entity_id}");
            if let Ok((status, val)) = bridge.request(Method::GET, &uri, None).await {
                if status.is_success() {
                    return Ok(val);
                }
            }
        }
        let graph = self.load_graph()?;
        let pack = graph
            .build_entity_pack(&entity_id)
            .map_err(|err| (-32602, err.to_string()))?;
        serde_json::to_value(pack).map_err(|err| (-32603, err.to_string()))
    }

    async fn call_read_diagnostics(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: ReadDiagnosticsParams = parse_args(args)?;
        let scope_str = params.scope.as_deref().unwrap_or("all");
        let scope = match scope_str {
            "all" => DiagnosticScope::All,
            "stale" => DiagnosticScope::Stale,
            "missing_refs" | "missing-refs" => DiagnosticScope::MissingRefs,
            "ergonomics" => DiagnosticScope::Ergonomics,
            other => return Err((-32602, format!("invalid diagnostic scope `{other}`"))),
        };

        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            let uri = format!("/api/check?scope={scope_str}");
            if let Ok((status, val)) = bridge.request(Method::GET, &uri, None).await {
                if status.is_success() {
                    return Ok(val);
                }
            }
        }
        let graph = self.load_graph()?;
        serde_json::to_value(graph.run_diagnostics(scope)).map_err(|err| (-32603, err.to_string()))
    }

    async fn call_simulate_blast_radius(&self, args: Value) -> Result<Value, (i64, String)> {
        let params: SimulateBlastRadiusParams = parse_args(args)?;
        let decision_id: DecisionId = params
            .decision_id
            .parse()
            .map_err(|err: routeloom_model::ModelError| (-32602, err.to_string()))?;

        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            let uri = format!("/api/decisions/{decision_id}/blast-radius");
            if let Ok((status, val)) = bridge.request(Method::POST, &uri, None).await {
                if status.is_success() {
                    return Ok(val);
                }
            }
        }
        let graph = self.load_graph()?;
        let report = graph
            .simulate_blast_radius(&decision_id)
            .map_err(|err| (-32602, err.to_string()))?;
        serde_json::to_value(report).map_err(|err| (-32603, err.to_string()))
    }

    async fn call_propose_change(&self, args: Value) -> Result<Value, (i64, String)> {
        if self.mode == McpMode::ReadOnly {
            return Err((
                -32602,
                "propose_change is disabled in read-only MCP mode".to_owned(),
            ));
        }

        let params: ProposeChangeParams = parse_args(args)?;
        if params.title.trim().is_empty() {
            return Err((-32602, "proposal title cannot be empty".to_owned()));
        }
        validate_proposal_patch(&params.patch).map_err(|err| (-32602, err))?;

        let author = params
            .author
            .unwrap_or_else(|| "mcp:agent-client".to_owned());

        if let Some(bridge) = LoopbackBridge::connect_if_alive(&self.store).await {
            let body = json!({
                "author": author,
                "lens": params.lens,
                "kind": params.kind,
                "target_ref": params.target_ref,
                "title": params.title,
                "rationale": params.rationale,
                "patch": params.patch,
            });
            match bridge
                .request(Method::POST, "/api/proposals", Some(&body))
                .await
            {
                Ok((status, val)) if status.is_success() => return Ok(val),
                Ok((_, val)) => {
                    let msg = val
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("daemon rejected proposal");
                    return Err((-32602, msg.to_owned()));
                }
                Err(err) => {
                    eprintln!("routeloom-mcp: daemon relay failed, using standalone store: {err}");
                }
            }
        }

        // Standalone quarantine write strictly into `.routeloom/local/proposals/`.
        let proposal = Proposal {
            id: ProposalId::generate(),
            author,
            lens: params.lens,
            kind: params.kind,
            title: params.title,
            rationale: params.rationale,
            state: ProposalState::Pending,
            rejection_reason: None,
            created_at: Utc::now(),
            target_ref: params.target_ref,
            patch: params.patch,
        };
        self.store
            .save_local_proposal(&proposal)
            .map_err(|err| (-32603, err.to_string()))?;
        serde_json::to_value(proposal).map_err(|err| (-32603, err.to_string()))
    }

    fn load_graph(&self) -> Result<ProductGraph, (i64, String)> {
        let snapshot = self
            .store
            .load_snapshot()
            .map_err(|err| (-32603, err.to_string()))?;
        Ok(ProductGraph::from_snapshot(snapshot))
    }

    fn check_rate_limit(&mut self) -> bool {
        let now = Instant::now();
        while self
            .request_timestamps
            .front()
            .is_some_and(|ts| now.duration_since(*ts) >= RATE_WINDOW)
        {
            self.request_timestamps.pop_front();
        }
        if self.request_timestamps.len() >= self.max_requests_per_min {
            return false;
        }
        self.request_timestamps.push_back(now);
        true
    }
}

fn parse_args<T: DeserializeOwned>(args: Value) -> Result<T, (i64, String)> {
    serde_json::from_value(args).map_err(|err| (-32602, format!("invalid parameters: {err}")))
}

fn encode_query_component(input: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn rpc_result(id: &Value, result: &Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
    .to_string()
}

fn rpc_error(id: &Value, code: i64, message: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
    .to_string()
}

async fn read_capped_line<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    max_bytes: usize,
) -> std::io::Result<bool> {
    let mut total = 0_usize;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(total > 0);
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = (pos + 1).min(max_bytes.saturating_sub(total));
            buf.extend_from_slice(&available[..take]);
            reader.consume(pos + 1);
            return Ok(true);
        }
        let avail_len = available.len();
        let take = avail_len.min(max_bytes.saturating_sub(total));
        buf.extend_from_slice(&available[..take]);
        total += take;
        reader.consume(avail_len);
    }
}
