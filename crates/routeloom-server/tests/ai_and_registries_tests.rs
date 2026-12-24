use std::collections::BTreeMap;
use std::fs;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use http_body_util::BodyExt;
use routeloom_model::{
    Fidelity, RevHash, Surface, SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus,
};
use routeloom_ports::{AiProviderPort, AiRequest};
use routeloom_server::{
    build_router, fetch_live_registries_from_url, scan_installed_packages, AnthropicConfig,
    AnthropicProvider, AppState, CliRunnerConfig, CliRunnerProvider, OpenAiCompatibleConfig,
    OpenAiCompatibleProvider, TOKEN_HEADER,
};
use routeloom_store::RepoStore;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower::ServiceExt;

#[derive(Default)]
struct CapturedRequest {
    auth_header: Option<String>,
    api_key_header: Option<String>,
    anthropic_version: Option<String>,
    body: Option<Value>,
}

#[allow(clippy::too_many_lines)]
async fn spawn_mock_ai_server() -> (SocketAddr, Arc<Mutex<Vec<CapturedRequest>>>) {
    let captured: Arc<Mutex<Vec<CapturedRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let state_for_openai = Arc::clone(&captured);
    let state_for_anthropic = Arc::clone(&captured);

    let app = Router::new()
        .route(
            "/v1/chat/completions",
            post(
                move |State(log): State<Arc<Mutex<Vec<CapturedRequest>>>>,
                      headers: HeaderMap,
                      Json(body): Json<Value>| async move {
                    let prompt = body["messages"][1]["content"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned();
                    let system = body["messages"][0]["content"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned();
                    log.lock().expect("lock").push(CapturedRequest {
                        auth_header: headers
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .map(ToOwned::to_owned),
                        api_key_header: None,
                        anthropic_version: None,
                        body: Some(body),
                    });

                    let reply = if system.contains("connectivity probe") {
                        "OK".to_owned()
                    } else if system.contains("critique questions") {
                        json!([
                            {
                                "id": "ai-q1",
                                "category": "hierarchy",
                                "question": "Does the primary action on this screen stay unmistakable on mobile?",
                                "context": format!("Derived from prompt length {}", prompt.len())
                            },
                            {
                                "id": "ai-q2",
                                "category": "error-state",
                                "question": "What happens when the backend returns a timeout?",
                                "context": "Mock OpenAI grill response"
                            }
                        ])
                        .to_string()
                    } else if system.contains("maieutic art direction") {
                        json!({
                            "rebound_explanation": "AI pivoted away from rejected cues with four sharp poles.",
                            "directions": [
                                {
                                    "id": "ai-d1",
                                    "name": "Copper Ledger",
                                    "tagline": "Warm tactile editorial",
                                    "rationale": "Explicitly avoids blue corporate SaaS.",
                                    "palette": { "bg": "#FBF7F0", "surface": "#FFFFFF", "ink": "#1C1712", "muted": "#6E6254", "accent": "#B4532A", "border": "#E4D8C7" },
                                    "typography": { "display": "Instrument Serif", "body": "Source Sans 3", "mono": "JetBrains Mono", "scale": "1.333" },
                                    "layout": "Editorial split column",
                                    "motion": { "style": "tactile-snap", "duration_ms_min": 120, "duration_ms_max": 200, "easing": "cubic-bezier(0.2,0.8,0.2,1)", "reduced_motion_fallback": true },
                                    "expressiveness": "tactile_fast",
                                    "contrasts_with": ["blue corporate"]
                                },
                                {
                                    "id": "ai-d2",
                                    "name": "Pine Terminal",
                                    "tagline": "Grounded botanical focus",
                                    "rationale": "High readability operational UI.",
                                    "palette": { "bg": "#101614", "surface": "#16201C", "ink": "#ECF3EF", "muted": "#8FA69B", "accent": "#34D399", "border": "#26362F" },
                                    "typography": { "display": "Space Grotesk", "body": "Inter", "mono": "JetBrains Mono", "scale": "1.200" },
                                    "layout": "Compact command rail",
                                    "motion": { "style": "surgical-instant", "duration_ms_min": 70, "duration_ms_max": 130, "easing": "cubic-bezier(0.4,0,0.2,1)", "reduced_motion_fallback": true },
                                    "expressiveness": "surgical",
                                    "contrasts_with": ["blue corporate"]
                                },
                                {
                                    "id": "ai-d3",
                                    "name": "Chalk Broadsheet",
                                    "tagline": "Quiet hairline structure",
                                    "rationale": "Breathing room over chrome.",
                                    "palette": { "bg": "#F7F6F2", "surface": "#FFFFFF", "ink": "#181816", "muted": "#5E5D57", "accent": "#7C2D12", "border": "#DEDCD4" },
                                    "typography": { "display": "Fraunces", "body": "DM Sans", "mono": "IBM Plex Mono", "scale": "1.414" },
                                    "layout": "Broadsheet grid",
                                    "motion": { "style": "tactile-snap", "duration_ms_min": 140, "duration_ms_max": 220, "easing": "cubic-bezier(0.22,1,0.36,1)", "reduced_motion_fallback": true },
                                    "expressiveness": "tactile_fast",
                                    "contrasts_with": ["blue corporate"]
                                },
                                {
                                    "id": "ai-d4",
                                    "name": "Amber Poster",
                                    "tagline": "Bold showcase contrast",
                                    "rationale": "Maximum visual conviction.",
                                    "palette": { "bg": "#1A1410", "surface": "#251C16", "ink": "#FAF3EB", "muted": "#B8A594", "accent": "#F59E0B", "border": "#3A2D24" },
                                    "typography": { "display": "Bricolage Grotesque", "body": "Plus Jakarta Sans", "mono": "Geist Mono", "scale": "1.333" },
                                    "layout": "Hero poster + proof rail",
                                    "motion": { "style": "choreographed-spring", "duration_ms_min": 180, "duration_ms_max": 320, "easing": "cubic-bezier(0.22,1,0.36,1)", "reduced_motion_fallback": true },
                                    "expressiveness": "expressive",
                                    "contrasts_with": ["blue corporate"]
                                }
                            ]
                        })
                        .to_string()
                    } else {
                        format!("echo:{prompt}")
                    };

                    Json(json!({
                        "choices": [{
                            "message": { "role": "assistant", "content": reply }
                        }]
                    }))
                },
            )
            .with_state(state_for_openai),
        )
        .route(
            "/v1/messages",
            post(
                move |State(log): State<Arc<Mutex<Vec<CapturedRequest>>>>,
                      headers: HeaderMap,
                      Json(body): Json<Value>| async move {
                    let prompt = body["messages"][0]["content"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned();
                    log.lock().expect("lock").push(CapturedRequest {
                        auth_header: None,
                        api_key_header: headers
                            .get("x-api-key")
                            .and_then(|v| v.to_str().ok())
                            .map(ToOwned::to_owned),
                        anthropic_version: headers
                            .get("anthropic-version")
                            .and_then(|v| v.to_str().ok())
                            .map(ToOwned::to_owned),
                        body: Some(body),
                    });

                    Json(json!({
                        "content": [
                            { "type": "text", "text": format!("anthropic-ok:{prompt}") }
                        ]
                    }))
                },
            )
            .with_state(state_for_anthropic),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("mock server");
    });
    (addr, captured)
}

fn setup_repo_with_flags(
    offline: bool,
    no_ai: bool,
) -> (tempfile::TempDir, tempfile::TempDir, Arc<AppState>, Router) {
    let dir = tempfile::tempdir().expect("tempdir");
    let data_dir = tempfile::tempdir().expect("data tempdir");
    let store = RepoStore::new(dir.path());
    store
        .init("Test Project", "test-project")
        .expect("init repo");
    let surface_id: SurfaceId = "surf_01j9srf0000000000000000901".parse().expect("id");
    let mut surface = Surface {
        id: surface_id,
        title: "Devis Cockpit".to_owned(),
        summary: "Prepare and send a quote fast".to_owned(),
        kind: SurfaceKind::Page,
        channel: None,
        fidelity: Fidelity::Wireframe,
        status: SurfaceStatus::Existing,
        archetype: None,
        zone: Some("sales".to_owned()),
        external_entry: false,
        object_refs: Vec::new(),
        direct_object_refs: Vec::new(),
        replaces_surface_id: None,
        code_binding: None,
        states: SurfaceStates::default(),
        edges: Vec::new(),
        signals: Vec::new(),
        dom_probe_findings: Vec::new(),
        wireframe: None,
        validated_refs: BTreeMap::new(),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        rev_hash: "00000000".parse::<RevHash>().expect("hash"),
    };
    surface.refresh_rev_hash().expect("refresh");
    store.save_surface(&mut surface).expect("save surface");

    let state = Arc::new(
        AppState::new_with_data_dir(
            store,
            4747,
            "test-token-123456".to_owned(),
            offline,
            no_ai,
            Some(data_dir.path().to_path_buf()),
        )
        .expect("state"),
    );
    let router = build_router(Arc::clone(&state));
    (dir, data_dir, state, router)
}

fn authed_req(method: Method, uri: &str, body: Option<Value>) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(TOKEN_HEADER, "test-token-123456")
        .header("host", "127.0.0.1:4747");
    match body {
        Some(v) => builder
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .expect("req"),
        None => builder.body(Body::empty()).expect("req"),
    }
}

async fn send(router: &Router, req: Request<Body>) -> (StatusCode, Value) {
    let resp = router.clone().oneshot(req).await.expect("oneshot");
    let status = resp.status();
    let bytes = resp.into_body().collect().await.expect("body").to_bytes();
    let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn openai_and_anthropic_providers_send_real_http_requests() {
    let (addr, log) = spawn_mock_ai_server().await;
    let openai_env = "ROUTELOOM_TEST_OPENAI_KEY_HTTP";
    let anth_env = "ROUTELOOM_TEST_ANTHROPIC_KEY_HTTP";
    std::env::set_var(openai_env, "mock-openai-secret");
    std::env::set_var(anth_env, "mock-anth-secret");

    let req = AiRequest {
        system: "Test system".to_owned(),
        prompt: "hello-wire".to_owned(),
        max_tokens: 64,
    };

    // 1. OpenAI-compatible async + sync trait call
    let openai = OpenAiCompatibleProvider::new(
        OpenAiCompatibleConfig {
            base_url: format!("http://{addr}/v1"),
            model: "gpt-4o-mini".to_owned(),
            api_key_env: Some(openai_env.to_owned()),
        },
        false,
        false,
    )
    .expect("openai provider")
    .with_timeout(Duration::from_secs(5));

    let resp_async = openai.complete_async(&req).await.expect("openai async ok");
    assert_eq!(resp_async.provider, "openai-compatible");
    assert_eq!(resp_async.text, "echo:hello-wire");

    let openai_blocking = openai.complete(&req).expect("openai sync trait ok");
    assert_eq!(openai_blocking.text, "echo:hello-wire");

    // 2. Anthropic async + sync trait call
    let anthropic = AnthropicProvider::new(
        AnthropicConfig {
            base_url: format!("http://{addr}"),
            model: "claude-sonnet-4-20250514".to_owned(),
            api_key_env: Some(anth_env.to_owned()),
        },
        false,
        false,
    )
    .expect("anthropic provider")
    .with_timeout(Duration::from_secs(5));

    let anth_async = anthropic
        .complete_async(&req)
        .await
        .expect("anthropic async ok");
    assert_eq!(anth_async.provider, "anthropic");
    assert_eq!(anth_async.text, "anthropic-ok:hello-wire");

    let anthropic_blocking = anthropic.complete(&req).expect("anthropic sync trait ok");
    assert_eq!(anthropic_blocking.text, "anthropic-ok:hello-wire");

    // Verify wire headers and payloads captured by mock server
    let entries = log.lock().expect("lock");
    assert_eq!(entries.len(), 4);
    assert_eq!(
        entries[0].auth_header.as_deref(),
        Some("Bearer mock-openai-secret")
    );
    assert_eq!(
        entries[0].body.as_ref().expect("body")["model"],
        "gpt-4o-mini"
    );
    assert_eq!(
        entries[2].api_key_header.as_deref(),
        Some("mock-anth-secret")
    );
    assert_eq!(entries[2].anthropic_version.as_deref(), Some("2023-06-01"));
    assert_eq!(
        entries[2].body.as_ref().expect("body")["system"],
        "Test system"
    );

    std::env::remove_var(openai_env);
    std::env::remove_var(anth_env);
}

#[tokio::test]
async fn cli_runner_clears_secret_env_vars() {
    let secret_env = "ROUTELOOM_TEST_SECRET_MUST_NOT_LEAK";
    std::env::set_var(secret_env, "super-secret-value");

    let provider = CliRunnerProvider::new(
        CliRunnerConfig {
            binary: "env".to_owned(),
            args: Vec::new(),
        },
        false,
        false,
    )
    .expect("cli provider")
    .with_timeout(Duration::from_secs(5));

    let resp = provider
        .complete_async(&AiRequest {
            system: String::new(),
            prompt: String::new(),
            max_tokens: 16,
        })
        .await
        .expect("env executes");
    assert!(!resp.text.contains("super-secret-value"));
    assert!(!resp.text.contains(secret_env));

    std::env::remove_var(secret_env);
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn ai_config_test_grill_and_art_direction_routes_end_to_end() {
    let (addr, _log) = spawn_mock_ai_server().await;
    let key_env = "ROUTELOOM_TEST_ROUTE_OPENAI_KEY";
    std::env::set_var(key_env, "route-secret-token");

    let (repo_dir, data_dir, state, router) = setup_repo_with_flags(false, false);

    // 1. Default config is none
    let (status, cfg) = send(&router, authed_req(Method::GET, "/api/ai/config", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cfg["provider_kind"], "none");
    assert_eq!(cfg["effective_enabled"], false);

    // 2. Rejects raw API key in api_key_env
    let (bad_status, _) = send(
        &router,
        authed_req(
            Method::PUT,
            "/api/ai/config",
            Some(json!({
                "provider_kind": "openai_compatible",
                "base_url": format!("http://{addr}/v1"),
                "model": "gpt-4o-mini",
                "api_key_env": "sk-proj-raw-secret-123456" // gitleaks:allow (intentional negative test)
            })),
        ),
    )
    .await;
    assert_eq!(bad_status, StatusCode::BAD_REQUEST);

    // 3. Save valid OpenAI-compatible config pointing to local mock server
    let (put_status, saved) = send(
        &router,
        authed_req(
            Method::PUT,
            "/api/ai/config",
            Some(json!({
                "provider_kind": "openai_compatible",
                "base_url": format!("http://{addr}/v1"),
                "model": "gpt-4o-mini",
                "api_key_env": key_env
            })),
        ),
    )
    .await;
    assert_eq!(put_status, StatusCode::OK);
    assert_eq!(saved["provider_kind"], "openai_compatible");
    assert_eq!(saved["api_key_present"], true);
    assert_eq!(saved["effective_enabled"], true);
    assert!(!saved.to_string().contains("route-secret-token"));

    // Verify stored off-repo (inside data_dir, NOT repo_dir/.routeloom/)
    let on_disk = fs::read_to_string(state.ai_config.path()).expect("ai-config.json exists");
    assert!(state.ai_config.path().starts_with(data_dir.path()));
    assert!(!repo_dir.path().join(".routeloom/ai-config.json").exists());
    assert!(!on_disk.contains("route-secret-token"));

    // 4. POST /api/ai/test hits mock server
    let (test_status, test_resp) =
        send(&router, authed_req(Method::POST, "/api/ai/test", None)).await;
    assert_eq!(test_status, StatusCode::OK);
    assert_eq!(test_resp["ok"], true);
    assert_eq!(test_resp["response_preview"], "OK");

    // 5. POST /api/ai/grill returns AI-generated questions from real blueprint context
    let (grill_status, grill_resp) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/ai/grill",
            Some(json!({ "surface_id": "surf_01j9srf0000000000000000901" })),
        ),
    )
    .await;
    assert_eq!(grill_status, StatusCode::OK);
    assert_eq!(grill_resp["source"], "ai");
    assert_eq!(grill_resp["questions"].as_array().expect("q").len(), 2);

    // 6. POST /api/ai/art-direction returns 4 AI-generated polarized directions
    let (da_status, da_resp) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/ai/art-direction",
            Some(json!({
                "surface_id": "surf_01j9srf0000000000000000901",
                "door": "guided",
                "prompt": "Warm craft quoting workspace",
                "rejected_directions": ["blue corporate SaaS"],
                "sliders": { "calm_to_spectacular": 40, "warm_to_surgical": 25, "editorial_to_app": 35 },
                "reference_urls": ["https://example.com"]
            })),
        ),
    )
    .await;
    assert_eq!(da_status, StatusCode::OK);
    assert_eq!(da_resp["source"], "ai");
    assert_eq!(da_resp["directions"].as_array().expect("dirs").len(), 4);

    // 7. Offline daemon enforces refusal + clean deterministic/maieutic fallbacks
    let (_od, _odd, _ostate, offline_router) = setup_repo_with_flags(true, false);
    let (offline_test_status, offline_test_resp) = send(
        &offline_router,
        authed_req(Method::POST, "/api/ai/test", None),
    )
    .await;
    assert_eq!(offline_test_status, StatusCode::OK);
    assert_eq!(offline_test_resp["ok"], false);
    assert!(offline_test_resp["message"]
        .as_str()
        .unwrap_or("")
        .contains("offline"));

    let (offline_grill_status, offline_grill_resp) = send(
        &offline_router,
        authed_req(
            Method::POST,
            "/api/ai/grill",
            Some(json!({ "surface_id": "surf_01j9srf0000000000000000901" })),
        ),
    )
    .await;
    assert_eq!(offline_grill_status, StatusCode::OK);
    assert_eq!(offline_grill_resp["source"], "deterministic-fallback");
    assert_ne!(
        offline_grill_resp["questions"].as_array().expect("q").len(),
        0
    );

    let (oda_status, oda_resp) = send(
        &offline_router,
        authed_req(
            Method::POST,
            "/api/ai/art-direction",
            Some(json!({
                "door": "free",
                "prompt": "High-contrast quoting cockpit",
                "rejected_directions": ["too blue and cold corporate SaaS"],
                "sliders": { "calm_to_spectacular": 60, "warm_to_surgical": 15, "editorial_to_app": 30 },
                "reference_urls": []
            })),
        ),
    )
    .await;
    assert_eq!(oda_status, StatusCode::OK);
    assert_eq!(oda_resp["source"], "maieutic-local");
    assert_eq!(oda_resp["directions"].as_array().expect("d").len(), 4);
    assert!(oda_resp["rebound_note"]
        .as_str()
        .unwrap_or("")
        .contains("too blue"));
    assert_eq!(
        oda_resp["directions"][0]["palette"]["card"],
        oda_resp["directions"][0]["palette"]["surface"]
    );
    assert!(oda_resp["directions"][0]["palette"]["accent_ink"].is_string());
    assert!(oda_resp["directions"][0]["font_pairing"].is_string());
    assert!(oda_resp["directions"][0]["motion_ms"].is_number());
    assert!(oda_resp["directions"][0]["fixes_rejected"].is_string());

    std::env::remove_var(key_env);
}

