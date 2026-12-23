use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use chrono::{TimeZone, Utc};
use http_body_util::BodyExt;
use routeloom_model::{
    BusinessRule, CanvasLayout, CanvasNodeLayout, Decision, DecisionId, DecisionStatus,
    DomainObject, EntityId, ErrorCost, Fidelity, ObjectField, ObjectId, Persona,
    PersonaAccessLevel, PersonaId, ProposalKind, ProposalLens, ProposalPatch, ProposalTargetRef,
    ReadingPriority, RevHash, RlsPermissions, RuleId, RuleSeverity, Scenario, ScenarioId,
    ScenarioStep, Surface, SurfaceArchetype, SurfaceId, SurfaceKind, SurfaceStateKey,
    SurfaceStates, SurfaceStatus, TechComfort, TrackerProvider, TrackerTicketStatus,
    UsageFrequency, WireframeBlock, WireframeSpec,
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

fn make_object(
    id: &str,
    name: &str,
    rls_matrix: BTreeMap<PersonaId, RlsPermissions>,
) -> DomainObject {
    let mut obj = DomainObject {
        id: id.parse::<ObjectId>().expect("obj id"),
        name: name.to_owned(),
        description: "Test domain object".to_owned(),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse::<RevHash>().expect("hash"),
        endpoints: vec!["/api/invoices".to_owned()],
        fields: vec![ObjectField {
            name: "amount".to_owned(),
            field_type: "integer".to_owned(),
            required: true,
            notes: "cents".to_owned(),
        }],
        rls_matrix,
        validated_refs: BTreeMap::new(),
    };
    obj.refresh_rev_hash().expect("refresh");
    obj
}

fn make_rule(
    id: &str,
    code: &str,
    object_id: Option<ObjectId>,
    surface_ids: Vec<SurfaceId>,
) -> BusinessRule {
    let mut rule = BusinessRule {
        id: id.parse::<RuleId>().expect("rule id"),
        code: code.to_owned(),
        title: format!("Rule {code}"),
        statement: "Amount must be strictly positive.".to_owned(),
        severity: RuleSeverity::Must,
        object_id,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse::<RevHash>().expect("hash"),
        surface_ids,
        validated_refs: BTreeMap::new(),
    };
    rule.refresh_rev_hash().expect("refresh");
    rule
}

#[tokio::test]
async fn rules_objects_crud_mismatch_and_duplicate_delete() {
    let (_dir, _state, router) = setup_repo();
    let obj = make_object("obj_01j90bj0000000000000000001", "Invoice", BTreeMap::new());
    let rule = make_rule(
        "rm_01j9rm00000000000000000001",
        "RM-001",
        Some(obj.id.clone()),
        vec![],
    );
    assert_object_crud(&router, &obj).await;
    assert_rule_crud(&router, &rule).await;
    assert_rules_objects_graph_and_delete(&router, &obj, &rule).await;
}

async fn assert_object_crud(router: &axum::Router, obj: &DomainObject) {
    let other_obj_id = "obj_01j90bj0000000000000000002";
    let (status, _, created_obj) = send(
        router,
        authed_req(Method::POST, "/api/objects", Some(json!(obj))),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(created_obj["name"], "Invoice");

    let mut updated_obj = obj.clone();
    "Updated invoice".clone_into(&mut updated_obj.description);
    assert_eq!(
        send(
            router,
            authed_req(
                Method::PUT,
                &format!("/api/objects/{other_obj_id}"),
                Some(json!(updated_obj))
            ),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (status, _, saved_obj) = send(
        router,
        authed_req(
            Method::PUT,
            &format!("/api/objects/{}", obj.id),
            Some(json!(updated_obj)),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved_obj["description"], "Updated invoice");
}

async fn assert_rule_crud(router: &axum::Router, rule: &BusinessRule) {
    let other_rule_id = "rm_01j9rm00000000000000000002";
    assert_eq!(
        send(
            router,
            authed_req(Method::POST, "/api/rules", Some(json!(rule))),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        send(
            router,
            authed_req(
                Method::PUT,
                &format!("/api/rules/{other_rule_id}"),
                Some(json!(rule))
            ),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let mut updated_rule = rule.clone();
    "Updated RM-001".clone_into(&mut updated_rule.title);
    let (status, _, saved_rule) = send(
        router,
        authed_req(
            Method::PUT,
            &format!("/api/rules/{}", rule.id),
            Some(json!(updated_rule)),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved_rule["title"], "Updated RM-001");
}

async fn assert_rules_objects_graph_and_delete(
    router: &axum::Router,
    obj: &DomainObject,
    rule: &BusinessRule,
) {
    assert_eq!(
        send(router, authed_req(Method::GET, "/api/rules", None))
            .await
            .2
            .as_array()
            .expect("rules")
            .len(),
        1
    );
    assert_eq!(
        send(router, authed_req(Method::GET, "/api/objects", None))
            .await
            .2
            .as_array()
            .expect("objects")
            .len(),
        1
    );

    let (_, _, graph) = send(router, authed_req(Method::GET, "/api/graph", None)).await;
    assert_eq!(graph["rules"].as_array().expect("graph rules").len(), 1);
    assert_eq!(graph["objects"].as_array().expect("graph objects").len(), 1);
    assert_eq!(
        graph["tracker_links"]
            .as_array()
            .expect("graph tracker_links")
            .len(),
        0
    );

    for path in [
        format!("/api/rules/{}", rule.id),
        format!("/api/objects/{}", obj.id),
    ] {
        assert_eq!(
            send(router, authed_req(Method::DELETE, &path, None))
                .await
                .0,
            StatusCode::OK
        );
        assert_eq!(
            send(router, authed_req(Method::DELETE, &path, None))
                .await
                .0,
            StatusCode::NOT_FOUND
        );
    }
}

#[tokio::test]
async fn tracker_links_crud_validation_and_graph_presence() {
    let (_dir, _state, router) = setup_repo();
    let s1 = make_surface("surf_01j9srf0000000000000000101", "Invoices", None);
    assert_eq!(
        send(
            &router,
            authed_req(Method::POST, "/api/surfaces", Some(json!(s1))),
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
                "/api/tracker-links",
                Some(json!({
                    "entity_id": s1.id,
                    "provider": TrackerProvider::Linear,
                    "ticket_key": "   ",
                    "title": "Bad ticket"
                }))
            ),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    assert_eq!(
        send(
            &router,
            authed_req(
                Method::POST,
                "/api/tracker-links",
                Some(json!({
                    "entity_id": s1.id,
                    "provider": TrackerProvider::Linear,
                    "ticket_key": "LIN-99",
                    "title": "Unsafe url scheme",
                    "url": "javascript:alert(1)"
                }))
            ),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    let (status, _, created) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/tracker-links",
            Some(json!({
                "entity_id": s1.id,
                "provider": TrackerProvider::Linear,
                "ticket_key": "LIN-42",
                "title": "Build invoice list",
                "layer": "front",
                "status": TrackerTicketStatus::InProgress
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let link_id = created["id"].as_str().expect("generated id");
    assert!(link_id.starts_with("trk_"));

    assert_tracker_link_update_and_delete(&router, &s1.id, link_id).await;
}

async fn assert_tracker_link_update_and_delete(
    router: &axum::Router,
    surface_id: &SurfaceId,
    link_id: &str,
) {
    assert_eq!(
        send(
            router,
            authed_req(
                Method::PUT,
                &format!("/api/tracker-links/{link_id}"),
                Some(json!({
                    "id": "trk_other",
                    "entity_id": surface_id,
                    "provider": TrackerProvider::Linear,
                    "ticket_key": "LIN-42",
                    "title": "Mismatch"
                }))
            ),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    let (status, _, updated) = send(
        router,
        authed_req(
            Method::PUT,
            &format!("/api/tracker-links/{link_id}"),
            Some(json!({
                "id": link_id,
                "entity_id": surface_id,
                "provider": TrackerProvider::Linear,
                "ticket_key": "LIN-42",
                "title": "Build invoice list v2",
                "layer": "front",
                "status": TrackerTicketStatus::Done
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["title"], "Build invoice list v2");
    assert_eq!(updated["status"], "done");

    let (_, _, listed) = send(router, authed_req(Method::GET, "/api/tracker-links", None)).await;
    assert_eq!(listed.as_array().expect("links").len(), 1);
    let (_, _, graph) = send(router, authed_req(Method::GET, "/api/graph", None)).await;
    assert_eq!(
        graph["tracker_links"]
            .as_array()
            .expect("graph links")
            .len(),
        1
    );

    let path = format!("/api/tracker-links/{link_id}");
    assert_eq!(
        send(router, authed_req(Method::DELETE, &path, None))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        send(router, authed_req(Method::DELETE, &path, None))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn security_check_compile_and_linear_export_roundtrip() {
    let (_dir, _state, router) = setup_repo();
    let mut dec = make_decision("dec_01j9dec0000000000000000201", "DEC-201", "Initial rule");
    send(
        &router,
        authed_req(Method::POST, "/api/decisions", Some(json!(dec))),
    )
    .await;
    let s1 = make_surface(
        "surf_01j9srf0000000000000000201",
        "Billing Admin",
        Some(&dec),
    );
    send(
        &router,
        authed_req(Method::POST, "/api/surfaces", Some(json!(s1))),
    )
    .await;

    // Make s1 stale by mutating the decision statement.
    dec.statement = "Updated billing rule".to_owned();
    assert_eq!(
        send(
            &router,
            authed_req(
                Method::PUT,
                &format!("/api/decisions/{}", dec.id),
                Some(json!(dec))
            ),
        )
        .await
        .0,
        StatusCode::OK
    );

    // Persona allowed in UI on s1, but has zero RLS rights on obj.
    let persona = Persona {
        id: "pers_01j9prs0000000000000000201".parse().expect("pers id"),
        name: "Support".to_owned(),
        role: "support".to_owned(),
        plan: "pro".to_owned(),
        context: "Handles tickets".to_owned(),
        frequency: UsageFrequency::Daily,
        tech_comfort: TechComfort::Medium,
        error_cost: ErrorCost::Medium,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().expect("hash"),
        surface_access: BTreeMap::from([(s1.id.clone(), PersonaAccessLevel::Allowed)]),
        validated_refs: BTreeMap::new(),
    };
    let obj = make_object(
        "obj_01j90bj0000000000000000201",
        "Subscription",
        BTreeMap::from([(persona.id.clone(), RlsPermissions::default())]),
    );
    let rule = make_rule(
        "rm_01j9rm00000000000000000201",
        "RM-201",
        Some(obj.id.clone()),
        vec![s1.id.clone()],
    );
    send(
        &router,
        authed_req(Method::POST, "/api/personas", Some(json!(persona))),
    )
    .await;
    send(
        &router,
        authed_req(Method::POST, "/api/objects", Some(json!(obj))),
    )
    .await;
    send(
        &router,
        authed_req(Method::POST, "/api/rules", Some(json!(rule))),
    )
    .await;
    send(
        &router,
        authed_req(
            Method::POST,
            "/api/tracker-links",
            Some(json!({
                "entity_id": s1.id,
                "provider": TrackerProvider::Linear,
                "ticket_key": "LIN-201",
                "title": "Billing UI",
                "status": TrackerTicketStatus::InProgress
            })),
        ),
    )
    .await;

    assert_security_compile_and_export(&router).await;
}

async fn assert_security_compile_and_export(router: &axum::Router) {
    let (status, _, sec) = send(
        router,
        authed_req(Method::GET, "/api/check?scope=security", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let codes: Vec<&str> = sec["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|i| i["code"].as_str())
        .collect();
    assert!(codes.contains(&"rls_ui_asymmetry"), "got {codes:?}");
    assert!(codes.contains(&"stale_tracker_ticket"), "got {codes:?}");

    let (status, _, bundle) = send(router, authed_req(Method::GET, "/api/compile", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(bundle["spec_markdown"].as_str().unwrap_or(""), "");
    assert_ne!(bundle["roadmap_markdown"].as_str().unwrap_or(""), "");
    let tickets = bundle["tickets"].as_array().expect("tickets");
    assert_ne!(tickets.len(), 0);

    let (status, _, exported) = send(
        router,
        authed_req(
            Method::POST,
            "/api/export/linear",
            Some(json!({ "dry_run": true })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(exported["dry_run"], true);
    assert_eq!(exported["ticket_count"], tickets.len());
    assert_eq!(exported["linear_json"]["provider"], "linear");
    assert_eq!(
        exported["linear_json"]["issues"]
            .as_array()
            .expect("issues")
            .len(),
        tickets.len()
    );

    // Offline daemon rejects live export cleanly with 400.
    assert_eq!(
        send(
            router,
            authed_req(
                Method::POST,
                "/api/export/linear",
                Some(json!({ "dry_run": false }))
            ),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
}
