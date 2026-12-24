//! Integration tests for the live `routeloom-hub` proxy using an in-process Hub router.

use std::net::{Ipv4Addr, SocketAddr};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use routeloom_hub::{build_router as build_hub_router, HubState};
use routeloom_server::{build_router, AppState, ServerConfig, TOKEN_HEADER};
use routeloom_store::RepoStore;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower::ServiceExt;

async fn spawn_in_process_hub() -> String {
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
        .await
        .expect("bind hub listener");
    let addr = listener.local_addr().expect("hub local_addr");
    let router = build_hub_router(HubState::new());
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    format!("http://{addr}")
}

fn setup_server_router() -> (
    axum::Router,
    std::sync::Arc<AppState>,
    String,
    tempfile::TempDir,
    tempfile::TempDir,
) {
    let repo_dir = tempfile::tempdir().expect("repo tempdir");
    let data_dir = tempfile::tempdir().expect("data tempdir");
    let store = RepoStore::new(repo_dir.path());
    store
        .init("hub-proxy-test", "Hub proxy integration test")
        .expect("init repo");

    let cfg = ServerConfig::new(repo_dir.path());
    let token = "test-session-token-hub-proxy".to_owned();
    let state = std::sync::Arc::new(
        AppState::new_with_data_dir(
            store,
            cfg.port,
            token.clone(),
            false,
            false,
            Some(data_dir.path().to_path_buf()),
        )
        .expect("app state"),
    );
    (
        build_router(std::sync::Arc::clone(&state)),
        state,
        token,
        repo_dir,
        data_dir,
    )
}

async fn send_json(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(
            "host",
            format!("127.0.0.1:{}", routeloom_server::DEFAULT_PORT),
        )
        .header(TOKEN_HEADER, token);
    let req = if let Some(json_body) = body {
        builder = builder.header("content-type", "application/json");
        builder
            .body(Body::from(serde_json::to_vec(&json_body).expect("encode")))
            .expect("request")
    } else {
        builder.body(Body::empty()).expect("request")
    };
    let resp = app.clone().oneshot(req).await.expect("oneshot");
    let status = resp.status();
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    let json: Value = serde_json::from_slice(&bytes).expect("json response");
    (status, json)
}

#[tokio::test]
async fn hub_proxy_full_lifecycle_config_acquire_conflict_status_and_release() {
    let hub_url = spawn_in_process_hub().await;
    let (app, state, token, repo_dir, _data_dir) = setup_server_router();

    let (status, initial) = send_json(&app, "GET", "/api/hub/status", &token, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(initial["connected"], false);

    let (bad_status, _bad) = send_json(
        &app,
        "PUT",
        "/api/hub/config",
        &token,
        Some(json!({ "hub_url": "http://169.254.169.254/latest/meta-data" })),
    )
    .await;
    assert_eq!(bad_status, StatusCode::BAD_REQUEST);

    let (cfg_status, cfg_resp) = send_json(
        &app,
        "PUT",
        "/api/hub/config",
        &token,
        Some(json!({ "hub_url": hub_url })),
    )
    .await;
    assert_eq!(cfg_status, StatusCode::OK);
    assert_eq!(cfg_resp["connected"], true);
    assert_eq!(cfg_resp["hub_url"], hub_url);
    assert!(state.hub_client.path().exists());
    assert!(!state.hub_client.path().starts_with(repo_dir.path()));

    // Acquire first lease -> 201 Created (repo_id auto-filled by proxy)
    let (acq1_status, acq1) = send_json(
        &app,
        "POST",
        "/api/hub/leases",
        &token,
        Some(json!({
            "agent_id": "agent-alpha",
            "scopes": ["zone:billing", "surface:invoices"],
            "ttl_seconds": 300,
            "pr_number": 42
        })),
    )
    .await;
    assert_eq!(acq1_status, StatusCode::CREATED);
    let lease_id = acq1["lease"]["lease_id"]
        .as_str()
        .expect("lease_id")
        .to_owned();

    // Overlapping lease -> 409 Conflict preserved verbatim
    let (acq2_status, acq2) = send_json(
        &app,
        "POST",
        "/api/hub/leases",
        &token,
        Some(json!({
            "agent_id": "agent-beta",
            "scopes": ["zone:billing"],
            "ttl_seconds": 300,
            "pr_number": 43
        })),
    )
    .await;
    assert_eq!(acq2_status, StatusCode::CONFLICT);
    assert_eq!(acq2["conflicts"].as_array().map(Vec::len), Some(1));
    assert_eq!(acq2["conflicts"][0]["lease_id"], lease_id);

    // Status reflects active lease, recent collision, merge order, and valid provenance chain
    let (stat_status, stat) = send_json(&app, "GET", "/api/hub/status", &token, None).await;
    assert_eq!(stat_status, StatusCode::OK);
    assert_eq!(stat["connected"], true);
    assert_eq!(stat["active_leases"].as_array().map(Vec::len), Some(1));
    assert_eq!(stat["recent_collisions"].as_array().map(Vec::len), Some(1));
    assert_eq!(stat["merge_order"].as_array().map(Vec::len), Some(1));
    assert_eq!(stat["merge_order"][0]["pr_number"], 42);
    assert_eq!(stat["chain_valid"], true);
    assert!(
        stat["recent_provenance"]
            .as_array()
            .is_some_and(|events| events.len() >= 2),
        "expected provenance events"
    );

    // Release lease -> 200 OK
    let (del_status, del) = send_json(
        &app,
        "DELETE",
        &format!("/api/hub/leases/{lease_id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(del_status, StatusCode::OK);
    assert_eq!(del["deleted"], true);

    // Confirm empty leases after release
    let (_, after_del) = send_json(&app, "GET", "/api/hub/status", &token, None).await;
    assert_eq!(after_del["active_leases"].as_array().map(Vec::len), Some(0));

    // Disconnect cleanly
    let (disc_status, disc) = send_json(
        &app,
        "PUT",
        "/api/hub/config",
        &token,
        Some(json!({ "hub_url": Value::Null })),
    )
    .await;
    assert_eq!(disc_status, StatusCode::OK);
    assert_eq!(disc["connected"], false);
    assert!(disc.get("hub_url").is_none());
}

#[tokio::test]
async fn hub_proxy_rejects_invalid_schemes_and_credentials() {
    let (app, _state, token, _repo_dir, _data_dir) = setup_server_router();

    for bad_url in [
        "ftp://127.0.0.1:4780",
        "http://user:pass@127.0.0.1:4780",
        "http://127.0.0.1:4780?token=leak",
        "http://0.0.0.0:4780",
        "http://[::]:4780",
        "http://metadata.google.internal",
    ] {
        let (status, _) = send_json(
            &app,
            "PUT",
            "/api/hub/config",
            &token,
            Some(json!({ "hub_url": bad_url })),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "expected 400 for {bad_url}"
        );
    }
}
