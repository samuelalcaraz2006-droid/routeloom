use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::extract::{Path, State};
use axum::http::header::{
    CACHE_CONTROL, CONNECTION, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE, COOKIE, HOST,
    LOCATION, ORIGIN, PROXY_AUTHENTICATE, PROXY_AUTHORIZATION, SET_COOKIE, TE, TRAILER,
    TRANSFER_ENCODING, UPGRADE,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Request, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::ServerError;
use crate::preview_profiles::{
    validate_loopback_upstream, validate_profile_id, PreviewProfile, PreviewSimulationMode,
    UpsertPreviewProfileInput,
};
use crate::security::TOKEN_COOKIE;
use crate::state::AppState;

const MAX_PROXY_BODY_BYTES: usize = 10 * 1024 * 1024;
const SIMULATED_STATE_HEADER: HeaderName = HeaderName::from_static("x-routeloom-simulated-state");
const NEXTJS_REDIRECT_HEADER: HeaderName = HeaderName::from_static("x-nextjs-redirect");
const X_FRAME_OPTIONS_HEADER: HeaderName = HeaderName::from_static("x-frame-options");
const KEEP_ALIVE_HEADER: HeaderName = HeaderName::from_static("keep-alive");

/// Reusable loopback HTTP client stored on [`AppState`].
pub type ProxyHttpClient = Client<HttpConnector, Full<Bytes>>;

/// Builds a fresh loopback HTTP/1.1 client bound to the current Tokio runtime.
#[must_use]
pub fn build_proxy_client() -> ProxyHttpClient {
    Client::builder(TokioExecutor::new()).build_http()
}

/// Request payload for `POST /api/preview-profiles`.
#[derive(Debug, Deserialize)]
pub struct CreatePreviewProfileRequest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub persona_id: Option<String>,
    pub upstream_origin: String,
    #[serde(default)]
    pub simulation_mode: Option<PreviewSimulationMode>,
}

/// Request payload for `PUT /api/preview-profiles/{id}`.
#[derive(Debug, Deserialize)]
pub struct UpdatePreviewProfileRequest {
    pub name: String,
    #[serde(default)]
    pub persona_id: Option<String>,
    pub upstream_origin: String,
    #[serde(default)]
    pub simulation_mode: Option<PreviewSimulationMode>,
}

/// Request payload for `POST /api/preview-profiles/{id}/simulate`.
#[derive(Debug, Deserialize)]
pub struct SimulatePreviewProfileRequest {
    pub mode: PreviewSimulationMode,
}