#[tokio::test]
async fn live_registry_fetches_caches_filters_and_falls_back_offline() {
    let hit_count = Arc::new(Mutex::new(0_usize));
    let count_state = Arc::clone(&hit_count);

    let app = Router::new().route(
        "/r/index.json",
        get(move |State(hits): State<Arc<Mutex<usize>>>| async move {
            *hits.lock().expect("lock") += 1;
            Json(json!([
                {
                    "name": "accordion",
                    "type": "registry:ui",
                    "description": "Vertically stacked interactive headings",
                    "dependencies": ["@radix-ui/react-accordion"],
                    "registryDependencies": []
                },
                {
                    "name": "command",
                    "type": "registry:ui",
                    "description": "Fast composable command menu",
                    "dependencies": ["cmdk"],
                    "registryDependencies": ["dialog"]
                }
            ]))
        })
        .with_state(count_state),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("mock registry");
    });

    let dir = tempfile::tempdir().expect("tempdir");
    let cache_path = dir.path().join("registry-cache.json");
    let url = format!("http://{addr}/r/index.json");

    // 1. Offline with no cache -> local fallback
    let offline_res = fetch_live_registries_from_url(&url, &cache_path, true, "chart").await;
    assert_eq!(offline_res.source, "local");
    assert!(offline_res.total >= 1);

    // 2. Online cold cache -> live HTTP fetch + writes cache
    let live_res = fetch_live_registries_from_url(&url, &cache_path, false, "command").await;
    assert_eq!(live_res.source, "live");
    assert_eq!(live_res.total, 1);
    assert_eq!(live_res.items[0].name, "command");
    assert!(cache_path.is_file());
    assert_eq!(*hit_count.lock().expect("lock"), 1);

    // 3. Subsequent call hits 24h cache without extra HTTP call
    let cached_res = fetch_live_registries_from_url(&url, &cache_path, false, "").await;
    assert_eq!(cached_res.source, "cache");
    assert_eq!(cached_res.total, 2);
    assert_eq!(*hit_count.lock().expect("lock"), 1);
}

