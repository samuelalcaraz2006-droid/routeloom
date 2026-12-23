use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::header::{
    CONTENT_SECURITY_POLICY, CONTENT_TYPE, HOST, REFERRER_POLICY, SET_COOKIE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderValue, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

use crate::security::TOKEN_COOKIE;
use crate::state::AppState;

#[derive(RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/../../apps/studio/dist"]
struct StudioAssets;

/// Serves the embedded Vite Studio bundle on `/` and SPA fallback routes.
///
/// Validates loopback `Host`, issues the `HttpOnly; SameSite=Strict` session cookie on
/// `index.html`, and attaches strict security headers.
pub async fn serve_studio_asset(
    State(state): State<Arc<AppState>>,
    request: Request<Body>,
) -> Response {
    let host = request
        .headers()
        .get(HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if host != format!("127.0.0.1:{}", state.port) && host != format!("localhost:{}", state.port) {
        return (StatusCode::FORBIDDEN, "invalid Host header").into_response();
    }

    let raw_path = request.uri().path().trim_start_matches('/');
    let asset_path = if raw_path.is_empty() {
        "index.html"
    } else {
        raw_path
    };

    if let Some(file) = StudioAssets::get(asset_path) {
        let mime = mime_guess::from_path(asset_path).first_or_octet_stream();
        let is_html = asset_path == "index.html";
        return build_asset_response(file.data.into_owned(), mime.as_ref(), is_html, &state.token);
    }

    // SPA fallback to `index.html` only for extensionless navigation routes.
    if !asset_path.contains('.') {
        if let Some(index) = StudioAssets::get("index.html") {
            return build_asset_response(
                index.data.into_owned(),
                "text/html; charset=utf-8",
                true,
                &state.token,
            );
        }
    }

    (StatusCode::NOT_FOUND, "not found").into_response()
}

fn build_asset_response(
    bytes: Vec<u8>,
    content_type: &str,
    is_html: bool,
    token: &str,
) -> Response {
    let mut response = Response::new(Body::from(bytes));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();

    if let Ok(ct) = HeaderValue::from_str(content_type) {
        headers.insert(CONTENT_TYPE, ct);
    }
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:; frame-src 'self' http://127.0.0.1:* http://localhost:* http://*.localhost:*; frame-ancestors 'none'",
        ),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));

    if is_html {
        let cookie_val = format!("{TOKEN_COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/");
        if let Ok(cv) = HeaderValue::from_str(&cookie_val) {
            headers.insert(SET_COOKIE, cv);
        }
    }

    response
}
