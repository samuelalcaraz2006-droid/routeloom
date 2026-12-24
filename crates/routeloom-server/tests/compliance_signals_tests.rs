use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use chrono::{TimeZone, Utc};
use http_body_util::BodyExt;
use routeloom_model::{
    BindingConfidence, BindingOrigin, BusinessRule, CodeBinding, DaemonEvent, DomainObject,
    Fidelity, ObjectField, ObjectId, PersonaId, RelativePath, RevHash, RuleId, RuleSeverity,
    Scenario, ScenarioId, ScenarioStep, Surface, SurfaceId, SurfaceKind, SurfaceStateKey,
    SurfaceStates, SurfaceStatus,
};
use routeloom_server::{build_router, AppState, TOKEN_HEADER};
use routeloom_store::RepoStore;
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

fn ts() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 24, 12, 0, 0)
        .single()
        .expect("timestamp")
}

fn setup_repo() -> (TempDir, Arc<AppState>, axum::Router) {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store
        .init("phase6b-demo", "Compliance & signals")
        .expect("init");
    let state = Arc::new(
        AppState::new(store, 4747, "deadbeef-token".to_owned(), true, true).expect("state"),
    );
    let router = build_router(Arc::clone(&state));
    (dir, state, router)
}

fn authed_req(method: Method, uri: &str, body: Option<Value>) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(TOKEN_HEADER, "deadbeef-token")
        .header("host", "127.0.0.1:4747");
    if let Some(payload) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .expect("req")
    } else {
        builder.body(Body::empty()).expect("req")
    }
}

