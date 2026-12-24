use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Utc;
use http_body_util::BodyExt;
use routeloom_model::{
    BindingConfidence, BindingOrigin, CodeBinding, DomainObject, Fidelity, ObjectField, ObjectId,
    RevHash, Surface, SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus,
};
use routeloom_server::{build_router, AppState, TOKEN_HEADER};
use routeloom_store::RepoStore;
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

fn build_test_app() -> (TempDir, TempDir, Arc<AppState>, SurfaceId) {
    let repo = TempDir::new().expect("repo dir");
    let data = TempDir::new().expect("data dir");
    let store = RepoStore::new(repo.path());
    store.init("ext-audit-demo", "test").expect("init repo");

    let now = Utc::now();
    let rev: RevHash = "00000000".parse().expect("rev");
    let obj_id: ObjectId = "obj_01j00000000000000000000010".parse().expect("obj id");
    let surf_id: SurfaceId = "surf_01j00000000000000000000010".parse().expect("surf id");

    let mut obj = DomainObject {
        id: obj_id.clone(),
        name: "Quote".to_owned(),
        description: String::new(),
        table_name: Some("quotes".to_owned()),
        rls_enabled: Some(true),
        created_at: now,
        updated_at: now,
        rev_hash: rev.clone(),
        endpoints: Vec::new(),
        fields: vec![ObjectField {
            name: "id".to_owned(),
            field_type: "uuid".to_owned(),
            required: true,
            notes: String::new(),
        }],
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: std::collections::BTreeMap::new(),
        validated_refs: std::collections::BTreeMap::new(),
        lifecycle: None,
    };
    store.save_object(&mut obj).expect("save obj");

    let mut surface = Surface {
        id: surf_id.clone(),
        title: "Devis".to_owned(),
        summary: "Création de devis".to_owned(),
        kind: SurfaceKind::Page,
        channel: None,
        fidelity: Fidelity::Intention,
        status: SurfaceStatus::Existing,
        archetype: None,
        zone: Some("sales".to_owned()),
        external_entry: false,
        object_refs: vec![obj_id.clone()],
        direct_object_refs: vec![obj_id],
        replaces_surface_id: None,
        code_binding: Some(CodeBinding {
            route_pattern: "/devis".to_owned(),
            entry_file: "apps/web/src/app/(dashboard)/devis/page.tsx"
                .parse()
                .expect("rel"),
            fingerprint: "abc".to_owned(),
            origin: BindingOrigin::ScannerNextjs,
            confidence: BindingConfidence::Exact,
        }),
        states: SurfaceStates::default(),
        edges: Vec::new(),
        signals: Vec::new(),
        dom_probe_findings: Vec::new(),
        wireframe: None,
        validated_refs: std::collections::BTreeMap::new(),
        created_at: now,
        updated_at: now,
        rev_hash: rev,
    };
    store.save_surface(&mut surface).expect("save surface");

    let state = Arc::new(
        AppState::new_with_data_dir(
            store,
            4799,
            "tok_test_external".to_owned(),
            true,
            true,
            Some(data.path().to_path_buf()),
        )
        .expect("app state"),
    );

    (repo, data, state, surf_id)
}

async fn send_json(
    app: axum::Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "127.0.0.1:4799")
        .header(TOKEN_HEADER, "tok_test_external");
    let req = if let Some(b) = body {
        builder
            .header("content-type", "application/json")
            .body(Body::from(b.to_string()))
            .expect("req")
    } else {
        builder.body(Body::empty()).expect("req")
    };
    let resp = app.oneshot(req).await.expect("response");
    let status = resp.status();
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

#[tokio::test]
async fn external_audit_import_correlates_audit_contract_and_clears() {
    let (_repo, _data, state, surf_id) = build_test_app();
    let app = build_router(state);

    let (status, tools) = send_json(app.clone(), "GET", "/api/tools", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tools["tools"].as_array().expect("tools").len(), 8);
    assert_eq!(tools["stored_findings_count"], 0);

    let sarif = json!({
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": { "name": "Semgrep" } },
            "results": [{
                "ruleId": "ts.security.raw-html",
                "level": "error",
                "message": { "text": "Dangerous innerHTML usage" },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": "apps/web/src/app/(dashboard)/devis/components/Preview.tsx" },
                        "region": { "startLine": 19 }
                    }
                }]
            }]
        }]
    });

    let (status, imported) = send_json(
        app.clone(),
        "POST",
        "/api/audit/import",
        Some(json!({
            "format": "sarif",
            "payload": sarif.to_string(),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(imported["imported_count"], 1);
    assert_eq!(imported["total_stored"], 1);
    assert_eq!(
        imported["findings"][0]["surface_ids"][0].as_str(),
        Some(surf_id.as_str())
    );
    assert_eq!(imported["findings"][0]["zones"][0].as_str(), Some("sales"));

    let (status, audit) = send_json(app.clone(), "GET", "/api/audit", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(audit["external_findings"].as_array().expect("ext").len(), 1);
    assert_eq!(audit["external_tools_used"][0], "semgrep");
    assert!(audit["markdown_brief"]
        .as_str()
        .expect("md")
        .contains("Moteurs Open Source Fédérés"));

    let (status, contract) = send_json(
        app.clone(),
        "GET",
        &format!("/api/surfaces/{surf_id}/page-contract"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(contract["markdown"]
        .as_str()
        .expect("contract md")
        .contains("Constats d'outils open source fédérés"));

    let (status, ratchet) = send_json(app.clone(), "GET", "/api/ratchet?base=HEAD", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ratchet["passed"], false);

    let (status, cleared) =
        send_json(app, "DELETE", "/api/audit/external?tool=semgrep", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cleared["remaining"], 0);
}

#[test]
fn external_tool_runner_rejects_non_loopback_lighthouse_url() {
    let (_repo, _data, state, _surf_id) = build_test_app();
    let graph = state.graph.read().expect("graph");
    let res = routeloom_server::run_external_tool(
        "lighthouse",
        state.store.repo_root(),
        Some("https://example.com/"),
        &graph,
    );
    // Either lighthouse is not installed (Ok(ran:false)) or SSRF is rejected (Err).
    match res {
        Err(err) => {
            assert!(err.to_string().contains("loopback") || err.to_string().contains("scheme"));
        }
        Ok((outcome, _)) => assert!(!outcome.ran),
    }
}
