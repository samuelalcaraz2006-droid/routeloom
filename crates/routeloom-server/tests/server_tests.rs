use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use chrono::{TimeZone, Utc};
use http_body_util::BodyExt;
use routeloom_model::{
    CanvasLayout, CanvasNodeLayout, Decision, DecisionId, DecisionStatus, EntityId, ErrorCost,
    Fidelity, Persona, PersonaAccessLevel, PersonaId, ProposalKind, ProposalLens, ProposalPatch,
    ProposalTargetRef, ReadingPriority, RevHash, Scenario, ScenarioId, ScenarioStep, Surface,
    SurfaceArchetype, SurfaceId, SurfaceKind, SurfaceStateKey, SurfaceStates, SurfaceStatus,
    TechComfort, UsageFrequency, WireframeBlock, WireframeSpec,
};
use routeloom_server::{
    build_router, read_daemon_info, spawn_server, AppState, ServerConfig, TOKEN_HEADER,
};
use routeloom_store::RepoStore;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tower::ServiceExt;

fn ts() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0)
        .single()
        .expect("timestamp")
}

fn setup_repo() -> (TempDir, Arc<AppState>, axum::Router) {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Server test").expect("init");
    let state = Arc::new(
        AppState::new(store, 4747, "deadbeef-token".to_owned(), true, true).expect("state"),
    );
    let router = build_router(Arc::clone(&state));
    (dir, state, router)
}

fn make_decision(id: &str, code: &str, statement: &str) -> Decision {
    let mut d = Decision {
        id: id.parse::<DecisionId>().expect("dec id"),
        code: code.to_owned(),
        title: format!("Decision {code}"),
        status: DecisionStatus::Active,
        statement: statement.to_owned(),
        rationale: "Keep workflows calm".to_owned(),
        alternatives_rejected: Vec::new(),
        superseded_by: None,
        depends_on: Vec::new(),
        origin: "human".to_owned(),
        reviewed_by: Some("human".to_owned()),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse::<RevHash>().expect("hash"),
        validated_refs: BTreeMap::new(),
    };
    d.refresh_rev_hash().expect("refresh");
    d
}

fn make_surface(id: &str, title: &str, dec_ref: Option<&Decision>) -> Surface {
    let mut validated_refs = BTreeMap::new();
    if let Some(d) = dec_ref {
        validated_refs.insert(EntityId::from(d.id.clone()), d.rev_hash.clone());
    }
    let mut s = Surface {
        id: id.parse::<SurfaceId>().expect("surf id"),
        title: title.to_owned(),
        summary: "Test surface".to_owned(),
        kind: SurfaceKind::Page,
        channel: None,
        fidelity: Fidelity::LiveMockup,
        status: SurfaceStatus::Existing,
        archetype: None,
        code_binding: None,
        states: SurfaceStates::default(),
        edges: Vec::new(),
        wireframe: None,
        validated_refs,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse::<RevHash>().expect("hash"),
    };
    s.refresh_rev_hash().expect("refresh");
    s
}

async fn send(
    router: &axum::Router,
    req: Request<Body>,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let resp = router.clone().oneshot(req).await.expect("response");
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, headers, json)
}

fn authed_req(method: Method, uri: &str, body: Option<Value>) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1:4747")
        .header(TOKEN_HEADER, "deadbeef-token");
    if let Some(payload) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .expect("req")
    } else {
        builder.body(Body::empty()).expect("req")
    }
}

