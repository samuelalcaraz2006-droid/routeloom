//! Hardened loopback HTTP/SSE daemon for RouteLoom (`axum 0.8`).

pub mod agent_ops;
pub mod ai_providers;
pub mod compliance_signals;
pub mod daemon_info;
pub mod design_registries;
pub mod error;
pub mod ingest;
pub mod preview_profiles;
pub mod preview_proxy;
pub mod probe_runner;
pub mod routes;
pub mod security;
pub mod server;
pub mod state;
pub mod studio_assets;
pub mod tracker_sync;
pub mod user_prefs;

pub use agent_ops::{compute_metrics, AgentOpsStore, MAX_AGENT_OPS_RUNS};
pub use ai_providers::{
    build_cli_command, ensure_ai_allowed, validate_cli_runner_config, validate_openai_base_url,
    validate_openai_config, CliRunnerConfig, CliRunnerProvider, OpenAiCompatibleConfig,
    OpenAiCompatibleProvider, ValidatedBaseUrl, DEFAULT_CLI_TIMEOUT, DEFAULT_HTTP_TIMEOUT,
};
pub use compliance_signals::{
    ingest_signals_into_store, ApplyLoomPackRequest, SignalIngestItem, SignalIngestRequest,
    SignalIngestResponse,
};
pub use daemon_info::{
    generate_session_token, read_daemon_info, write_daemon_info, DaemonInfo, DaemonInfoGuard,
};
pub use design_registries::default_registries;
pub use error::ServerError;
pub use ingest::{hydrate_objects_for_persona, run_full_ingestion, IngestionApplySummary};
pub use preview_profiles::{
    default_data_dir, validate_loopback_upstream, validate_profile_id, PreviewProfile,
    PreviewProfileStore, PreviewSimulationMode, UpsertPreviewProfileInput,
};
pub use preview_proxy::{extract_profile_host, preview_proxy_middleware};
pub use probe_runner::{
    find_chrome_binary, run_dom_probe, validate_loopback_probe_url, ProbeRunReport,
    ValidatedProbeUrl,
};
pub use security::{constant_time_eq, TOKEN_COOKIE, TOKEN_HEADER};
pub use server::{
    build_router, serve_until_ctrl_c, spawn_server, RunningServer, ServerConfig, DEFAULT_PORT,
};
pub use state::{event_name, event_seq, AppState};
pub use tracker_sync::{TrackerProviderInfo, TrackerSyncRequest, TrackerSyncResponse};
pub use user_prefs::UserPreferencesStore;