/// `GET /api/preview-profiles`
pub async fn list_preview_profiles(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<PreviewProfile>>, ServerError> {
    let profiles = state.preview_profiles.list_profiles()?;
    Ok(Json(profiles))
}

/// `POST /api/preview-profiles`
pub async fn create_preview_profile(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreatePreviewProfileRequest>,
) -> Result<Json<PreviewProfile>, ServerError> {
    let profile = state
        .preview_profiles
        .upsert_profile(UpsertPreviewProfileInput {
            id: req.id,
            name: req.name,
            persona_id: req.persona_id,
            upstream_origin: req.upstream_origin,
            simulation_mode: req.simulation_mode,
        })?;
    Ok(Json(profile))
}

/// `PUT /api/preview-profiles/{id}`
pub async fn update_preview_profile(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<UpdatePreviewProfileRequest>,
) -> Result<Json<PreviewProfile>, ServerError> {
    let profile = state
        .preview_profiles
        .upsert_profile(UpsertPreviewProfileInput {
            id,
            name: req.name,
            persona_id: req.persona_id,
            upstream_origin: req.upstream_origin,
            simulation_mode: req.simulation_mode,
        })?;
    Ok(Json(profile))
}

/// `DELETE /api/preview-profiles/{id}`
pub async fn delete_preview_profile(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ServerError> {
    state.preview_profiles.delete_profile(&id)?;
    Ok(Json(json!({ "deleted": id })))
}

/// `POST /api/preview-profiles/{id}/simulate`
pub async fn simulate_preview_profile(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<SimulatePreviewProfileRequest>,
) -> Result<Json<PreviewProfile>, ServerError> {
    let profile = state.preview_profiles.set_simulation_mode(&id, req.mode)?;
    Ok(Json(profile))
}

/// `POST /api/preview-profiles/{id}/clear-cookies`
pub async fn clear_preview_profile_cookies(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<PreviewProfile>, ServerError> {
    let profile = state.preview_profiles.clear_cookies(&id)?;
    Ok(Json(profile))
}

/// Extracts `<profile_id>` from `Host: <profile_id>.localhost:<expected_port>`.
#[must_use]
pub fn extract_profile_host(host: &str, expected_port: u16) -> Option<String> {
    let (hostname, port_str) = host.split_once(':')?;
    let port: u16 = port_str.parse().ok()?;
    if port != expected_port {
        return None;
    }
    let lowered = hostname.to_ascii_lowercase();
    let label = lowered.strip_suffix(".localhost")?;
    validate_profile_id(label).ok()?;
    Some(label.to_owned())
}

/// Outer middleware isolating `Host: <profile_id>.localhost:<port>` from RouteLoom's API and Studio.
///
/// Matched requests never pass through to the inner router and cannot reach `/api/*` or `routeloom_token`.
pub async fn preview_proxy_middleware(
    State(state): State<Arc<AppState>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if let Some(profile_id) = extract_profile_host(host, state.port) {
        return handle_proxy_request(&state, &profile_id, request).await;
    }
    next.run(request).await
}

async fn handle_proxy_request(
    state: &AppState,
    profile_id: &str,
    request: Request<Body>,
) -> Response {
    let profile = match state.preview_profiles.get_profile(profile_id) {
        Ok(p) => p,
        Err(ServerError::NotFound(_)) => {
            return html_page(
                StatusCode::NOT_FOUND,
                None,
                "Preview profile not found",
                "No preview profile matches this loopback origin.",
            );
        }
        Err(err) => return err.into_response(),
    };

    match profile.simulation_mode {
        PreviewSimulationMode::Error500 => {
            return html_page(
                StatusCode::INTERNAL_SERVER_ERROR,
                Some("error_500"),
                "Simulated server error (500)",
                "RouteLoom is simulating an HTTP 500 error for this preview profile.",
            );
        }
        PreviewSimulationMode::Unauthorized403 => {
            return html_page(
                StatusCode::FORBIDDEN,
                Some("unauthorized_403"),
                "Simulated access denied (403)",
                "RouteLoom is simulating an HTTP 403 unauthorized state for this preview profile.",
            );
        }
        PreviewSimulationMode::Loading => {
            return loading_skeleton_page();
        }
        PreviewSimulationMode::Normal => {}
    }

    forward_to_upstream(state, &profile, request).await
}

async fn forward_to_upstream(
    state: &AppState,
    profile: &PreviewProfile,
    request: Request<Body>,
) -> Response {
    let upstream_origin = match validate_loopback_upstream(&profile.upstream_origin) {
        Ok(origin) => origin,
        Err(err) => return err.into_response(),
    };
    let upstream_authority = upstream_origin
        .strip_prefix("http://")
        .unwrap_or(&upstream_origin);
    let upstream_port = upstream_authority
        .split_once(':')
        .map_or("", |(_, port)| port);

    let out_req = match build_upstream_request(
        state,
        &profile.id,
        &upstream_origin,
        upstream_authority,
        request,
    )
    .await
    {
        Ok(req) => req,
        Err(resp) => return resp,
    };

    let upstream_res = match state.proxy_client.request(out_req).await {
        Ok(res) => res,
        Err(err) => {
            return html_page(
                StatusCode::BAD_GATEWAY,
                None,
                "Preview upstream unreachable",
                &format!("Could not connect to {upstream_origin}: {err}"),
            );
        }
    };

    let (res_parts, res_body) = upstream_res.into_parts();
    let set_cookies: Vec<String> = res_parts
        .headers
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok().map(str::to_owned))
        .collect();
    if let Err(err) = state
        .preview_profiles
        .merge_set_cookies(&profile.id, &set_cookies)
    {
        return err.into_response();
    }

    let body_bytes = match res_body.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("upstream response read error: {err}"),
            )
                .into_response();
        }
    };

    let proxy_origin = format!("http://{}.localhost:{}", profile.id, state.port);
    let mut response = Response::new(Body::from(body_bytes));
    *response.status_mut() = res_parts.status;
    copy_response_headers(
        &res_parts.headers,
        response.headers_mut(),
        upstream_port,
        &proxy_origin,
    );
    response
}