#[tokio::test]
async fn security_middleware_blocks_invalid_host_origin_csrf_missing_token_and_oversized_body() {
    let (_dir, _state, router) = setup_repo();

    // Invalid Host (DNS rebinding attempt).
    let req = Request::builder()
        .uri("/api/health")
        .header(header::HOST, "evil.example:4747")
        .header(TOKEN_HEADER, "deadbeef-token")
        .body(Body::empty())
        .expect("req");
    let (status, headers, _) = send(&router, req).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(headers.contains_key(header::CONTENT_SECURITY_POLICY));
    assert_eq!(
        headers
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );

    // Cross-origin Origin header.
    let req = Request::builder()
        .uri("/api/health")
        .header(header::HOST, "127.0.0.1:4747")
        .header(header::ORIGIN, "https://attacker.example")
        .header(TOKEN_HEADER, "deadbeef-token")
        .body(Body::empty())
        .expect("req");
    assert_eq!(send(&router, req).await.0, StatusCode::FORBIDDEN);

    // Cross-site mutating request.
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/scan")
        .header(header::HOST, "127.0.0.1:4747")
        .header("sec-fetch-site", "cross-site")
        .header(TOKEN_HEADER, "deadbeef-token")
        .body(Body::empty())
        .expect("req");
    assert_eq!(send(&router, req).await.0, StatusCode::FORBIDDEN);

    // Missing token -> 401.
    let req = Request::builder()
        .uri("/api/health")
        .header(header::HOST, "127.0.0.1:4747")
        .body(Body::empty())
        .expect("req");
    assert_eq!(send(&router, req).await.0, StatusCode::UNAUTHORIZED);

    // Oversized body (> 1 MiB) -> 413 Payload Too Large.
    let oversized = vec![b'a'; 1024 * 1024 + 16];
    let req = Request::builder()
        .method(Method::PUT)
        .uri("/api/layout")
        .header(header::HOST, "127.0.0.1:4747")
        .header(header::CONTENT_TYPE, "application/json")
        .header(TOKEN_HEADER, "deadbeef-token")
        .body(Body::from(oversized))
        .expect("req");
    assert_eq!(send(&router, req).await.0, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn rest_crud_cycles_blast_radius_reconcile_layout_and_proposals() {
    let (_dir, _state, router) = setup_repo();

    // Create D1 and D2.
    let d1 = make_decision("dec_01j9dec0000000000000000001", "DEC-001", "Use drawer");
    let (status, _, _) = send(
        &router,
        authed_req(Method::POST, "/api/decisions", Some(json!(d1))),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let mut d2 = make_decision("dec_01j9dec0000000000000000002", "DEC-002", "Child");
    d2.depends_on.push(d1.id.clone());
    assert_eq!(
        send(
            &router,
            authed_req(Method::POST, "/api/decisions", Some(json!(d2))),
        )
        .await
        .0,
        StatusCode::OK
    );

    // Reject normative cycle on D1 -> D2 -> 409 Conflict.
    let mut cyclic = d1.clone();
    cyclic.depends_on.push(d2.id.clone());
    assert_eq!(
        send(
            &router,
            authed_req(
                Method::PUT,
                &format!("/api/decisions/{}", d1.id),
                Some(json!(cyclic))
            ),
        )
        .await
        .0,
        StatusCode::CONFLICT
    );

    // Create Surface referencing D1.
    let s1 = make_surface("surf_01j9srf0000000000000000001", "Quotes", Some(&d1));
    assert_eq!(
        send(
            &router,
            authed_req(Method::POST, "/api/surfaces", Some(json!(s1))),
        )
        .await
        .0,
        StatusCode::OK
    );

    // Blast radius on D1 includes D2 and S1.
    let (_, _, blast) = send(
        &router,
        authed_req(
            Method::POST,
            &format!("/api/decisions/{}/blast-radius", d1.id),
            None,
        ),
    )
    .await;
    assert_eq!(blast["total"], 2);

    // Update layout -> zero staleness.
    let mut layout = CanvasLayout::default();
    layout.nodes.insert(
        EntityId::from(s1.id.clone()),
        CanvasNodeLayout {
            x: 320.0,
            y: 120.0,
            collapsed: true,
            group: None,
        },
    );
    assert_eq!(
        send(
            &router,
            authed_req(Method::PUT, "/api/layout", Some(json!(layout))),
        )
        .await
        .0,
        StatusCode::OK
    );
    let (_, _, stale_check) = send(
        &router,
        authed_req(Method::GET, "/api/check?scope=stale", None),
    )
    .await;
    assert_eq!(stale_check["items"], json!([]));

    // Create quarantined proposal, stage it, and accept it.
    let prop_req = json!({
        "author": "mcp:test",
        "lens": ProposalLens::Ergonomics,
        "kind": ProposalKind::GhostSurface,
        "target_ref": ProposalTargetRef::default(),
        "title": "Add quick edit drawer",
        "rationale": "Matches DEC-001",
        "patch": ProposalPatch::CreateSurface {
            title: "Quote Drawer".to_owned(),
            summary: "Inline editor".to_owned(),
            kind: SurfaceKind::Drawer,
            channel: None,
            fidelity: Fidelity::Intention,
            status: SurfaceStatus::Ghost,
            archetype: None,
        }
    });
    let (status, _, created_prop) = send(
        &router,
        authed_req(Method::POST, "/api/proposals", Some(prop_req)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let prop_id = created_prop["id"].as_str().expect("prop id");

    assert_eq!(
        send(
            &router,
            authed_req(
                Method::POST,
                &format!("/api/proposals/{prop_id}/stage"),
                None
            ),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        send(
            &router,
            authed_req(
                Method::POST,
                &format!("/api/proposals/{prop_id}/accept"),
                None
            ),
        )
        .await
        .0,
        StatusCode::OK
    );

    let (_, _, macro_pack) = send(&router, authed_req(Method::GET, "/api/packs/macro", None)).await;
    assert_eq!(
        macro_pack["surfaces"].as_array().expect("surfaces").len(),
        2
    );

    // Supersede D1 -> D3, then reconcile S1 and confirm validated_refs migrates to D3.
    let (status, _, sup_resp) = send(
        &router,
        authed_req(
            Method::POST,
            &format!("/api/decisions/{}/supersede", d1.id),
            Some(json!({
                "code": "DEC-003",
                "title": "Quotes Drawer v2",
                "statement": "Use full-height slide-over drawer."
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let d3_id = sup_resp["replacement"]["id"].as_str().expect("d3 id");
    let d3_rev = sup_resp["replacement"]["rev_hash"]
        .as_str()
        .expect("d3 rev");

    let (_, _, stale_before) = send(
        &router,
        authed_req(Method::GET, "/api/check?scope=stale", None),
    )
    .await;
    assert!(
        !stale_before["items"].as_array().expect("items").is_empty(),
        "expected S1 to be stale after D1 superseded"
    );

    let (status, _, reconciled) = send(
        &router,
        authed_req(
            Method::POST,
            &format!("/api/surfaces/{}/reconcile", s1.id),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reconciled["validated_refs"][d3_id], d3_rev);
    assert!(reconciled["validated_refs"].get(d1.id.as_str()).is_none());

    let (_, _, stale_after) = send(
        &router,
        authed_req(Method::GET, "/api/check?scope=stale", None),
    )
    .await;
    assert_eq!(stale_after["items"], json!([]));
}

#[tokio::test]
async fn live_tcp_daemon_writes_0600_daemon_json_and_streams_sse_with_replay() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Live SSE").expect("init");

    let mut cfg = ServerConfig::new(dir.path());
    cfg.port = 0;
    let running = spawn_server(cfg).await.expect("spawn server");

    let info = read_daemon_info(&store).expect("daemon.json present");
    assert_eq!(info.port, running.addr.port());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta =
            fs::metadata(store.routeloom_dir().join("local/daemon.json")).expect("daemon meta");
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    }

    // Emit one event BEFORE connecting with Last-Event-ID: 0 to verify replay.
    let prop_id = "prop_01j9prp0000000000000000001".parse().expect("prop id");
    running
        .state
        .emit_event(|seq| routeloom_model::DaemonEvent::ProposalAdded {
            seq,
            proposal_id: prop_id,
        });

    let mut stream = TcpStream::connect(running.addr).await.expect("connect");
    let req = format!(
        "GET /api/events HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-RouteLoom-Token: {}\r\nLast-Event-ID: 0\r\nConnection: close\r\n\r\n",
        running.addr.port(),
        running.token
    );
    stream
        .write_all(req.as_bytes())
        .await
        .expect("send sse req");

    let mut reader = BufReader::new(stream);
    let mut collected = String::new();
    let deadline = tokio::time::sleep(Duration::from_secs(2));
    tokio::pin!(deadline);
    loop {
        let mut line = String::new();
        tokio::select! {
            res = reader.read_line(&mut line) => {
                if res.unwrap_or(0) == 0 { break; }
                collected.push_str(&line);
                if collected.contains("proposal.added") && collected.contains("prop_01j9prp0000000000000000001") {
                    break;
                }
            }
            () = &mut deadline => break,
        }
    }

    drop(reader);
    assert!(
        collected.contains("event: proposal.added"),
        "expected SSE replay, got: {collected}"
    );

    running.shutdown().await.expect("shutdown");
    assert!(!store.routeloom_dir().join("local/daemon.json").exists());
}

#[tokio::test]
async fn embedded_studio_serves_index_html_with_httponly_cookie_and_host_guard() {
    let (_dir, _state, router) = setup_repo();

    let bad_host = Request::builder()
        .uri("/")
        .header(header::HOST, "evil.example:4747")
        .body(Body::empty())
        .expect("req");
    assert_eq!(send(&router, bad_host).await.0, StatusCode::FORBIDDEN);

    let ok_req = Request::builder()
        .uri("/")
        .header(header::HOST, "127.0.0.1:4747")
        .body(Body::empty())
        .expect("req");
    let resp = router.clone().oneshot(ok_req).await.expect("response");
    assert_eq!(resp.status(), StatusCode::OK);
    let set_cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .expect("Set-Cookie header present");
    assert!(set_cookie.contains("routeloom_token=deadbeef-token"));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Strict"));
    assert!(set_cookie.contains("Path=/"));

    let csp = resp
        .headers()
        .get(header::CONTENT_SECURITY_POLICY)
        .and_then(|v| v.to_str().ok())
        .expect("CSP header present");
    assert!(csp.contains("frame-src 'self' http://127.0.0.1:* http://localhost:*"));
    assert!(csp.contains("frame-ancestors 'none'"));

    let body = resp.into_body().collect().await.expect("body").to_bytes();
    let html = String::from_utf8(body.to_vec()).expect("utf8 html");
    assert!(html.contains("RouteLoom Studio"));
}

#[tokio::test]
async fn surface_wireframe_blocks_roundtrip_and_appear_in_focused_pack() {
    let (_dir, _state, router) = setup_repo();

    let s1 = make_surface("surf_01j9srf0000000000000000010", "Quotes", None);
    let initial_rev = s1.rev_hash.clone();
    assert_eq!(
        send(
            &router,
            authed_req(Method::POST, "/api/surfaces", Some(json!(s1))),
        )
        .await
        .0,
        StatusCode::OK
    );

    let mut updated = s1.clone();
    updated.fidelity = Fidelity::Wireframe;
    updated.archetype = Some(SurfaceArchetype::BulkList);
    updated.wireframe = Some(WireframeSpec {
        blocks: vec![
            WireframeBlock {
                block_type: "header".to_owned(),
                label: "En-tête devis".to_owned(),
                intent: "Afficher le titre et le compteur".to_owned(),
                priority: ReadingPriority::P1,
                constraint: None,
            },
            WireframeBlock {
                block_type: "data_table".to_owned(),
                label: "Liste des devis".to_owned(),
                intent: "Comparer les statuts rapidement".to_owned(),
                priority: ReadingPriority::P1,
                constraint: Some("max 5 colonnes".to_owned()),
            },
        ],
    });

    let (status, _, saved) = send(
        &router,
        authed_req(
            Method::PUT,
            &format!("/api/surfaces/{}", s1.id),
            Some(json!(updated)),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(
        saved["rev_hash"].as_str(),
        Some(initial_rev.as_str()),
        "rev_hash must update when wireframe blocks change"
    );

    let (_, _, graph) = send(&router, authed_req(Method::GET, "/api/graph", None)).await;
    let persisted = graph["surfaces"]
        .as_array()
        .expect("surfaces")
        .iter()
        .find(|s| s["id"] == s1.id.as_str())
        .expect("persisted surface");
    assert_eq!(persisted["fidelity"], "wireframe");
    assert_eq!(persisted["archetype"], "bulk_list");
    assert_eq!(
        persisted["wireframe"]["blocks"]
            .as_array()
            .expect("blocks")
            .len(),
        2
    );

    let (status, _, pack) = send(
        &router,
        authed_req(
            Method::GET,
            &format!("/api/packs/focused?target={}", s1.id),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let p1 = pack["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == s1.id.as_str())
        .expect("P1 target item");
    let pack_blocks = p1["payload"]["surface"]["wireframe"]["blocks"]
        .as_array()
        .expect("wireframe blocks in focused pack");
    assert_eq!(pack_blocks.len(), 2);
    assert_eq!(pack_blocks[0]["block_type"], "header");
    assert_eq!(pack_blocks[1]["constraint"], "max 5 colonnes");
}

fn sample_guest_and_scenario(s1: &Surface, s2: &Surface) -> (Persona, Scenario) {
    let persona = Persona {
        id: "pers_01j9prs0000000000000000091"
            .parse::<PersonaId>()
            .unwrap(),
        name: "Invité".to_owned(),
        role: "guest".to_owned(),
        plan: "free".to_owned(),
        context: "Découvre le produit".to_owned(),
        frequency: UsageFrequency::Occasional,
        tech_comfort: TechComfort::Low,
        error_cost: ErrorCost::Low,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_access: BTreeMap::from([(s2.id.clone(), PersonaAccessLevel::Blocked)]),
        validated_refs: BTreeMap::new(),
    };
    let scenario = Scenario {
        id: "scen_01j9scn0000000000000000091"
            .parse::<ScenarioId>()
            .unwrap(),
        code: "SC-001".to_owned(),
        title: "Accès facturation invité".to_owned(),
        goal: "Vérifier le blocage".to_owned(),
        persona_id: Some(persona.id.clone()),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        steps: vec![
            ScenarioStep {
                surface_id: s1.id.clone(),
                state: SurfaceStateKey::Normal,
                action: "Ouvrir dashboard".to_owned(),
                expected_outcome: "Voir accueil".to_owned(),
                friction_note: None,
            },
            ScenarioStep {
                surface_id: s2.id.clone(),
                state: SurfaceStateKey::Normal,
                action: "Cliquer Facturation".to_owned(),
                expected_outcome: "Refus clair".to_owned(),
                friction_note: None,
            },
        ],
        validated_refs: BTreeMap::new(),
    };
    (persona, scenario)
}

#[tokio::test]
async fn personas_and_scenarios_crud_ergonomics_check_and_packs_roundtrip() {
    let (_dir, _state, router) = setup_repo();

    let s1 = make_surface("surf_01j9srf0000000000000000091", "Tableau de bord", None);
    let s2 = make_surface("surf_01j9srf0000000000000000092", "Facturation", None);
    for s in [&s1, &s2] {
        let (status, _, _) = send(
            &router,
            authed_req(Method::POST, "/api/surfaces", Some(json!(s))),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }

    let (persona, scenario) = sample_guest_and_scenario(&s1, &s2);
    let (status, _, created_pers) = send(
        &router,
        authed_req(Method::POST, "/api/personas", Some(json!(persona))),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(created_pers["name"], "Invité");

    let mut updated_pers = persona.clone();
    updated_pers.plan = "starter".to_owned();
    let (status, _, saved_pers) = send(
        &router,
        authed_req(
            Method::PUT,
            &format!("/api/personas/{}", persona.id),
            Some(json!(updated_pers)),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved_pers["plan"], "starter");

    let (status, _, created_scen) = send(
        &router,
        authed_req(Method::POST, "/api/scenarios", Some(json!(scenario))),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(created_scen["code"], "SC-001");

    assert_ergonomics_packs_and_delete(&router, &persona, &scenario).await;
}

async fn assert_ergonomics_packs_and_delete(
    router: &axum::Router,
    persona: &Persona,
    scenario: &Scenario,
) {
    let (status, _, graph) = send(router, authed_req(Method::GET, "/api/graph", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(graph["personas"].as_array().unwrap().len(), 1);
    assert_eq!(graph["scenarios"].as_array().unwrap().len(), 1);

    let (status, _, check) = send(
        router,
        authed_req(Method::GET, "/api/check?scope=ergonomics", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let codes: Vec<&str> = check["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["code"].as_str())
        .collect();
    assert!(codes.contains(&"scenario_blocked_step"));
    assert!(codes.contains(&"scenario_broken_transition"));

    let (status, _, focused) = send(
        router,
        authed_req(
            Method::GET,
            &format!("/api/packs/focused?target={}", scenario.id),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(focused["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["id"] == persona.id.as_str()));

    let (status, _, entity_pack) = send(
        router,
        authed_req(
            Method::GET,
            &format!("/api/packs/entity/{}", persona.id),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(entity_pack["kind"], "persona");

    let scen_path = format!("/api/scenarios/{}", scenario.id);
    assert_eq!(
        send(router, authed_req(Method::DELETE, &scen_path, None))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        send(router, authed_req(Method::DELETE, &scen_path, None))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let pers_path = format!("/api/personas/{}", persona.id);
    assert_eq!(
        send(router, authed_req(Method::DELETE, &pers_path, None))
            .await
            .0,
        StatusCode::OK
    );
}