#[test]
fn monorepo_package_json_detection_scans_root_apps_and_packages() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("apps/web")).expect("mkdir apps/web");
    fs::create_dir_all(dir.path().join("packages/ui")).expect("mkdir packages/ui");

    fs::write(
        dir.path().join("package.json"),
        r#"{ "dependencies": { "lucide-react": "^1.0.0" }, "devDependencies": { "tailwindcss": "^4.0.0" } }"#,
    )
    .expect("write root pkg");
    fs::write(
        dir.path().join("apps/web/package.json"),
        r#"{ "dependencies": { "recharts": "3.1.0", "zod": "^4.0.0", "framer-motion": "12.0.0" } }"#,
    )
    .expect("write app pkg");
    fs::write(
        dir.path().join("packages/ui/package.json"),
        r#"{ "dependencies": { "cmdk": "1.1.1" } }"#,
    )
    .expect("write ui pkg");

    let entries = scan_installed_packages(dir.path());
    let installed: BTreeMap<_, _> = entries
        .iter()
        .filter(|e| e.installed)
        .map(|e| {
            (
                e.entry.name.as_str(),
                e.installed_version.as_deref().unwrap_or("?"),
            )
        })
        .collect();

    assert!(entries.len() >= 30);
    assert_eq!(installed.get("Lucide"), Some(&"^1.0.0"));
    assert_eq!(installed.get("Tailwind CSS"), Some(&"^4.0.0"));
    assert_eq!(installed.get("Recharts"), Some(&"3.1.0"));
    assert_eq!(installed.get("Zod"), Some(&"^4.0.0"));
    assert_eq!(installed.get("Motion (Framer Motion)"), Some(&"12.0.0"));
    assert_eq!(installed.get("cmdk"), Some(&"1.1.1"));
}

#[test]
fn external_repo_package_detection_when_env_set() {
    let Ok(raw_path) = std::env::var("ROUTELOOM_TEST_SCAN_REPO") else {
        return;
    };
    let target = std::path::Path::new(&raw_path);
    assert!(
        target.is_dir(),
        "ROUTELOOM_TEST_SCAN_REPO must be a directory"
    );
    let entries = scan_installed_packages(target);
    let installed: BTreeMap<_, _> = entries
        .iter()
        .filter(|e| e.installed)
        .map(|e| {
            (
                e.entry.name.as_str(),
                e.installed_version.as_deref().unwrap_or("?"),
            )
        })
        .collect();
    println!(
        "external-repo registry scan: total={} installed={} -> {:?}",
        entries.len(),
        installed.len(),
        installed
    );
    assert!(entries.len() >= 30);
    assert!(!installed.is_empty());
}
