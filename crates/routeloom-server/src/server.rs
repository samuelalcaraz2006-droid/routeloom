use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post, put};
use axum::Router;
use chrono::Utc;
use routeloom_model::{DaemonEvent, SCHEMA_VERSION};
use routeloom_store::{RepoStore, RepoWatcher, WatchKind, DEFAULT_DEBOUNCE_MS};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::daemon_info::{generate_session_token, write_daemon_info, DaemonInfo, DaemonInfoGuard};
use crate::error::ServerError;
use crate::preview_proxy;
use crate::routes;
use crate::security::security_middleware;
use crate::state::AppState;

/// Default loopback daemon port (`MCP_AND_DAEMON_V01.md`).
pub const DEFAULT_PORT: u16 = 4747;

/// Hard maximum JSON body size for V0.1 API routes (`1 MiB`).
pub const MAX_BODY_BYTES: usize = 1024 * 1024;

/// Configuration for launching the local loopback daemon.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub repo_root: PathBuf,
    pub port: u16,
    pub fallback_random_port: bool,
    pub offline: bool,
    pub no_ai: bool,
    pub data_dir_override: Option<PathBuf>,
}

impl ServerConfig {
    #[must_use]
    pub fn new(repo_root: impl Into<PathBuf>) -> Self {
        Self {
            repo_root: repo_root.into(),
            port: DEFAULT_PORT,
            fallback_random_port: true,
            offline: false,
            no_ai: false,
            data_dir_override: None,
        }
    }
}

/// Handle to a running background daemon started via [`spawn_server`].
pub struct RunningServer {
    pub addr: SocketAddr,
    pub token: String,
    pub state: Arc<AppState>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join_handle: JoinHandle<Result<(), ServerError>>,
}

impl RunningServer {
    /// Gracefully stops the daemon and awaits cleanup of `.routeloom/local/daemon.json`.
    pub async fn shutdown(mut self) -> Result<(), ServerError> {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        self.join_handle
            .await
            .map_err(|err| ServerError::Conflict(format!("daemon task panicked: {err}")))?
    }
}