async fn send(router: &axum::Router, req: Request<Body>) -> (StatusCode, Value) {
    let resp = router.clone().oneshot(req).await.expect("response");
    let status = resp.status();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

#[tokio::test]
async fn compliance_endpoint_reports_pii_and_audit_trail() {
    let (_dir, state, router) = setup_repo();

    let mut obj = DomainObject {
        id: "obj_01j00000000000000000000010"
            .parse::<ObjectId>()
            .expect("obj id"),
        name: "Lead".to_owned(),
        description: "Incoming sales lead".to_owned(),
        table_name: Some("leads".to_owned()),
        rls_enabled: Some(false),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse::<RevHash>().expect("hash"),
        endpoints: Vec::new(),
        fields: vec![
            ObjectField {
                name: "email".to_owned(),
                field_type: "text".to_owned(),
                required: true,
                notes: String::new(),
            },
            ObjectField {
                name: "siret".to_owned(),
                field_type: "text".to_owned(),
                required: false,
                notes: String::new(),
            },
            ObjectField {
                name: "stage".to_owned(),
                field_type: "text".to_owned(),
                required: true,
                notes: String::new(),
            },
        ],
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    state.store.save_object(&mut obj).expect("save object");
    state.reload_graph().expect("reload");

    let (status, body) = send(&router, authed_req(Method::GET, "/api/compliance", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["project_name"], "phase6b-demo");
    assert_eq!(body["total_objects"], 1);
    assert_eq!(body["rls_coverage_pct"], 0);
    assert_eq!(body["pii_without_rls_count"], 2);
    assert_eq!(body["pii_fields"].as_array().expect("pii array").len(), 2);
    let md = body["audit_trail_markdown"].as_str().expect("markdown");
    assert!(md.contains("# Compliance & Audit Trail — phase6b-demo"));
    assert!(md.contains("`email`"));
    assert!(md.contains("`siret`"));
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn signals_ingest_matches_upserts_and_emits_graph_updated() {
    let (_dir, state, router) = setup_repo();

    let surf_id = "surf_01j00000000000000000000020"
        .parse::<SurfaceId>()
        .expect("surf id");
    let mut surface = Surface {
        id: surf_id.clone(),
        title: "Invoices".to_owned(),
        summary: "Billing dashboard".to_owned(),
        kind: SurfaceKind::Page,
        channel: None,
        fidelity: Fidelity::LiveMockup,
        status: SurfaceStatus::Existing,
        archetype: None,
        zone: Some("billing".to_owned()),
        external_entry: false,
        object_refs: Vec::new(),
        direct_object_refs: Vec::new(),
        replaces_surface_id: None,
        code_binding: Some(CodeBinding {
            route_pattern: "/billing/invoices".to_owned(),
            entry_file: RelativePath::try_from("app/billing/invoices/page.tsx".to_owned())
                .expect("path"),
            fingerprint: "abc123".to_owned(),
            origin: BindingOrigin::Manual,
            confidence: BindingConfidence::Exact,
        }),
        states: SurfaceStates::default(),
        edges: Vec::new(),
        signals: Vec::new(),
        dom_probe_findings: Vec::new(),
        wireframe: None,
        validated_refs: BTreeMap::new(),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse::<RevHash>().expect("hash"),
    };
    state
        .store
        .save_surface(&mut surface)
        .expect("save surface");

    let mut rule = BusinessRule {
        id: "rm_01j00000000000000000000020"
            .parse::<RuleId>()
            .expect("rule id"),
        code: "RM-INV-1".to_owned(),
        title: "Invoice immutable".to_owned(),
        statement: "Issued invoices cannot be edited.".to_owned(),
        severity: RuleSeverity::Must,
        object_id: None,
        surface_ids: vec![surf_id.clone()],
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse::<RevHash>().expect("hash"),
        validated_refs: BTreeMap::new(),
    };
    state.store.save_rule(&mut rule).expect("save rule");

    let mut scenario = Scenario {
        id: "scen_01j00000000000000000000020"
            .parse::<ScenarioId>()
            .expect("scen id"),
        code: "SCN-PAY".to_owned(),
        title: "Pay invoice".to_owned(),
        goal: "Complete payment".to_owned(),
        persona_id: Some(PersonaId::generate()),
        steps: vec![ScenarioStep {
            surface_id: surf_id.clone(),
            state: SurfaceStateKey::Normal,
            action: "Open invoices".to_owned(),
            expected_outcome: "Invoice list visible".to_owned(),
            friction_note: None,
        }],
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse::<RevHash>().expect("hash"),
        validated_refs: BTreeMap::new(),
    };
    state
        .store
        .save_scenario(&mut scenario)
        .expect("save scenario");
    state.reload_graph().expect("reload");

    let mut rx = state.events_tx.subscribe();

    // Reject unknown source cleanly
    let (bad_status, _) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/signals/ingest",
            Some(json!({ "source": "unknown", "items": [] })),
        ),
    )
    .await;
    assert_eq!(bad_status, StatusCode::BAD_REQUEST);

    let payload = json!({
        "source": "sentry",
        "items": [
            {
                "route_pattern": "/billing/invoices/",
                "severity": "error",
                "summary": "Timeout loading PDF",
                "count": 12,
                "cost_cents": 4500
            },
            {
                "rule_code": "RM-INV-1",
                "severity": "warning",
                "summary": "Edit blocked by rule",
                "count": 3
            },
            {
                "scenario_code": "SCN-PAY",
                "severity": "info",
                "summary": "Slow checkout step",
                "count": 5
            },
            {
                "route_pattern": "/does-not-exist",
                "severity": "warning",
                "summary": "Orphan event",
                "count": 1
            }
        ]
    });

    let (status, resp) = send(
        &router,
        authed_req(Method::POST, "/api/signals/ingest", Some(payload.clone())),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resp["updated_surfaces"], 1);
    assert_eq!(resp["unmatched_count"], 1);
    assert_eq!(resp["signals_ingested"], 3);

    let event = rx.try_recv().expect("GraphUpdated event");
    assert!(matches!(event, DaemonEvent::GraphUpdated { .. }));

    // Re-ingest with updated count — should upsert, not duplicate
    let updated_payload = json!({
        "source": "sentry",
        "items": [
            {
                "route_pattern": "/billing/invoices",
                "severity": "critical",
                "summary": "Timeout loading PDF",
                "count": 42,
                "cost_cents": 9000
            }
        ]
    });
    let (status2, _) = send(
        &router,
        authed_req(Method::POST, "/api/signals/ingest", Some(updated_payload)),
    )
    .await;
    assert_eq!(status2, StatusCode::OK);

    let guard = state.graph.read().expect("read graph");
    let updated_surface = guard.surface(&surf_id).expect("surface present");
    assert_eq!(updated_surface.signals.len(), 3);
    let pdf_sig = updated_surface
        .signals
        .iter()
        .find(|s| s.summary.contains("Timeout loading PDF"))
        .expect("pdf signal");
    assert_eq!(pdf_sig.count, 42);
    assert_eq!(pdf_sig.severity, "critical");
    assert!(pdf_sig.summary.contains("[cost: 9000¢]"));
}

#[tokio::test]
async fn loom_packs_list_and_apply_endpoints_work_idempotently() {
    let (_dir, state, router) = setup_repo();
    let mut rx = state.events_tx.subscribe();

    let (list_status, packs) =
        send(&router, authed_req(Method::GET, "/api/loom-packs", None)).await;
    assert_eq!(list_status, StatusCode::OK);
    let arr = packs.as_array().expect("packs array");
    assert!(arr.iter().any(|p| p["id"] == "rgpd"));
    assert!(arr.iter().any(|p| p["id"] == "saas-b2b"));

    let (missing_status, _) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/loom-packs/apply",
            Some(json!({ "pack_id": "nonexistent-pack" })),
        ),
    )
    .await;
    assert_eq!(missing_status, StatusCode::NOT_FOUND);

    let (apply_status, res1) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/loom-packs/apply",
            Some(json!({ "pack_id": "rgpd" })),
        ),
    )
    .await;
    assert_eq!(apply_status, StatusCode::OK);
    assert_eq!(res1["pack_id"], "rgpd");
    let created_decisions = res1["decisions_created"]
        .as_u64()
        .expect("decisions_created");
    assert!(created_decisions > 0);
    assert!(matches!(
        rx.try_recv(),
        Ok(DaemonEvent::GraphUpdated { .. })
    ));

    // Applying again should be idempotent (0 newly created, skipped > 0)
    let (apply_status2, res2) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/loom-packs/apply",
            Some(json!({ "pack_id": "rgpd" })),
        ),
    )
    .await;
    assert_eq!(apply_status2, StatusCode::OK);
    assert_eq!(res2["decisions_created"], 0);
    assert!(res2["skipped_existing"].as_u64().expect("skipped") > 0);
}