async fn build_upstream_request(
    state: &AppState,
    profile_id: &str,
    upstream_origin: &str,
    upstream_authority: &str,
    request: Request<Body>,
) -> Result<Request<Full<Bytes>>, Response> {
    let (parts, body) = request.into_parts();
    let path_and_query = parts
        .uri
        .path_and_query()
        .map_or("/", hyper::http::uri::PathAndQuery::as_str);
    if !path_and_query.starts_with('/') {
        return Err((StatusCode::BAD_REQUEST, "invalid proxy request path").into_response());
    }
    let target_uri: Uri = format!("{upstream_origin}{path_and_query}")
        .parse()
        .map_err(|err| {
            (
                StatusCode::BAD_REQUEST,
                format!("invalid proxy target URI: {err}"),
            )
                .into_response()
        })?;

    let body_bytes = to_bytes(body, MAX_PROXY_BODY_BYTES).await.map_err(|err| {
        (
            StatusCode::PAYLOAD_TOO_LARGE,
            format!("proxy request body error: {err}"),
        )
            .into_response()
    })?;

    let jar_cookies = state
        .preview_profiles
        .load_cookies(profile_id)
        .map_err(IntoResponse::into_response)?;

    let mut out_req = Request::builder()
        .method(parts.method)
        .uri(target_uri)
        .body(Full::new(body_bytes))
        .map_err(|err| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("failed to build upstream request: {err}"),
            )
                .into_response()
        })?;

    copy_request_headers(
        &parts.headers,
        out_req.headers_mut(),
        upstream_authority,
        upstream_origin,
        &jar_cookies,
    );
    Ok(out_req)
}

fn copy_request_headers(
    src: &HeaderMap,
    dst: &mut HeaderMap,
    upstream_authority: &str,
    upstream_origin: &str,
    jar_cookies: &BTreeMap<String, String>,
) {
    for (name, value) in src {
        if is_hop_by_hop(name)
            || *name == HOST
            || *name == ORIGIN
            || *name == COOKIE
            || *name == CONTENT_LENGTH
        {
            continue;
        }
        dst.append(name.clone(), value.clone());
    }

    if let Ok(hv) = HeaderValue::from_str(upstream_authority) {
        dst.insert(HOST, hv);
    }
    if src.contains_key(ORIGIN) {
        if let Ok(ov) = HeaderValue::from_str(upstream_origin) {
            dst.insert(ORIGIN, ov);
        }
    }

    if let Some(cookie_header) = build_merged_cookie_header(src.get(COOKIE), jar_cookies) {
        if let Ok(cv) = HeaderValue::from_str(&cookie_header) {
            dst.insert(COOKIE, cv);
        }
    }
}

fn build_merged_cookie_header(
    incoming: Option<&HeaderValue>,
    jar_cookies: &BTreeMap<String, String>,
) -> Option<String> {
    let mut merged: BTreeMap<String, String> = BTreeMap::new();
    if let Some(header_str) = incoming.and_then(|v| v.to_str().ok()) {
        for part in header_str.split(';') {
            if let Some((name, value)) = part.trim().split_once('=') {
                let name = name.trim();
                if !name.is_empty() && name != TOKEN_COOKIE {
                    merged.insert(name.to_owned(), value.trim().to_owned());
                }
            }
        }
    }
    for (name, value) in jar_cookies {
        merged.insert(name.clone(), value.clone());
    }
    if merged.is_empty() {
        return None;
    }
    Some(
        merged
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; "),
    )
}