/// Builds the hardened `/api/*` router with security middleware and a `1 MiB` body limit.
#[allow(clippy::too_many_lines)]
pub fn build_router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        .route("/health", get(routes::health))
        .route("/graph", get(routes::get_graph))
        .route("/scan", post(routes::post_scan))
        .route("/check", get(routes::get_check))
        .route(
            "/decisions",
            get(routes::list_decisions).post(routes::create_decision),
        )
        .route(
            "/decisions/{id}",
            put(routes::update_decision).delete(routes::delete_decision),
        )
        .route(
            "/decisions/{id}/blast-radius",
            post(routes::post_blast_radius),
        )
        .route(
            "/decisions/{id}/supersede",
            post(routes::post_supersede_decision),
        )
        .route(
            "/surfaces",
            get(routes::list_surfaces).post(routes::create_surface),
        )
        .route(
            "/surfaces/{id}",
            put(routes::update_surface).delete(routes::delete_surface),
        )
        .route("/surfaces/{id}/page-ia", get(routes::get_surface_page_ia))
        .route(
            "/surfaces/{id}/page-contract",
            get(routes::get_surface_page_contract),
        )
        .route(
            "/surfaces/{id}/dom-probe",
            post(routes::post_surface_dom_probe),
        )
        .route(
            "/surfaces/{id}/probe-run",
            post(routes::post_surface_probe_run),
        )
        .route("/surfaces/{id}/signals", post(routes::post_surface_signals))
        .route("/design", get(routes::get_design).put(routes::put_design))
        .route("/design/registries", get(routes::get_design_registries))
        .route(
            "/design/registries/live",
            get(crate::design_registries::get_design_registries_live),
        )
        .route(
            "/ai/config",
            get(crate::ai_routes::get_ai_config).put(crate::ai_routes::put_ai_config),
        )
        .route("/ai/test", post(crate::ai_routes::post_ai_test))
        .route("/ai/grill", post(crate::ai_routes::post_ai_grill))
        .route(
            "/ai/art-direction",
            post(crate::ai_routes::post_ai_art_direction),
        )
        .route("/hub/status", get(crate::hub_client::get_hub_status))
        .route("/hub/config", put(crate::hub_client::put_hub_config))
        .route("/hub/leases", post(crate::hub_client::post_hub_lease))
        .route(
            "/hub/leases/{lease_id}",
            axum::routing::delete(crate::hub_client::delete_hub_lease),
        )
        .route("/parity", get(routes::get_parity))
        .route("/audit", get(routes::get_audit))
        .route("/tools", get(crate::external_tools::get_tools))
        .route(
            "/audit/import",
            post(crate::external_tools::post_audit_import),
        )
        .route(
            "/audit/run-tools",
            post(crate::external_tools::post_audit_run_tools),
        )
        .route(
            "/audit/external",
            axum::routing::delete(crate::external_tools::delete_audit_external),
        )
        .route(
            "/compliance",
            get(crate::compliance_signals::get_compliance),
        )
        .route(
            "/signals/ingest",
            post(crate::compliance_signals::post_signals_ingest),
        )
        .route(
            "/signals/playwright",
            post(crate::ci_connectors::post_signals_playwright),
        )
        .route(
            "/signals/sentry-pull",
            post(crate::ci_connectors::post_signals_sentry_pull),
        )
        .route("/ci/preview", get(crate::ci_connectors::get_ci_preview))
        .route("/ci/apply", post(crate::ci_connectors::post_ci_apply))
        .route(
            "/integrations/overview",
            get(crate::ci_connectors::get_integrations_overview),
        )
        .route(
            "/loom-packs",
            get(crate::compliance_signals::get_loom_packs),
        )
        .route(
            "/loom-packs/apply",
            post(crate::compliance_signals::post_apply_loom_pack),
        )
        .route("/diff", get(routes::get_diff))
        .route("/ratchet", get(routes::get_ratchet))
        .route("/slice", get(routes::get_slice))
        .route("/contracts/verify", get(routes::get_verify_contract))
        .route("/agent-ops", get(routes::get_agent_ops))
        .route("/agent-ops/runs", post(routes::post_agent_ops_run))
        .route("/readiness", get(routes::get_readiness))
        .route("/wave-digests", get(routes::get_wave_digests))
        .route("/zones/promote", post(routes::post_promote_zone))
        .route(
            "/preferences",
            get(routes::get_preferences).put(routes::put_preferences),
        )
        .route("/feature-contract", get(routes::get_feature_contract))
        .route("/layout/flow", post(routes::post_flow_layout))
        .route(
            "/surfaces/{id}/reconcile",
            post(routes::post_reconcile_surface),
        )
        .route(
            "/personas",
            get(routes::list_personas).post(routes::create_persona),
        )
        .route(
            "/personas/{id}",
            put(routes::update_persona).delete(routes::delete_persona),
        )
        .route(
            "/scenarios",
            get(routes::list_scenarios).post(routes::create_scenario),
        )
        .route(
            "/scenarios/{id}",
            put(routes::update_scenario).delete(routes::delete_scenario),
        )
        .merge(domain_api_routes())
        .route("/layout", put(routes::put_layout))
        .route(
            "/proposals",
            get(routes::list_proposals).post(routes::create_proposal),
        )
        .route("/proposals/duel", post(routes::post_proposal_duel))
        .route("/proposals/{id}/accept", post(routes::post_accept_proposal))
        .route("/proposals/{id}/reject", post(routes::post_reject_proposal))
        .route("/proposals/{id}/stage", post(routes::post_stage_proposal))
        .route("/packs/macro", get(routes::get_macro_pack))
        .route("/packs/focused", get(routes::get_focused_pack))
        .route("/packs/entity/{id}", get(routes::get_entity_pack))
        .route("/packs/ingestion", get(routes::get_ingestion_pack))
        .route("/packs/page-ia/{id}", get(routes::get_page_ia_pack))
        .route(
            "/preview-profiles",
            get(preview_proxy::list_preview_profiles).post(preview_proxy::create_preview_profile),
        )
        .route(
            "/preview-profiles/{id}",
            put(preview_proxy::update_preview_profile)
                .delete(preview_proxy::delete_preview_profile),
        )
        .route(
            "/preview-profiles/{id}/simulate",
            post(preview_proxy::simulate_preview_profile),
        )
        .route(
            "/preview-profiles/{id}/clear-cookies",
            post(preview_proxy::clear_preview_profile_cookies),
        )
        .route("/events", get(routes::get_events))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            security_middleware,
        ));

    Router::new()
        .nest("/api", api)
        .fallback(crate::studio_assets::serve_studio_asset)
        .layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            preview_proxy::preview_proxy_middleware,
        ))
        .with_state(state)
}

