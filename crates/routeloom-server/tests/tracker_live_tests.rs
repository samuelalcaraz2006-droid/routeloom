use std::collections::BTreeMap;
use std::fs;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use http_body_util::BodyExt;
use routeloom_model::{
    BusinessRule, DaemonEvent, DomainObject, EntityId, Fidelity, ObjectId, RevHash, RuleId,
    RuleSeverity, Surface, SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus,
    TrackerTicketStatus,
};
use routeloom_server::tracker_sync::{
    list_tracker_providers, post_tracker_pull, post_tracker_sync,
};
use routeloom_server::{run_full_ingestion, AppState};
use routeloom_store::RepoStore;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tower::ServiceExt;

/// Serializes process-global environment variable mutations across async tests in this binary.
static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct EnvGuard {
    saved: Vec<(&'static str, Option<String>)>,
}

impl EnvGuard {
    fn set(pairs: &[(&'static str, &str)]) -> Self {
        let mut saved = Vec::with_capacity(pairs.len());
        for (key, value) in pairs {
            saved.push((*key, std::env::var(key).ok()));
            std::env::set_var(key, value);
        }
        Self { saved }
    }

    fn unset(keys: &[&'static str]) -> Self {
        let mut saved = Vec::with_capacity(keys.len());
        for key in keys {
            saved.push((*key, std::env::var(key).ok()));
            std::env::remove_var(key);
        }
        Self { saved }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (key, old) in self.saved.drain(..).rev() {
            match old {
                Some(val) => std::env::set_var(key, val),
                None => std::env::remove_var(key),
            }
        }
    }
}

fn setup_online_repo() -> (TempDir, Arc<AppState>, Router) {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("LiveTrackerTest", "").expect("init");

    let now = Utc::now();
    let hash: RevHash = "00000000".parse().expect("hash");

    let mut obj = DomainObject {
        id: "obj_01j90000000000000000000901"
            .parse::<ObjectId>()
            .unwrap(),
        name: "Invoice".to_owned(),
        description: "Customer invoice".to_owned(),
        table_name: Some("invoices".to_owned()),
        rls_enabled: Some(true),
        created_at: now,
        updated_at: now,
        rev_hash: hash.clone(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    store.save_object(&mut obj).expect("save object");

    let mut surface = Surface {
        id: "surf_01j9srf0000000000000000901"
            .parse::<SurfaceId>()
            .unwrap(),
        title: "Billing".to_owned(),
        summary: "Billing overview".to_owned(),
        kind: SurfaceKind::Page,
        channel: None,
        fidelity: Fidelity::LiveMockup,
        status: SurfaceStatus::Existing,
        archetype: None,
        zone: Some("billing".to_owned()),
        external_entry: false,
        object_refs: vec![obj.id.clone()],
        direct_object_refs: vec![obj.id.clone()],
        replaces_surface_id: None,
        code_binding: None,
        states: SurfaceStates::default(),
        edges: Vec::new(),
        signals: Vec::new(),
        dom_probe_findings: Vec::new(),
        wireframe: None,
        validated_refs: BTreeMap::new(),
        created_at: now,
        updated_at: now,
        rev_hash: hash.clone(),
    };
    store.save_surface(&mut surface).expect("save surface");

    let mut rule = BusinessRule {
        id: "rm_01j9rm00000000000000000901".parse::<RuleId>().unwrap(),
        code: "RM-901".to_owned(),
        title: "Positive invoice amount".to_owned(),
        statement: "Invoice total must always be strictly positive.".to_owned(),
        severity: RuleSeverity::Must,
        object_id: Some(obj.id),
        created_at: now,
        updated_at: now,
        rev_hash: hash,
        surface_ids: vec![surface.id],
        validated_refs: BTreeMap::new(),
    };
    store.save_rule(&mut rule).expect("save rule");

    let data_dir = TempDir::new().expect("data dir");
    let state = Arc::new(
        AppState::new_with_data_dir(
            store,
            4747,
            "test-token".to_owned(),
            false,
            false,
            Some(data_dir.keep()),
        )
        .expect("app state"),
    );

    let router = Router::new()
        .route("/api/tracker/providers", get(list_tracker_providers))
        .route("/api/tracker/sync", post(post_tracker_sync))
        .route("/api/tracker/pull", post(post_tracker_pull))
        .with_state(Arc::clone(&state));

    (dir, state, router)
}

async fn send_json(
    router: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    let req = match body {
        Some(val) => builder.body(Body::from(val.to_string())).unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let resp = router.clone().oneshot(req).await.expect("oneshot");
    let status = resp.status();
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

type LinearLog = Arc<Mutex<Vec<(String, String)>>>;

async fn spawn_linear_mock() -> (SocketAddr, LinearLog) {
    let log: LinearLog = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route(
            "/graphql",
            post(
                |State(log): State<LinearLog>,
                 headers: HeaderMap,
                 Json(body): Json<Value>| async move {
                    let auth = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    let query = body["query"].as_str().unwrap_or("").to_owned();
                    log.lock().unwrap().push((auth, query.clone()));

                    if query.contains("teams(") {
                        return Json(json!({
                            "data": {
                                "teams": {
                                    "nodes": [{ "id": "team_mock_1", "name": "Product" }]
                                }
                            }
                        }));
                    }
                    if query.contains("issueCreate") {
                        let title = body["variables"]["input"]["title"]
                            .as_str()
                            .unwrap_or("Untitled");
                        return Json(json!({
                            "data": {
                                "issueCreate": {
                                    "success": true,
                                    "issue": {
                                        "id": "lin_uuid_42",
                                        "identifier": "ENG-42",
                                        "title": title,
                                        "url": "https://linear.app/acme/issue/ENG-42",
                                        "state": { "type": "unstarted", "name": "Todo" }
                                    }
                                }
                            }
                        }));
                    }
                    if query.contains("issue(id:") {
                        return Json(json!({
                            "data": {
                                "issue": {
                                    "id": "lin_uuid_42",
                                    "identifier": "ENG-42",
                                    "url": "https://linear.app/acme/issue/ENG-42",
                                    "state": { "type": "completed", "name": "Done" }
                                }
                            }
                        }));
                    }
                    Json(json!({ "errors": [{ "message": "unexpected mock query" }] }))
                },
            ),
        )
        .with_state(Arc::clone(&log));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, log)
}

async fn spawn_github_mock() -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let auth_log: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route(
            "/repos/acme/demo/issues",
            post(
                |State(log): State<Arc<Mutex<Vec<String>>>>,
                 headers: HeaderMap,
                 Json(body): Json<Value>| async move {
                    let auth = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    log.lock().unwrap().push(auth);
                    let title = body["title"].as_str().unwrap_or("");
                    Json(json!({
                        "number": 7,
                        "title": title,
                        "html_url": "https://github.com/acme/demo/issues/7",
                        "state": "open",
                        "labels": []
                    }))
                },
            ),
        )
        .route(
            "/repos/acme/demo/issues/{num}",
            get(
                |State(log): State<Arc<Mutex<Vec<String>>>>,
                 Path(num): Path<u64>,
                 headers: HeaderMap| async move {
                    let auth = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    log.lock().unwrap().push(auth);
                    Json(json!({
                        "number": num,
                        "html_url": format!("https://github.com/acme/demo/issues/{num}"),
                        "state": "closed",
                        "state_reason": "completed",
                        "labels": []
                    }))
                },
            ),
        )
        .with_state(Arc::clone(&auth_log));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, auth_log)
}

async fn spawn_jira_mock() -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let auth_log: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route(
            "/rest/api/3/issue",
            post(
                |State(log): State<Arc<Mutex<Vec<String>>>>,
                 headers: HeaderMap,
                 Json(_body): Json<Value>| async move {
                    let auth = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    log.lock().unwrap().push(auth);
                    Json(json!({ "id": "10009", "key": "RL-9" }))
                },
            ),
        )
        .route(
            "/rest/api/3/issue/{key}",
            get(
                |State(log): State<Arc<Mutex<Vec<String>>>>,
                 Path(key): Path<String>,
                 headers: HeaderMap| async move {
                    let auth = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    log.lock().unwrap().push(auth);
                    Json(json!({
                        "key": key,
                        "fields": {
                            "status": {
                                "name": "In Progress",
                                "statusCategory": { "key": "indeterminate" }
                            }
                        }
                    }))
                },
            ),
        )
        .with_state(Arc::clone(&auth_log));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, auth_log)
}

#[tokio::test]
async fn linear_live_push_and_pull_persists_and_updates_links() {
    let _lock = ENV_LOCK.lock().await;
    let (mock_addr, req_log) = spawn_linear_mock().await;
    let mock_url = format!("http://{mock_addr}/graphql");
    let _unset_team = EnvGuard::unset(&["LINEAR_TEAM_ID"]);
    let _env = EnvGuard::set(&[
        ("LINEAR_API_KEY", "lin_api_test_secret"),
        ("ROUTELOOM_LINEAR_API_URL", &mock_url),
    ]);

    let (_dir, state, router) = setup_online_repo();
    let mut rx = state.events_tx.subscribe();

    // Providers endpoint honestly reports Linear live writes available.
    let (status, providers) = send_json(&router, Method::GET, "/api/tracker/providers", None).await;
    assert_eq!(status, StatusCode::OK);
    let linear_info = providers
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "linear")
        .unwrap();
    assert_eq!(linear_info["live_write_available"], true);
    assert_eq!(linear_info["token_configured"], true);

    // Live push creates missing issues and persists TrackerLink in `.routeloom/tracker/links.toml`.
    let (status, push_resp) = send_json(
        &router,
        Method::POST,
        "/api/tracker/sync",
        Some(json!({ "provider": "linear", "dry_run": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(push_resp["live_executed"], true);
    assert_eq!(push_resp["live_refused"], false);
    assert_eq!(push_resp["plan"]["dry_run"], false);
    let created = push_resp["created_links"].as_array().unwrap();
    assert_ne!(created.len(), 0);
    assert_eq!(created[0]["ticket_key"], "ENG-42");
    assert_eq!(created[0]["url"], "https://linear.app/acme/issue/ENG-42");

    let ev = rx.try_recv().expect("GraphUpdated event after push");
    assert!(matches!(ev, DaemonEvent::GraphUpdated { .. }));

    // Confirm raw Authorization header matches Linear API key (no Bearer prefix).
    {
        let recorded = req_log.lock().unwrap();
        assert!(recorded.len() >= 2);
        assert!(recorded
            .iter()
            .all(|(auth, _)| auth == "lin_api_test_secret"));
        assert!(recorded.iter().any(|(_, q)| q.contains("teams(")));
        assert!(recorded.iter().any(|(_, q)| q.contains("issueCreate")));
    }

    // Confirm file persisted on disk.
    let links_path = state
        .store
        .repo_root()
        .join(".routeloom/tracker/links.toml");
    assert!(links_path.is_file());
    let links_content = fs::read_to_string(&links_path).unwrap();
    assert!(links_content.contains("ENG-42"));

    // Live pull queries ticket status and updates it to Done.
    let (status, pull_resp) = send_json(
        &router,
        Method::POST,
        "/api/tracker/pull",
        Some(json!({ "provider": "linear" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pull_resp["live_executed"], true);
    assert_eq!(pull_resp["live_refused"], false);
    assert!(pull_resp["checked_count"].as_u64().unwrap() >= 1);
    assert!(pull_resp["updated_count"].as_u64().unwrap() >= 1);

    let snap = state.store.load_snapshot().unwrap();
    assert!(snap
        .tracker_links
        .links
        .iter()
        .all(|l| l.status == TrackerTicketStatus::Done));
    let ev2 = rx.try_recv().expect("GraphUpdated event after pull");
    assert!(matches!(ev2, DaemonEvent::GraphUpdated { .. }));
}

#[tokio::test]
async fn github_live_push_and_pull_persists_and_closes_issue() {
    let _lock = ENV_LOCK.lock().await;
    let (mock_addr, auth_log) = spawn_github_mock().await;
    let mock_url = format!("http://{mock_addr}");
    let _env = EnvGuard::set(&[
        ("GITHUB_TOKEN", "ghp_mock_token"),
        ("GITHUB_REPOSITORY", "acme/demo"),
        ("ROUTELOOM_GITHUB_API_URL", &mock_url),
    ]);

    let (_dir, state, router) = setup_online_repo();

    let (status, push_resp) = send_json(
        &router,
        Method::POST,
        "/api/tracker/sync",
        Some(json!({ "provider": "github", "dry_run": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(push_resp["live_executed"], true);
    assert_eq!(push_resp["live_refused"], false);
    let created = push_resp["created_links"].as_array().unwrap();
    assert_ne!(created.len(), 0);
    assert_eq!(created[0]["ticket_key"], "#7");
    assert_eq!(created[0]["url"], "https://github.com/acme/demo/issues/7");

    // Live pull transitions GitHub issue #7 to Done (closed + completed).
    let (status, pull_resp) = send_json(
        &router,
        Method::POST,
        "/api/tracker/pull",
        Some(json!({ "provider": "github" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pull_resp["live_executed"], true);
    assert!(pull_resp["checked_count"].as_u64().unwrap() >= 1);
    assert!(pull_resp["updated_count"].as_u64().unwrap() >= 1);

    let snap = state.store.load_snapshot().unwrap();
    assert!(snap
        .tracker_links
        .links
        .iter()
        .all(|l| l.status == TrackerTicketStatus::Done));
    assert!(auth_log
        .lock()
        .unwrap()
        .iter()
        .all(|h| h == "Bearer ghp_mock_token"));
}

#[tokio::test]
async fn jira_live_push_and_pull_updates_status_to_in_progress() {
    let _lock = ENV_LOCK.lock().await;
    let (mock_addr, auth_log) = spawn_jira_mock().await;
    let mock_url = format!("http://{mock_addr}");
    let _env = EnvGuard::set(&[
        ("ROUTELOOM_JIRA_BASE_URL", &mock_url),
        ("JIRA_EMAIL", "ops@example.com"),
        ("JIRA_API_TOKEN", "jira_secret_tok"),
        ("JIRA_PROJECT_KEY", "RL"),
    ]);

    let (_dir, state, router) = setup_online_repo();

    let (status, providers) = send_json(&router, Method::GET, "/api/tracker/providers", None).await;
    assert_eq!(status, StatusCode::OK);
    let jira_info = providers
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "jira")
        .unwrap();
    assert_eq!(jira_info["live_write_available"], true);

    let (status, push_resp) = send_json(
        &router,
        Method::POST,
        "/api/tracker/sync",
        Some(json!({ "provider": "jira", "dry_run": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(push_resp["live_executed"], true);
    let created = push_resp["created_links"].as_array().unwrap();
    assert_ne!(created.len(), 0);
    assert_eq!(created[0]["ticket_key"], "RL-9");

    let (status, pull_resp) = send_json(
        &router,
        Method::POST,
        "/api/tracker/pull",
        Some(json!({ "provider": "jira" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pull_resp["live_executed"], true);
    assert!(pull_resp["updated_count"].as_u64().unwrap() >= 1);

    let snap = state.store.load_snapshot().unwrap();
    assert!(snap
        .tracker_links
        .links
        .iter()
        .all(|l| l.status == TrackerTicketStatus::InProgress));
    assert!(auth_log
        .lock()
        .unwrap()
        .iter()
        .all(|h| h.starts_with("Basic ")));
}

#[test]
fn pure_vite_and_prisma_repo_ingests_surfaces_objects_and_layout_idempotently() {
    let dir = TempDir::new().expect("tempdir");
    let root = dir.path();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("prisma")).unwrap();

    fs::write(
        root.join("src/App.tsx"),
        r#"import { Routes, Route } from "react-router-dom";
export function App() {
  return (
    <Routes>
      <Route path="/" element={<Home />} />
      <Route path="/pricing" element={<Pricing />} />
      <Route path="/dashboard" element={<Dashboard />} />
    </Routes>
  );
}
"#,
    )
    .unwrap();
    fs::write(
        root.join("prisma/schema.prisma"),
        r#"model Workspace {
  id    String @id @default(cuid())
  name  String
  @@map("workspaces")
}

model Invoice {
  id     String @id @default(cuid())
  total  Int
  status String
}
"#,
    )
    .unwrap();

    let store = RepoStore::new(root);
    store.init("VitePrismaApp", "").unwrap();
    let snap1 = store.load_snapshot().unwrap();

    let (next_scan, _diff, _sql_scan, summary1) =
        run_full_ingestion(&store, &snap1, true).expect("ingest 1");
    assert_eq!(next_scan.surfaces.len(), 0);
    let s1 = summary1.unwrap();
    assert_eq!(s1.surfaces_created, 3);
    assert_eq!(s1.objects_created, 2);
    assert_eq!(s1.layout_placed, 3);

    let snap2 = store.load_snapshot().unwrap();
    let routes: Vec<&str> = snap2
        .surfaces
        .values()
        .filter_map(|s| s.code_binding.as_ref().map(|b| b.route_pattern.as_str()))
        .collect();
    assert!(routes.contains(&"/"));
    assert!(routes.contains(&"/pricing"));
    assert!(routes.contains(&"/dashboard"));

    let obj_names: Vec<&str> = snap2.objects.values().map(|o| o.name.as_str()).collect();
    assert!(obj_names.contains(&"Workspace"));
    assert!(obj_names.contains(&"Invoice"));
    let ws = snap2
        .objects
        .values()
        .find(|o| o.name == "Workspace")
        .unwrap();
    assert_eq!(ws.table_name.as_deref(), Some("workspaces"));
    assert!(ws.fields.iter().any(|f| f.name == "name"));

    // Every discovered surface is placed in canvas/layout.toml.
    assert_eq!(snap2.layout.nodes.len(), 3);
    for surface in snap2.surfaces.values() {
        assert!(snap2
            .layout
            .nodes
            .contains_key(&EntityId::from(surface.id.clone())));
    }

    // Re-running ingestion is completely idempotent.
    let (_scan2, _diff2, _sql2, summary2) =
        run_full_ingestion(&store, &snap2, true).expect("ingest 2");
    let s2 = summary2.unwrap();
    assert_eq!(s2.surfaces_created, 0);
    assert_eq!(s2.objects_created, 0);
    assert_eq!(s2.layout_placed, 0);
}
