//! Hardened loopback HTTP/SSE daemon for RouteLoom (`axum 0.8`).

pub mod agent_ops;
pub mod ai_providers;
pub mod ai_routes;
pub mod ci_connectors;
pub mod compliance_signals;
pub mod daemon_info;
pub mod design_registries;
pub mod error;
pub mod external_tools;
pub mod hub_client;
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
    build_cli_command, build_http_client, ensure_ai_allowed, read_bounded_body,
    validate_anthropic_config, validate_cli_runner_config, validate_openai_base_url,
    validate_openai_config, AiConfigStore, AiProviderKind, AnthropicConfig, AnthropicProvider,
    CliRunnerConfig, CliRunnerProvider, ConfiguredAiProvider, OpenAiCompatibleConfig,
    OpenAiCompatibleProvider, StoredAiConfig, ValidatedBaseUrl, ANTHROPIC_VERSION,
    DEFAULT_ANTHROPIC_API_KEY_ENV, DEFAULT_ANTHROPIC_BASE_URL, DEFAULT_CLI_TIMEOUT,
    DEFAULT_HTTP_TIMEOUT, MAX_HTTP_RESPONSE_BYTES,
};
pub use ai_routes::{
    AiArtDirectionRequest, AiArtDirectionResponse, AiConfigResponse, AiGrillRequest,
    AiGrillResponse, AiTestResponse, ArtDirectionMotion, ArtDirectionPalette, ArtDirectionProposal,
    ArtDirectionSliders, ArtDirectionTypography,
};
pub use ci_connectors::{
    apply_ci_templates, detect_repo_stack, generate_ci_templates, parse_ci_test_report,
    pull_sentry_issues, validate_sentry_base_url, CiAndProdOverview, CiApplyRequest, CiApplyResult,
    CiTemplatesPreview, DetectedStack, IntegrationsOverviewResponse, McpOverview,
    PlaywrightImportRequest, PlaywrightImportResponse, SentryPullRequest, SentryPullResponse,
};
pub use compliance_signals::{
    ingest_signals_into_store, ApplyLoomPackRequest, SignalIngestItem, SignalIngestRequest,
    SignalIngestResponse,
};
pub use daemon_info::{
    generate_session_token, read_daemon_info, write_daemon_info, DaemonInfo, DaemonInfoGuard,
};
pub use design_registries::{
    default_registries, fetch_live_registries_from_url, scan_installed_packages,
    EnrichedRegistryEntry, LiveRegistryItem, LiveRegistrySearchResponse,
    DEFAULT_SHADCN_REGISTRY_INDEX_URL, REGISTRY_CACHE_FILENAME, REGISTRY_CACHE_TTL_SECS,
};
pub use error::ServerError;
pub use external_tools::{
    detect_external_tools, run_external_tool, ClearExternalAuditQuery, ClearExternalAuditResponse,
    ExternalAuditStore, ImportExternalAuditRequest, ImportExternalAuditResponse,
    RunExternalToolsRequest, RunExternalToolsResponse, ToolsResponse,
};
pub use hub_client::{
    probe_hub_status, validate_hub_url, HubClientStore, HubConfigRequest, HubStatusQuery,
    HubStatusResponse, StoredHubConfig, HUB_CONFIG_FILENAME, HUB_HTTP_TIMEOUT, HUB_URL_ENV,
};
pub use ingest::{hydrate_objects_for_persona, run_full_ingestion, IngestionApplySummary};
pub use preview_profiles::{
    default_data_dir, validate_loopback_upstream, validate_profile_id, PreviewProfile,
    PreviewProfileStore, PreviewSimulationMode, UpsertPreviewProfileInput,
};
pub use preview_proxy::{extract_profile_host, preview_proxy_middleware};
pub use probe_runner::{
    find_axe_core_script, find_chrome_binary, run_dom_probe, run_dom_probe_with_root,
    validate_loopback_probe_url, ProbeRunReport, ValidatedProbeUrl,
};
pub use security::{constant_time_eq, TOKEN_COOKIE, TOKEN_HEADER};
pub use server::{
    build_router, serve_until_ctrl_c, spawn_server, RunningServer, ServerConfig, DEFAULT_PORT,
};
pub use state::{event_name, event_seq, AppState};
pub use tracker_sync::{TrackerProviderInfo, TrackerSyncRequest, TrackerSyncResponse};
pub use user_prefs::UserPreferencesStore;
