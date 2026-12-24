//! Multi-tracker offline-first synchronization HTTP handlers (`Linear`, `GitHub Issues`, `Jira`).
//!
//! All built-in adapters default strictly to `dry_run: true` and perform zero network calls.
//! When `dry_run: false` is requested while `--offline`, `--no-ai`, or without the required
//! provider token environment variable (or in local-first builds without live HTTP writes),
//! the server refuses live writes safely and returns the complete dry-run plan plus a clear notice.

use std::str::FromStr;
use std::sync::Arc;

use axum::extract::State;
use axum::Json;
use routeloom_ports::{tracker_adapter, TrackerSyncPlan, TrackerSyncProvider};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::ServerError;
use crate::state::AppState;

const fn default_true() -> bool {
    true
}

/// Request payload for `POST /api/tracker/sync`.
#[derive(Debug, Deserialize)]
pub struct TrackerSyncRequest {
    pub provider: String,
    #[serde(default = "default_true")]
    pub dry_run: bool,
}

/// Provider availability descriptor returned by `GET /api/tracker/providers`.
#[derive(Debug, Clone, Serialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct TrackerProviderInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub token_env_var: &'static str,
    pub token_configured: bool,
    pub offline: bool,
    pub no_ai: bool,
    pub supports_dry_run: bool,
    pub default_dry_run: bool,
    pub live_write_available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

/// Response payload returned by `POST /api/tracker/sync`.
#[derive(Debug, Clone, Serialize)]
pub struct TrackerSyncResponse {
    pub plan: TrackerSyncPlan,
    pub payload: Value,
    pub live_executed: bool,
    pub live_refused: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

/// Evaluates whether live HTTP writes are blocked and returns a human-readable notice if so.
fn live_write_refusal_notice(
    provider: TrackerSyncProvider,
    offline: bool,
    no_ai: bool,
    token_configured: bool,
) -> String {
    if offline {
        return format!(
            "Écriture live vers {} refusée : le daemon tourne en mode --offline. Plan dry-run généré sans appel réseau.",
            provider.display_name()
        );
    }
    if no_ai {
        return format!(
            "Écriture live vers {} refusée : le daemon tourne en mode --no-ai. Plan dry-run généré sans appel réseau.",
            provider.display_name()
        );
    }
    if !token_configured {
        return format!(
            "Écriture live vers {} refusée : variable d'environnement `{}` absente ou vide. Plan dry-run généré sans appel réseau.",
            provider.display_name(),
            provider.token_env_var()
        );
    }
    format!(
        "Écriture live HTTP vers {} désactivée dans ce build local-first : plan dry-run généré prêt à l'import sans appel réseau.",
        provider.display_name()
    )
}

fn is_token_configured(provider: TrackerSyncProvider) -> bool {
    std::env::var(provider.token_env_var()).is_ok_and(|value| !value.trim().is_empty())
}

/// `GET /api/tracker/providers` — lists supported tracker adapters and their local availability.
pub async fn list_tracker_providers(
    State(state): State<Arc<AppState>>,
) -> Json<Vec<TrackerProviderInfo>> {
    let items = TrackerSyncProvider::ALL
        .into_iter()
        .map(|provider| {
            let token_configured = is_token_configured(provider);
            let notice =
                live_write_refusal_notice(provider, state.offline, state.no_ai, token_configured);
            TrackerProviderInfo {
                id: provider.as_str(),
                label: provider.display_name(),
                token_env_var: provider.token_env_var(),
                token_configured,
                offline: state.offline,
                no_ai: state.no_ai,
                supports_dry_run: true,
                default_dry_run: true,
                live_write_available: false,
                notice: Some(notice),
            }
        })
        .collect();
    Json(items)
}

/// `POST /api/tracker/sync` — computes a provider-specific sync plan (`dry_run: true` by default).
pub async fn post_tracker_sync(
    State(state): State<Arc<AppState>>,
    Json(req): Json<TrackerSyncRequest>,
) -> Result<Json<TrackerSyncResponse>, ServerError> {
    let provider = TrackerSyncProvider::from_str(&req.provider)
        .map_err(|err| ServerError::BadRequest(err.to_string()))?;

    let (bundle, existing_links) = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        (
            guard.compile_product_spec(),
            guard.tracker_links().links.clone(),
        )
    };

    let adapter = tracker_adapter(provider);
    let payload = adapter.export_payload(&bundle)?;

    let (live_refused, notice) = if req.dry_run {
        (false, None)
    } else {
        let token_configured = is_token_configured(provider);
        (
            true,
            Some(live_write_refusal_notice(
                provider,
                state.offline,
                state.no_ai,
                token_configured,
            )),
        )
    };

    // Always emit a dry-run plan when no live HTTP write occurred.
    let plan = adapter.build_sync_plan(&bundle, &existing_links, true);

    Ok(Json(TrackerSyncResponse {
        plan,
        payload,
        live_executed: false,
        live_refused,
        notice,
    }))
}
