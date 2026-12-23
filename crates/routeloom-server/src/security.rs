use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::header::{COOKIE, HOST, ORIGIN};
use axum::http::{HeaderName, HeaderValue, Method, Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

use crate::state::AppState;

/// Header carrying the ephemeral loopback session token.
pub const TOKEN_HEADER: HeaderName = HeaderName::from_static("x-routeloom-token");

/// Cookie name accepted for browser-based Studio requests.
pub const TOKEN_COOKIE: &str = "routeloom_token";

/// Constant-time byte slice comparison to avoid token timing side channels.
#[must_use]
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Validates loopback `Host`, `Origin`, `Sec-Fetch-Site`, and session token on every `/api/*` request.
pub async fn security_middleware(
    State(state): State<Arc<AppState>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !is_allowed_host(host, state.port) {
        return json_error(
            StatusCode::FORBIDDEN,
            "invalid Host header: loopback access only",
        );
    }

    if let Some(origin_val) = request.headers().get(ORIGIN) {
        let origin = origin_val.to_str().unwrap_or("");
        if !is_allowed_origin(origin, state.port) {
            return json_error(
                StatusCode::FORBIDDEN,
                "invalid Origin header: cross-origin request blocked",
            );
        }
    }

    if is_mutating_method(request.method()) {
        if let Some(sfs_val) = request.headers().get("sec-fetch-site") {
            let sfs = sfs_val.to_str().unwrap_or("");
            if !matches!(sfs, "same-origin" | "none") {
                return json_error(
                    StatusCode::FORBIDDEN,
                    "cross-site mutating request blocked by Sec-Fetch-Site",
                );
            }
        }
    }

    let provided_token = extract_token(&request);
    let token_valid =
        provided_token.is_some_and(|t| constant_time_eq(t.as_bytes(), state.token.as_bytes()));
    if !token_valid {
        return json_error(StatusCode::UNAUTHORIZED, "missing or invalid session token");
    }

    let mut response = next.run(request).await;
    apply_security_headers(response.headers_mut());
    response
}

/// Attaches hardened default response headers (CSP, `nosniff`, `no-referrer`).
pub fn apply_security_headers(headers: &mut axum::http::HeaderMap) {
    headers.insert(
        axum::http::header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'self'; frame-ancestors 'none'"),
    );
    headers.insert(
        axum::http::header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        axum::http::header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
}

fn is_allowed_host(host: &str, port: u16) -> bool {
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

fn is_allowed_origin(origin: &str, port: u16) -> bool {
    origin == format!("http://127.0.0.1:{port}") || origin == format!("http://localhost:{port}")
}

const fn is_mutating_method(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

fn extract_token(request: &Request<Body>) -> Option<&str> {
    if let Some(header) = request.headers().get(&TOKEN_HEADER) {
        if let Ok(val) = header.to_str() {
            return Some(val);
        }
    }
    if let Some(cookie_header) = request.headers().get(COOKIE) {
        if let Ok(cookie_str) = cookie_header.to_str() {
            for part in cookie_str.split(';') {
                if let Some((name, value)) = part.trim().split_once('=') {
                    if name == TOKEN_COOKIE {
                        return Some(value);
                    }
                }
            }
        }
    }
    None
}

fn json_error(status: StatusCode, message: &str) -> Response {
    let mut response = (status, Json(json!({ "error": message }))).into_response();
    apply_security_headers(response.headers_mut());
    response
}