fn copy_response_headers(
    src: &HeaderMap,
    dst: &mut HeaderMap,
    upstream_port: &str,
    proxy_origin: &str,
) {
    for (name, value) in src {
        if is_hop_by_hop(name)
            || *name == SET_COOKIE
            || *name == X_FRAME_OPTIONS_HEADER
            || *name == CONTENT_LENGTH
        {
            continue;
        }
        if *name == CONTENT_SECURITY_POLICY {
            if let Ok(csp) = value.to_str() {
                if let Some(stripped) = strip_frame_ancestors(csp) {
                    if let Ok(hv) = HeaderValue::from_str(&stripped) {
                        dst.append(CONTENT_SECURITY_POLICY, hv);
                    }
                }
            }
            continue;
        }
        if *name == LOCATION || *name == NEXTJS_REDIRECT_HEADER {
            if let Ok(loc) = value.to_str() {
                let rewritten = rewrite_loopback_redirect(loc, upstream_port, proxy_origin);
                if let Ok(hv) = HeaderValue::from_str(&rewritten) {
                    dst.append(name.clone(), hv);
                    continue;
                }
            }
        }
        dst.append(name.clone(), value.clone());
    }
}

fn is_hop_by_hop(name: &HeaderName) -> bool {
    *name == CONNECTION
        || *name == KEEP_ALIVE_HEADER
        || *name == PROXY_AUTHENTICATE
        || *name == PROXY_AUTHORIZATION
        || *name == TE
        || *name == TRAILER
        || *name == TRANSFER_ENCODING
        || *name == UPGRADE
}

fn strip_frame_ancestors(csp: &str) -> Option<String> {
    let kept: Vec<&str> = csp
        .split(';')
        .map(str::trim)
        .filter(|dir| {
            !dir.is_empty()
                && !dir
                    .split_whitespace()
                    .next()
                    .is_some_and(|name| name.eq_ignore_ascii_case("frame-ancestors"))
        })
        .collect();
    if kept.is_empty() {
        None
    } else {
        Some(kept.join("; "))
    }
}

fn rewrite_loopback_redirect(value: &str, upstream_port: &str, proxy_origin: &str) -> String {
    if upstream_port.is_empty() {
        return value.to_owned();
    }
    let prefixes = [
        format!("http://127.0.0.1:{upstream_port}"),
        format!("http://localhost:{upstream_port}"),
    ];
    for prefix in prefixes {
        if value == prefix {
            return proxy_origin.to_owned();
        }
        if let Some(rest) = value.strip_prefix(&prefix) {
            if rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('#') {
                return format!("{proxy_origin}{rest}");
            }
        }
    }
    value.to_owned()
}

fn html_page(
    status: StatusCode,
    simulated_state: Option<&'static str>,
    title: &str,
    message: &str,
) -> Response {
    let esc_title = escape_html(title);
    let esc_msg = escape_html(message);
    let body = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{esc_title}</title>\
        <style>body{{margin:0;min-height:100vh;display:grid;place-items:center;font-family:system-ui,sans-serif;\
        background:#f8fafc;color:#0f172a}}main{{max-width:440px;padding:24px;border:1px solid #cbd5e1;\
        border-radius:12px;background:#fff}}h1{{margin:0 0 8px;font-size:18px}}p{{margin:0;color:#475569;font-size:14px}}</style>\
        </head><body><main><h1>{esc_title}</h1><p>{esc_msg}</p></main></body></html>"
    );
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some(state) = simulated_state {
        headers.insert(SIMULATED_STATE_HEADER, HeaderValue::from_static(state));
    }
    response
}

fn loading_skeleton_page() -> Response {
    let body = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Simulated loading</title>\
        <style>body{margin:0;padding:32px;font-family:system-ui,sans-serif;background:#f8fafc}\
        .bar{height:16px;border-radius:8px;background:#e2e8f0;margin-bottom:14px;animation:p 1.6s ease-in-out infinite}\
        .w40{width:40%;height:24px}.w75{width:75%}.w90{width:90%}.card{height:140px;border-radius:12px;background:#e2e8f0;margin-top:24px;animation:p 1.6s ease-in-out infinite}\
        @keyframes p{0%,100%{opacity:.55}50%{opacity:.95}}</style></head>\
        <body><div class=\"bar w40\"></div><div class=\"bar w75\"></div><div class=\"bar w90\"></div><div class=\"card\"></div></body></html>";
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(SIMULATED_STATE_HEADER, HeaderValue::from_static("loading"));
    response
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