fn domain_api_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/rules", get(routes::list_rules).post(routes::create_rule))
        .route(
            "/rules/{id}",
            put(routes::update_rule).delete(routes::delete_rule),
        )
        .route(
            "/objects",
            get(routes::list_objects).post(routes::create_object),
        )
        .route(
            "/objects/{id}",
            put(routes::update_object).delete(routes::delete_object),
        )
        .route(
            "/tracker-links",
            get(routes::list_tracker_links).post(routes::create_tracker_link),
        )
        .route(
            "/tracker-links/{id}",
            put(routes::update_tracker_link).delete(routes::delete_tracker_link),
        )
        .route("/compile", get(routes::get_compile))
        .route("/export/linear", post(routes::post_export_linear))
        .route(
            "/tracker/providers",
            get(crate::tracker_sync::list_tracker_providers),
        )
        .route(
            "/tracker/sync",
            post(crate::tracker_sync::post_tracker_sync),
        )
        .route(
            "/tracker/pull",
            post(crate::tracker_sync::post_tracker_pull),
        )
}

/// Binds strictly on `127.0.0.1`, writes `daemon.json` (`0600`), starts the debounced watcher,
/// and spawns the `axum` server in the background.
pub async fn spawn_server(config: ServerConfig) -> Result<RunningServer, ServerError> {
    let store = RepoStore::new(&config.repo_root);
    let listener = bind_loopback(config.port, config.fallback_random_port).await?;
    let addr = listener.local_addr()?;
    let token = generate_session_token();

    let state = Arc::new(AppState::new_with_data_dir(
        store.clone(),
        addr.port(),
        token.clone(),
        config.offline,
        config.no_ai,
        config.data_dir_override,
    )?);

    let daemon_info = DaemonInfo {
        pid: std::process::id(),
        port: addr.port(),
        token: token.clone(),
        started_at: Utc::now(),
        schema_version: SCHEMA_VERSION,
    };
    let daemon_info_path = write_daemon_info(&store, &daemon_info)?;
    let info_guard = DaemonInfoGuard::new(daemon_info_path, token.clone());

    let watcher = RepoWatcher::start(&config.repo_root, DEFAULT_DEBOUNCE_MS).ok();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let router = build_router(Arc::clone(&state));
    let watch_state = Arc::clone(&state);

    let join_handle = tokio::spawn(async move {
        let _guard = info_guard;
        let _watcher_keepalive = watcher.map(|(w, rx)| {
            std::thread::spawn(move || {
                while let Ok(kind) = rx.recv() {
                    if watch_state.reload_graph().is_ok() {
                        match kind {
                            WatchKind::GraphChanged => {
                                watch_state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
                            }
                            WatchKind::LayoutChanged => {
                                watch_state.emit_event(|seq| DaemonEvent::LayoutUpdated { seq });
                            }
                            WatchKind::ProposalChanged => {}
                        }
                    }
                }
            });
            w
        });

        axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await?;
        Ok(())
    });

    Ok(RunningServer {
        addr,
        token,
        state,
        shutdown_tx: Some(shutdown_tx),
        join_handle,
    })
}

/// Runs the local loopback daemon until `Ctrl-C` is received.
pub async fn serve_until_ctrl_c(config: ServerConfig) -> Result<(), ServerError> {
    let running = spawn_server(config).await?;
    eprintln!("RouteLoom daemon listening on http://{}", running.addr);
    let _ = tokio::signal::ctrl_c().await;
    running.shutdown().await
}

async fn bind_loopback(port: u16, fallback_random_port: bool) -> Result<TcpListener, ServerError> {
    let primary = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    match TcpListener::bind(primary).await {
        Ok(listener) => Ok(listener),
        Err(_) if fallback_random_port && port != 0 => {
            let fallback = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
            Ok(TcpListener::bind(fallback).await?)
        }
        Err(err) => Err(ServerError::Io(err)),
    }
}
