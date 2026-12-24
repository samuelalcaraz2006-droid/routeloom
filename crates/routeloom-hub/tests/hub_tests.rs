use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use chrono::{DateTime, Duration, TimeZone, Utc};
use http_body_util::BodyExt;
use routeloom_hub::{
    build_router, scopes_overlap, verify_provenance_chain, CreateLeaseRequest, HealthResponse,
    HubState, LeaseCreatedResponse, LeaseReleasedResponse, LeasesListResponse, MergeOrderResponse,
    ProvenanceEventType, ProvenanceResponse, GENESIS_HASH, MAX_PROVENANCE_EVENTS, MAX_TTL_SECONDS,
};
use serde_json::{json, Value};
use tower::ServiceExt;

fn fixed_clock(initial: DateTime<Utc>) -> (Arc<Mutex<DateTime<Utc>>>, routeloom_hub::ClockFn) {
    let cell = Arc::new(Mutex::new(initial));
    let reader = Arc::clone(&cell);
    let clock: routeloom_hub::ClockFn = Arc::new(move || *reader.lock().unwrap());
    (cell, clock)
}

async fn send_json(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value, axum::http::HeaderMap) {
    let mut builder = Request::builder().method(method).uri(uri);
    let req_body = if let Some(val) = body {
        builder = builder.header("content-type", "application/json");
        Body::from(serde_json::to_vec(&val).unwrap())
    } else {
        Body::empty()
    };
    let resp = app
        .clone()
        .oneshot(builder.body(req_body).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    (status, parsed, headers)
}

fn base_time() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 24, 12, 0, 0).unwrap()
}

