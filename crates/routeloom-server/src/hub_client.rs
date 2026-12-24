//! Off-repo `routeloom-hub` config store and hardened HTTP proxy handlers.
//!
//! Stores optional `hub_url` outside Git (`hub-config.json`), falling back to `ROUTELOOM_HUB_URL`.
//! Proxies lease, collision, merge-order, and provenance calls with strict timeout and no redirects,
//! preserving upstream status codes (including `201 Created` and `409 Conflict`).

use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use reqwest::redirect::Policy;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::ServerError;
use crate::state::AppState;

pub const HUB_CONFIG_FILENAME: &str = "hub-config.json";
pub const HUB_URL_ENV: &str = "ROUTELOOM_HUB_URL";
pub const HUB_HTTP_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_HUB_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const BLOCKED_METADATA_HOSTS: &[&str] = &[
    "169.254.169.254",
    "metadata.google.internal",
    "metadata.goog",
    "metadata",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredHubConfig {
    pub hub_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HubConfigRequest {
    #[serde(default)]
    pub hub_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct HubStatusQuery {
    #[serde(default)]
    pub repo_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HubStatusResponse {
    pub connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hub_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo_id: Option<String>,
    pub active_leases: Vec<Value>,
    pub collision_matrix: Vec<Value>,
    pub recent_collisions: Vec<Value>,
    pub merge_order: Vec<Value>,
    pub recent_provenance: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chain_valid: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl HubStatusResponse {
    fn disconnected(
        hub_url: Option<String>,
        repo_id: Option<String>,
        error: Option<String>,
    ) -> Self {
        Self {
            connected: false,
            hub_url,
            repo_id,
            active_leases: Vec::new(),
            collision_matrix: Vec::new(),
            recent_collisions: Vec::new(),
            merge_order: Vec::new(),
            recent_provenance: Vec::new(),
            chain_valid: None,
            error,
        }
    }
}

/// Off-repo persistence store for the optional `routeloom-hub` URL.
pub struct HubClientStore {
    path: PathBuf,
    client: Client,
    lock: Mutex<()>,
}

impl HubClientStore {
    #[must_use]
    pub fn new_at(base_dir: &Path) -> Self {
        let client = Client::builder()
            .redirect(Policy::none())
            .timeout(HUB_HTTP_TIMEOUT)
            .connect_timeout(HUB_HTTP_TIMEOUT)
            .user_agent(concat!("routeloom/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            path: base_dir.join(HUB_CONFIG_FILENAME),
            client,
            lock: Mutex::new(()),
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn client(&self) -> &Client {
        &self.client
    }

    /// Returns the effective Hub URL (`hub-config.json` overrides `ROUTELOOM_HUB_URL`, including explicit `null`).
    #[must_use]
    pub fn effective_hub_url(&self) -> Option<String> {
        let file_cfg = self.lock.lock().ok().and_then(|_| {
            fs::read_to_string(&self.path)
                .ok()
                .and_then(|raw| serde_json::from_str::<StoredHubConfig>(&raw).ok())
        });
        if let Some(cfg) = file_cfg {
            return cfg
                .hub_url
                .as_deref()
                .and_then(|raw| validate_hub_url(raw).ok());
        }
        std::env::var(HUB_URL_ENV)
            .ok()
            .and_then(|raw| validate_hub_url(&raw).ok())
    }

    /// Validates and atomically persists `hub_url` (or `None` to disconnect) outside Git.
    pub fn save_hub_url(&self, raw: Option<&str>) -> Result<Option<String>, ServerError> {
        let normalized = match raw.map(str::trim).filter(|s| !s.is_empty()) {
            Some(url) => Some(validate_hub_url(url)?),
            None => None,
        };
        let cfg = StoredHubConfig {
            hub_url: normalized.clone(),
        };
        let _guard = self
            .lock
            .lock()
            .map_err(|_| ServerError::Conflict("hub-config lock poisoned".to_owned()))?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|err| ServerError::Conflict(err.to_string()))?;
        }
        let body = serde_json::to_string_pretty(&cfg)
            .map_err(|err| ServerError::Conflict(err.to_string()))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, format!("{body}\n"))
            .map_err(|err| ServerError::Conflict(err.to_string()))?;
        fs::rename(&tmp, &self.path).map_err(|err| ServerError::Conflict(err.to_string()))?;
        Ok(normalized)
    }
}

/// Validates an `http://` or `https://` Hub URL (allows loopback, blocks metadata/link-local IPs).
pub fn validate_hub_url(raw: &str) -> Result<String, ServerError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ServerError::BadRequest(
            "hub_url must not be empty".to_owned(),
        ));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|e| ServerError::BadRequest(format!("invalid hub_url: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(ServerError::BadRequest(
            "hub_url must use http:// or https://".to_owned(),
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ServerError::BadRequest(
            "hub_url must not embed credentials".to_owned(),
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(ServerError::BadRequest(
            "hub_url must not contain query parameters or fragments".to_owned(),
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| ServerError::BadRequest("hub_url is missing a host".to_owned()))?;
    let host_lower = host
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();
    if BLOCKED_METADATA_HOSTS.contains(&host_lower.as_str()) {
        return Err(ServerError::BadRequest(
            "hub_url host is blocked (metadata endpoint)".to_owned(),
        ));
    }
    if let Ok(ip) = host_lower.parse::<IpAddr>() {
        if is_blocked_hub_ip(ip) {
            return Err(ServerError::BadRequest(format!(
                "hub_url IP {ip} is blocked (link-local/unspecified)"
            )));
        }
    }
    Ok(parsed.as_str().trim_end_matches('/').to_owned())
}

const fn is_blocked_hub_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_v4(v4),
        IpAddr::V6(v6) => is_blocked_v6(v6),
    }
}

const fn is_blocked_v4(v4: Ipv4Addr) -> bool {
    v4.is_link_local() || v4.is_unspecified()
}

const fn is_blocked_v6(v6: Ipv6Addr) -> bool {
    if let Some(mapped) = v6.to_ipv4_mapped() {
        return is_blocked_v4(mapped);
    }
    v6.is_unspecified() || ((v6.segments()[0] & 0xffc0) == 0xfe80)
}

fn validate_lease_id(raw: &str) -> Result<&str, ServerError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(ServerError::BadRequest("invalid lease_id".to_owned()));
    }
    Ok(trimmed)
}

async fn read_bounded_json(resp: reqwest::Response) -> Result<(StatusCode, Value), String> {
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    if resp
        .content_length()
        .is_some_and(|l| l > MAX_HUB_RESPONSE_BYTES as u64)
    {
        return Err("hub response exceeded size limit".to_owned());
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|err| format!("failed to read hub response: {err}"))?;
    if bytes.len() > MAX_HUB_RESPONSE_BYTES {
        return Err("hub response exceeded size limit".to_owned());
    }
    let value = serde_json::from_slice::<Value>(&bytes)
        .unwrap_or_else(|_| json!({ "error": String::from_utf8_lossy(&bytes).trim() }));
    Ok((status, value))
}

async fn fetch_hub_json(
    client: &Client,
    url: &str,
    repo_id: Option<&str>,
) -> Result<Value, String> {
    let mut req = client.get(url);
    if let Some(repo) = repo_id.filter(|s| !s.is_empty()) {
        req = req.query(&[("repo_id", repo)]);
    }
    let resp = req.send().await.map_err(|err| err.to_string())?;
    let (status, body) = read_bounded_json(resp).await?;
    if !status.is_success() {
        let msg = body
            .get("error")
            .and_then(Value::as_str)
            .map_or_else(|| format!("HTTP {}", status.as_u16()), ToOwned::to_owned);
        return Err(msg);
    }
    Ok(body)
}

fn value_array(val: &Value, key: &str) -> Vec<Value> {
    val.get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

async fn forward_result(result: Result<reqwest::Response, reqwest::Error>) -> Response {
    match result {
        Ok(resp) => match read_bounded_json(resp).await {
            Ok((status, body)) => (status, Json(body)).into_response(),
            Err(err) => (StatusCode::BAD_GATEWAY, Json(json!({ "error": err }))).into_response(),
        },
        Err(err) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": format!("hub request failed: {err}") })),
        )
            .into_response(),
    }
}

/// Probes the configured `routeloom-hub` and returns an aggregated radar snapshot.
pub async fn probe_hub_status(
    store: &HubClientStore,
    repo_id: Option<String>,
) -> HubStatusResponse {
    let clean_repo = repo_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let Some(hub_url) = store.effective_hub_url() else {
        return HubStatusResponse::disconnected(None, clean_repo, None);
    };
    let (client, repo_ref) = (store.client(), clean_repo.as_deref());
    let health_url = format!("{hub_url}/hub/health");
    let leases_url = format!("{hub_url}/hub/leases");
    let merge_url = format!("{hub_url}/hub/merge-order");
    let prov_url = format!("{hub_url}/hub/provenance");
    let (health_res, leases_res, merge_res, prov_res) = tokio::join!(
        fetch_hub_json(client, &health_url, None),
        fetch_hub_json(client, &leases_url, repo_ref),
        fetch_hub_json(client, &merge_url, repo_ref),
        fetch_hub_json(client, &prov_url, repo_ref),
    );
    if let Err(err) = health_res {
        return HubStatusResponse::disconnected(Some(hub_url), clean_repo, Some(err));
    }
    let leases = leases_res.unwrap_or_else(|_| json!({}));
    let merge = merge_res.unwrap_or_else(|_| json!({}));
    let prov = prov_res.unwrap_or_else(|_| json!({}));
    HubStatusResponse {
        connected: true,
        hub_url: Some(hub_url),
        repo_id: clean_repo,
        active_leases: value_array(&leases, "active_leases"),
        collision_matrix: value_array(&leases, "collision_matrix"),
        recent_collisions: value_array(&leases, "recent_collisions"),
        merge_order: value_array(&merge, "order"),
        recent_provenance: value_array(&prov, "events"),
        chain_valid: prov.get("chain_valid").and_then(Value::as_bool),
        error: None,
    }
}

/// `GET /api/hub/status?repo_id=` — probes the configured `routeloom-hub`.
pub async fn get_hub_status(
    State(state): State<Arc<AppState>>,
    Query(query): Query<HubStatusQuery>,
) -> Json<HubStatusResponse> {
    Json(probe_hub_status(&state.hub_client, query.repo_id).await)
}

/// `PUT /api/hub/config` — persists optional `hub_url` off-repo and returns fresh status.
pub async fn put_hub_config(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<HubConfigRequest>,
) -> Result<Json<HubStatusResponse>, ServerError> {
    state.hub_client.save_hub_url(payload.hub_url.as_deref())?;
    Ok(Json(probe_hub_status(&state.hub_client, None).await))
}

/// `POST /api/hub/leases` — proxies semantic lease acquisition, preserving `201` and `409`.
pub async fn post_hub_lease(
    State(state): State<Arc<AppState>>,
    Json(mut payload): Json<Value>,
) -> Response {
    let Some(hub_url) = state.hub_client.effective_hub_url() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "hub_url is not configured" })),
        )
            .into_response();
    };
    if let Some(obj) = payload.as_object_mut() {
        let missing = obj
            .get("repo_id")
            .and_then(Value::as_str)
            .is_none_or(|s| s.trim().is_empty());
        if missing {
            obj.insert(
                "repo_id".to_owned(),
                Value::String(state.project_id.clone()),
            );
        }
    }
    let res = state
        .hub_client
        .client()
        .post(format!("{hub_url}/hub/leases"))
        .json(&payload)
        .send()
        .await;
    forward_result(res).await
}

/// `DELETE /api/hub/leases/{lease_id}` — proxies semantic lease release.
pub async fn delete_hub_lease(
    State(state): State<Arc<AppState>>,
    AxumPath(lease_id): AxumPath<String>,
) -> Response {
    let valid_id = match validate_lease_id(&lease_id) {
        Ok(id) => id,
        Err(err) => return err.into_response(),
    };
    let Some(hub_url) = state.hub_client.effective_hub_url() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "hub_url is not configured" })),
        )
            .into_response();
    };
    let res = state
        .hub_client
        .client()
        .delete(format!("{hub_url}/hub/leases/{valid_id}"))
        .send()
        .await;
    forward_result(res).await
}
