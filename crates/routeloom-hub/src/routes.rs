//! HTTP route handlers and router construction for `routeloom-hub`.

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderValue, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use crate::leases::{CreateLeaseRequest, HubState, LeaseError};

/// Hard maximum JSON body size for hub coordination metadata (`64 KiB`).
pub const MAX_BODY_BYTES: usize = 64 * 1024;

/// Optional query filter scoping list/merge-order/provenance calls to one repository.
#[derive(Debug, Default, Deserialize)]
pub struct RepoQuery {
    pub repo_id: Option<String>,
}

/// Builds the `routeloom-hub` `axum` router with all `/hub/*` routes and hardening layers.
pub fn build_router(state: HubState) -> Router {
    Router::new()
        .route("/hub/health", get(health))
        .route("/hub/leases", post(create_lease).get(list_leases))
        .route("/hub/leases/{lease_id}", delete(delete_lease))
        .route("/hub/merge-order", get(merge_order))
        .route("/hub/provenance", get(provenance))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn(security_headers_middleware))
        .with_state(state)
}

async fn security_headers_middleware(request: Request<Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn health(State(state): State<HubState>) -> Response {
    match state.health() {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn create_lease(
    State(state): State<HubState>,
    Json(payload): Json<CreateLeaseRequest>,
) -> Response {
    match state.acquire_lease(&payload) {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn list_leases(State(state): State<HubState>, Query(query): Query<RepoQuery>) -> Response {
    match state.list_leases(query.repo_id.as_deref()) {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn delete_lease(State(state): State<HubState>, Path(lease_id): Path<String>) -> Response {
    match state.release_lease(&lease_id) {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn merge_order(State(state): State<HubState>, Query(query): Query<RepoQuery>) -> Response {
    match state.merge_order(query.repo_id.as_deref()) {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(err) => error_response(err),
    }
}

async fn provenance(State(state): State<HubState>, Query(query): Query<RepoQuery>) -> Response {
    match state.provenance(query.repo_id.as_deref()) {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(err) => error_response(err),
    }
}

fn error_response(err: LeaseError) -> Response {
    match err {
        LeaseError::InvalidRequest(msg) => {
            (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response()
        }
        LeaseError::Conflict {
            conflicts,
            provenance_hash,
            event_seq,
        } => (
            StatusCode::CONFLICT,
            Json(json!({
                "error": "scope collision with active lease(s)",
                "conflicts": conflicts,
                "provenance_hash": provenance_hash,
                "event_seq": event_seq,
            })),
        )
            .into_response(),
        LeaseError::NotFound(lease_id) => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "lease not found or already expired",
                "lease_id": lease_id,
            })),
        )
            .into_response(),
        LeaseError::LockPoisoned => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "hub internal state error" })),
        )
            .into_response(),
    }
}