#[tokio::test]
async fn health_acquire_list_and_release_lifecycle() {
    let (_clock_cell, clock) = fixed_clock(base_time());
    let app = build_router(HubState::with_clock(clock));

    let (status, health_json, headers) = send_json(&app, "GET", "/hub/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(headers.get("referrer-policy").unwrap(), "no-referrer");
    assert_eq!(headers.get("cache-control").unwrap(), "no-store");
    let health: HealthResponse = serde_json::from_value(health_json).unwrap();
    assert_eq!(health.status, "ok");
    assert_eq!(health.mode, "ephemeral-no-source");
    assert_eq!(health.active_leases, 0);

    let (status, created_json, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-alpha",
            "repo_id": "acme/web",
            "scopes": ["./src/auth/login.rs", "src/auth/login.rs/"],
            "ttl_seconds": 300,
            "pr_number": 42,
            "contract_hash": "abc123def"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let created: LeaseCreatedResponse = serde_json::from_value(created_json).unwrap();
    assert!(created.lease.lease_id.starts_with("lease_"));
    assert_eq!(created.lease.scopes, vec!["src/auth/login.rs"]);
    assert_eq!(created.lease.pr_number, Some(42));
    assert_eq!(created.lease.contract_hash.as_deref(), Some("abc123def"));
    assert_eq!(created.provenance_hash.len(), 64);
    assert_eq!(created.event_seq, 1);

    let (status, health_json, _) = send_json(&app, "GET", "/hub/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health_json["active_leases"], 1);

    let (status, list_json, _) = send_json(&app, "GET", "/hub/leases?repo_id=acme/web", None).await;
    assert_eq!(status, StatusCode::OK);
    let listed: LeasesListResponse = serde_json::from_value(list_json).unwrap();
    assert_eq!(listed.active_leases.len(), 1);
    assert_eq!(listed.collision_matrix, []);

    let (status, other_repo_json, _) =
        send_json(&app, "GET", "/hub/leases?repo_id=acme/other", None).await;
    assert_eq!(status, StatusCode::OK);
    let other: LeasesListResponse = serde_json::from_value(other_repo_json).unwrap();
    assert_eq!(other.active_leases, []);

    let release_uri = format!("/hub/leases/{}", created.lease.lease_id);
    let (status, del_json, _) = send_json(&app, "DELETE", &release_uri, None).await;
    assert_eq!(status, StatusCode::OK);
    let released: LeaseReleasedResponse = serde_json::from_value(del_json).unwrap();
    assert!(released.deleted);
    assert_eq!(released.lease_id, created.lease.lease_id);
    assert_eq!(released.event_seq, 2);

    let (status, _, _) = send_json(&app, "DELETE", &release_uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn collision_returns_409_with_details_and_isolates_repos() {
    let (_clock_cell, clock) = fixed_clock(base_time());
    let app = build_router(HubState::with_clock(clock));

    let (status, first_json, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-a",
            "repo_id": "repo-1",
            "scopes": ["src/auth/**"],
            "ttl_seconds": 600,
            "pr_number": 10
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let first: LeaseCreatedResponse = serde_json::from_value(first_json).unwrap();

    // Overlapping descendant scope in same repo -> 409 Conflict
    let (status, conflict_json, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-b",
            "repo_id": "repo-1",
            "scopes": ["src/auth/oauth/callback.rs"],
            "ttl_seconds": 300,
            "pr_number": 11
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let conflicts = conflict_json["conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0]["lease_id"], first.lease.lease_id);
    assert_eq!(conflicts[0]["agent_id"], "agent-a");
    assert_eq!(conflicts[0]["pr_number"], 10);
    assert_eq!(conflict_json["provenance_hash"].as_str().unwrap().len(), 64);

    // Non-overlapping sibling prefix (`src/authz`) in same repo -> 201 Created
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-c",
            "repo_id": "repo-1",
            "scopes": ["src/authz/policy.rs"],
            "ttl_seconds": 300
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Same scope in a different repo -> 201 Created
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-b",
            "repo_id": "repo-2",
            "scopes": ["src/auth/oauth/callback.rs"],
            "ttl_seconds": 300
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Verify collision ring recorded the 409 event for repo-1 only.
    let (status, list_json, _) = send_json(&app, "GET", "/hub/leases?repo_id=repo-1", None).await;
    assert_eq!(status, StatusCode::OK);
    let listed: LeasesListResponse = serde_json::from_value(list_json).unwrap();
    assert_eq!(listed.active_leases.len(), 2);
    assert_eq!(listed.recent_collisions.len(), 1);
    assert_eq!(listed.recent_collisions[0].requesting_agent, "agent-b");

    // Unit checks on scope overlap edge cases.
    assert!(scopes_overlap("src/auth", "src/auth/login.rs"));
    assert!(!scopes_overlap("src/auth", "src/authz"));
    assert!(scopes_overlap(
        "surface:billing:*",
        "surface:billing:invoice"
    ));
    assert!(!scopes_overlap("surface:bill", "surface:billing"));
}

#[tokio::test]
async fn ttl_expiry_releases_scope_and_logs_provenance_event() {
    let (clock_cell, clock) = fixed_clock(base_time());
    let app = build_router(HubState::with_clock(clock));

    let (status, first_json, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-1",
            "repo_id": "repo-ttl",
            "scopes": ["crates/core/src/lib.rs"],
            "ttl_seconds": 60
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let first: LeaseCreatedResponse = serde_json::from_value(first_json).unwrap();

    // Still active at +59s -> collision.
    *clock_cell.lock().unwrap() = base_time() + Duration::seconds(59);
    let (status, _, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-2",
            "repo_id": "repo-ttl",
            "scopes": ["crates/core/src/lib.rs"],
            "ttl_seconds": 120
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Expired at +60s -> new agent acquires cleanly.
    *clock_cell.lock().unwrap() = base_time() + Duration::seconds(60);
    let (status, second_json, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-2",
            "repo_id": "repo-ttl",
            "scopes": ["crates/core/src/lib.rs"],
            "ttl_seconds": 120
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let second: LeaseCreatedResponse = serde_json::from_value(second_json).unwrap();
    assert_ne!(second.lease.lease_id, first.lease.lease_id);

    // Provenance chain must include lease_expired and verify end-to-end.
    let (status, prov_json, _) =
        send_json(&app, "GET", "/hub/provenance?repo_id=repo-ttl", None).await;
    assert_eq!(status, StatusCode::OK);
    let prov: ProvenanceResponse = serde_json::from_value(prov_json).unwrap();
    assert!(prov.chain_valid);
    assert!(verify_provenance_chain(&prov.events, &prov.anchor_hash));
    assert!(prov
        .events
        .iter()
        .any(|e| e.event_type == ProvenanceEventType::LeaseExpired));
}

#[tokio::test]
async fn merge_order_prefers_disjoint_scopes_and_older_ttl() {
    let (_clock_cell, clock) = fixed_clock(base_time());
    let app = build_router(HubState::with_clock(clock));

    // PR 30: shares src/auth prefix with PR 20, newer TTL (500s).
    let (s, _, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-3",
            "repo_id": "repo-merge",
            "scopes": ["src/auth/logout.rs"],
            "ttl_seconds": 500,
            "pr_number": 30
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);

    // PR 20: shares src/auth prefix with PR 30, older TTL (120s).
    let (s, _, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-2",
            "repo_id": "repo-merge",
            "scopes": ["src/auth/login.rs"],
            "ttl_seconds": 120,
            "pr_number": 20
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);

    // PR 10: completely disjoint scope, longer TTL (600s).
    let (s, _, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-1",
            "repo_id": "repo-merge",
            "scopes": ["docs/architecture.md"],
            "ttl_seconds": 600,
            "pr_number": 10
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);

    // Lease without PR number should appear under unassigned_leases.
    let (s, _, _) = send_json(
        &app,
        "POST",
        "/hub/leases",
        Some(json!({
            "agent_id": "agent-scratch",
            "repo_id": "repo-merge",
            "scopes": ["scripts/dev.sh"],
            "ttl_seconds": 300
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);

    let (status, merge_json, _) =
        send_json(&app, "GET", "/hub/merge-order?repo_id=repo-merge", None).await;
    assert_eq!(status, StatusCode::OK);
    let plan: MergeOrderResponse = serde_json::from_value(merge_json).unwrap();
    assert_eq!(plan.total_prs, 3);
    assert_eq!(plan.unassigned_leases.len(), 1);
    let pr_sequence: Vec<u64> = plan.order.iter().map(|e| e.pr_number).collect();
    assert_eq!(pr_sequence, vec![10, 20, 30]);
    assert_eq!(plan.order[0].overlap_count, 0);
    assert_eq!(plan.order[2].depends_on_prs, vec![20]);
}

#[tokio::test]
async fn provenance_log_caps_at_1000_events_and_keeps_valid_hash_chain() {
    let (_clock_cell, clock) = fixed_clock(base_time());
    let state = HubState::with_clock(clock);

    // 505 acquire + 505 release = 1010 events -> 10 evicted, 1000 retained.
    for i in 0..505_u64 {
        let created = state
            .acquire_lease(&CreateLeaseRequest {
                agent_id: format!("agent-{i}"),
                repo_id: "repo-cap".to_owned(),
                scopes: vec![format!("src/module_{i}/mod.rs")],
                ttl_seconds: 300,
                pr_number: Some(i + 1),
                contract_hash: None,
            })
            .unwrap();
        state.release_lease(&created.lease.lease_id).unwrap();
    }

    let app = build_router(state);
    let (status, prov_json, _) = send_json(&app, "GET", "/hub/provenance", None).await;
    assert_eq!(status, StatusCode::OK);
    let prov: ProvenanceResponse = serde_json::from_value(prov_json).unwrap();
    assert_eq!(prov.max_events, MAX_PROVENANCE_EVENTS);
    assert_eq!(prov.total_events, MAX_PROVENANCE_EVENTS);
    assert_eq!(prov.events.len(), MAX_PROVENANCE_EVENTS);
    assert_eq!(prov.evicted_events, 10);
    assert_ne!(prov.anchor_hash, GENESIS_HASH);
    assert!(prov.chain_valid);
    assert_eq!(prov.events.first().unwrap().seq, 11);
    assert_eq!(prov.events.last().unwrap().seq, 1010);
    assert_eq!(prov.head_hash, prov.events.last().unwrap().event_hash);
    assert!(verify_provenance_chain(&prov.events, &prov.anchor_hash));

    // Tampering with any field must invalidate the chain.
    let mut tampered = prov.events.clone();
    tampered[5].agent_id = "mallory".to_owned();
    assert!(!verify_provenance_chain(&tampered, &prov.anchor_hash));
}

#[tokio::test]
async fn rejects_invalid_and_source_code_like_payloads() {
    let (_clock_cell, clock) = fixed_clock(base_time());
    let app = build_router(HubState::with_clock(clock));

    for payload in [
        json!({ "agent_id": "", "repo_id": "r", "scopes": ["a"], "ttl_seconds": 60 }),
        json!({ "agent_id": "a", "repo_id": " ", "scopes": ["a"], "ttl_seconds": 60 }),
        json!({ "agent_id": "a", "repo_id": "r", "scopes": [], "ttl_seconds": 60 }),
        json!({ "agent_id": "a", "repo_id": "r", "scopes": ["src/a.rs"], "ttl_seconds": 0 }),
        json!({ "agent_id": "a", "repo_id": "r", "scopes": ["src/a.rs"], "ttl_seconds": MAX_TTL_SECONDS + 1 }),
        json!({ "agent_id": "a", "repo_id": "r", "scopes": ["fn main() {\n println!(\"hi\");\n}"], "ttl_seconds": 60 }),
    ] {
        let (status, _, _) = send_json(&app, "POST", "/hub/leases", Some(payload)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}
