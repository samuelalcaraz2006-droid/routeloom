use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use http_body_util::BodyExt;
use routeloom_model::{
    BindingConfidence, BindingOrigin, BusinessRule, CodeBinding, Fidelity, RevHash, RuleSeverity,
    Surface, SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus,
};
use routeloom_server::{build_router, AppState, TOKEN_HEADER};
use routeloom_store::RepoStore;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tower::ServiceExt;

fn build_test_app(offline: bool) -> (TempDir, TempDir, Arc<AppState>, SurfaceId) {
    let repo = TempDir::new().expect("repo");
    let data = TempDir::new().expect("data");
    let store = RepoStore::new(repo.path());
    store.init("ci-connectors-demo", "test").expect("init");
    std::fs::write(repo.path().join("package.json"), "{}\n").expect("pkg");
    std::fs::write(
        repo.path().join("pnpm-lock.yaml"),
        "lockfileVersion: '9.0'\n",
    )
    .expect("lock");

    let now = Utc::now();
    let rev: RevHash = "00000000".parse().expect("rev");
    let surf_id: SurfaceId = "surf_01j00000000000000000000050".parse().expect("surf id");

    let mut surface = Surface {
        id: surf_id.clone(),
        title: "Factures".to_owned(),
        summary: "Liste des factures".to_owned(),
        kind: SurfaceKind::Page,
        channel: None,
        fidelity: Fidelity::Intention,
        status: SurfaceStatus::Existing,
        archetype: None,
        zone: Some("billing".to_owned()),
        external_entry: false,
        object_refs: Vec::new(),
        direct_object_refs: Vec::new(),
        replaces_surface_id: None,
        code_binding: Some(CodeBinding {
            route_pattern: "/factures".to_owned(),
            entry_file: "apps/web/src/app/factures/page.tsx".parse().expect("rel"),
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
        rev_hash: rev.clone(),
    };
    store.save_surface(&mut surface).expect("save surf");

    let mut rule = BusinessRule {
        id: "rm_01j00000000000000000000050".parse().expect("rm id"),
        code: "RM-042".to_owned(),
        title: "Export PDF".to_owned(),
        statement: "Export autorisé pour le tenant".to_owned(),
        severity: RuleSeverity::Must,
        object_id: None,
        surface_ids: vec![surf_id.clone()],
        created_at: now,
        updated_at: now,
        rev_hash: rev,
        validated_refs: std::collections::BTreeMap::new(),
    };
    store.save_rule(&mut rule).expect("save rule");

    let state = Arc::new(
        AppState::new_with_data_dir(
            store,
            4798,
            "tok_ci_connectors".to_owned(),
            offline,
            true,
            Some(data.path().to_path_buf()),
        )
        .expect("state"),
    );
    (repo, data, state, surf_id)
}

async fn send_json(
    app: Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("host", "127.0.0.1:4798")
        .header(TOKEN_HEADER, "tok_ci_connectors");
    let req = if let Some(b) = body {
        builder
            .header("content-type", "application/json")
            .body(Body::from(b.to_string()))
            .expect("req")
    } else {
        builder.body(Body::empty()).expect("req")
    };
    let resp = app.oneshot(req).await.expect("resp");
    let status = resp.status();
    let bytes = resp.into_body().collect().await.expect("bytes").to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn playwright_json_and_junit_import_correlate_signals_and_audit() {
    let (_repo, _data, state, surf_id) = build_test_app(true);
    let app = build_router(state);

    let pw_json = json!({
        "suites": [{
            "title": "billing.spec.ts",
            "specs": [{
                "title": "@RM-042 export PDF fails on /factures",
                "tests": [{
                    "status": "unexpected",
                    "results": [{
                        "status": "failed",
                        "duration": 500,
                        "error": { "message": "Expected 200 got 500" }
                    }]
                }]
            }]
        }]
    });

    let (status, res) = send_json(
        app.clone(),
        "POST",
        "/api/signals/playwright",
        Some(json!({ "format": "json", "payload": pw_json.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(res["failed"], 1);
    assert_eq!(res["updated_surfaces"], 1);
    assert_eq!(res["surface_ids"][0], surf_id.as_str());
    assert_eq!(res["external_findings_added"], 1);

    let junit = r#"<testsuites><testsuite name="ci"><testcase name="loads /factures" time="0.2"><failure message="boom"/></testcase></testsuite></testsuites>"#;
    let (status, jres) = send_json(
        app.clone(),
        "POST",
        "/api/signals/playwright",
        Some(json!({ "format": "junit", "payload": junit })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(jres["runner"], "junit");
    assert_eq!(jres["failed"], 1);
    assert_eq!(jres["updated_surfaces"], 1);

    let (status, overview) = send_json(app, "GET", "/api/integrations/overview", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        overview["ci_and_prod"]["ci_signals_count"]
            .as_u64()
            .unwrap()
            >= 2
    );
    assert_eq!(overview["mcp"]["readonly_tools_count"], 15);
    assert_eq!(overview["mcp"]["propose_tools_count"], 16);
}

#[tokio::test]
async fn sentry_pull_mock_server_and_ci_init_roundtrip() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let mock = Router::new().route(
        "/api/0/projects/{org}/{project}/issues/",
        get(|| async {
            Json(json!([{
                "title": "TypeError on invoice load",
                "culprit": "GET /factures",
                "level": "error",
                "count": "12"
            }]))
        }),
    );
    let server_task = tokio::spawn(async move {
        let _ = axum::serve(listener, mock).await;
    });

    let env_name = "ROUTELOOM_TEST_SENTRY_TOKEN";
    std::env::set_var(env_name, "mock-sentry-read-token");

    // Offline daemon refuses live Sentry pull.
    let (_r_off, _d_off, state_off, _) = build_test_app(true);
    let app_off = build_router(state_off);
    let (status, _) = send_json(
        app_off,
        "POST",
        "/api/signals/sentry-pull",
        Some(json!({
            "org": "acme",
            "project": "web",
            "base_url": format!("http://{addr}"),
            "token_env": env_name,
            "dry_run": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Online daemon pulls in dry_run then applies.
    let (repo, _data, state, _surf_id) = build_test_app(false);
    let app = build_router(state);

    let (status, dry) = send_json(
        app.clone(),
        "POST",
        "/api/signals/sentry-pull",
        Some(json!({
            "org": "acme",
            "project": "web",
            "base_url": format!("http://{addr}"),
            "token_env": env_name,
            "dry_run": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["issues_fetched"], 1);
    assert_eq!(dry["signals_ingested"], 0);

    let (status, applied) = send_json(
        app.clone(),
        "POST",
        "/api/signals/sentry-pull",
        Some(json!({
            "org": "acme",
            "project": "web",
            "base_url": format!("http://{addr}"),
            "token_env": env_name,
            "dry_run": false
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(applied["dry_run"], false);
    assert_eq!(applied["updated_surfaces"], 1);

    // CI preview + apply + idempotency.
    let (status, preview) = send_json(app.clone(), "GET", "/api/ci/preview", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(preview["workflow_exists"], false);
    let wf = preview["workflow_content"].as_str().expect("wf");
    assert!(wf.contains("oxlint.sarif"));
    assert!(wf.contains("  pull_request:\n    branches: [main, staging]"));
    assert!(wf.contains("      - uses: actions/checkout@v4"));
    assert!(wf.contains("${{ github.base_ref }}"));
    assert!(wf.contains("releases/download/v8.30.1/gitleaks_8.30.1_linux_x64.tar.gz"));

    let (status, first_apply) = send_json(
        app.clone(),
        "POST",
        "/api/ci/apply",
        Some(json!({ "owners": "@acme/product" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first_apply["workflow_written"], true);
    assert_eq!(first_apply["codeowners_written"], true);
    assert!(repo.path().join(".github/CODEOWNERS").is_file());

    let (status, second_apply) = send_json(app, "POST", "/api/ci/apply", Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second_apply["workflow_written"], false);
    assert_eq!(second_apply["codeowners_written"], false);

    std::env::remove_var(env_name);
    server_task.abort();
}
