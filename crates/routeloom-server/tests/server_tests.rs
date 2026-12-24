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
        zone: None,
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
                placement: None,
                target_surface_id: None,
                graph_refs: Vec::new(),
                hidden_for_personas: Vec::new(),
            },
            WireframeBlock {
                block_type: "data_table".to_owned(),
                label: "Liste des devis".to_owned(),
                intent: "Comparer les statuts rapidement".to_owned(),
                priority: ReadingPriority::P1,
                constraint: Some("max 5 colonnes".to_owned()),
                placement: None,
                target_surface_id: None,
                graph_refs: Vec::new(),
                hidden_for_personas: Vec::new(),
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
        field_constraints: None,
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
        table_name: None,
        rls_enabled: None,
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
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix,
        validated_refs: BTreeMap::new(),
        lifecycle: None,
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
        field_constraints: None,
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

fn seed_full_ingestion_repo(root: &std::path::Path) {
    let files = [
        (
            "package.json",
            r#"{"name":"sample-app","dependencies":{"next":"15.0.0"}}"#,
        ),
        (
            "src/app/layout.tsx",
            r#"import Link from "next/link";
export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <nav>
      <Link href="/orders">Orders</Link>
      <Link href="/settings">Settings</Link>
      {children}
    </nav>
  );
}
"#,
        ),
        (
            "src/app/(app)/orders/page.tsx",
            r#"import Link from "next/link";
export default async function OrdersPage({ supabase }: any) {
  const { data } = await supabase.from("orders").select("*");
  return (
    <div>
      <Link href="/orders/new">New Order</Link>
      <Link href="/settings">Manage Settings</Link>
      {JSON.stringify(data)}
    </div>
  );
}
"#,
        ),
        (
            "src/app/(app)/orders/new/page.tsx",
            "export default function NewOrderPage() { return <form />; }",
        ),
        (
            "src/app/(app)/settings/page.tsx",
            "export default function SettingsPage() { return <div>Settings</div>; }",
        ),
        (
            "src/app/api/orders/route.ts",
            r#"export async function GET(supabase: any) {
  const { data } = await supabase.from("orders").select("*");
  return Response.json(data);
}
"#,
        ),
        (
            "src/lib/emails/order-created.ts",
            r#"export function renderOrderCreated(baseUrl: string, id: string) {
  return `<a href="${baseUrl}/orders/${id}">View order</a>`;
}
"#,
        ),
        (
            "supabase/migrations/20260101000000_init.sql",
            r#"create table public.orders (
  id uuid primary key,
  total_cents integer not null,
  status text not null
);
alter table public.orders enable row level security;
create policy "orders_select_manager" on public.orders
  for select to authenticated
  using ((auth.jwt() ->> 'role') = 'manager');
create policy "orders_insert_manager" on public.orders
  for insert to authenticated
  with check ((auth.jwt() ->> 'role') = 'manager');
"#,
        ),
        (
            "src/types/roles.ts",
            r#"export type AppRole = "admin" | "manager";"#,
        ),
    ];

    for (rel, content) in files {
        let full = root.join(rel);
        fs::create_dir_all(full.parent().expect("parent")).expect("mkdir");
        fs::write(full, content).expect("write fixture file");
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn full_ingestion_end_to_end_nextjs_api_email_sql_roles_and_idempotency() {
    let (dir, state, router) = setup_repo();
    seed_full_ingestion_repo(dir.path());

    // 1. Dry-run POST /api/scan writes zero official files.
    let (status, _, dry) = send(&router, authed_req(Method::POST, "/api/scan", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(dry["applied"], false);
    assert!(dry["sql_scan"]["objects"]
        .as_array()
        .expect("sql objects")
        .iter()
        .any(|o| o["table_name"] == "orders"));
    let (_, _, graph_dry) = send(&router, authed_req(Method::GET, "/api/graph", None)).await;
    assert_eq!(graph_dry["surfaces"].as_array().unwrap().len(), 0);
    assert_eq!(graph_dry["objects"].as_array().unwrap().len(), 0);

    // 2. Apply POST /api/scan?apply=true persists surfaces, objects, edges, layout, and persona drafts.
    let (status, _, applied) = send(
        &router,
        authed_req(Method::POST, "/api/scan?apply=true", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(applied["applied"], true);
    let summary = &applied["apply_summary"];
    assert_eq!(summary["objects_created"], 1);
    assert!(summary["surfaces_created"].as_u64().unwrap() >= 3);
    assert!(summary["layout_placed"].as_u64().unwrap() >= 3);
    assert!(summary["roles_proposed"].as_u64().unwrap() >= 2);

    let (_, _, graph) = send(&router, authed_req(Method::GET, "/api/graph", None)).await;
    let objects = graph["objects"].as_array().expect("objects");
    let orders_obj = objects
        .iter()
        .find(|o| o["table_name"] == "orders")
        .expect("orders object");
    assert_eq!(orders_obj["rls_enabled"], true);
    assert!(orders_obj["raw_policies"].as_array().unwrap().len() >= 2);
    assert!(orders_obj["endpoints"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e == "GET /api/orders"));
    let orders_obj_id = orders_obj["id"].as_str().expect("orders obj id").to_owned();

    let surfaces = graph["surfaces"].as_array().expect("surfaces");
    let orders_surf = surfaces
        .iter()
        .find(|s| s["code_binding"]["route_pattern"] == "/orders")
        .expect("/orders surface");
    assert!(orders_surf["object_refs"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r == orders_obj_id.as_str()));

    let settings_surf = surfaces
        .iter()
        .find(|s| s["code_binding"]["route_pattern"] == "/settings")
        .expect("/settings surface");
    let settings_id = settings_surf["id"].as_str().expect("settings id");
    // /orders links to /settings directly (Navigation) while layout also links to /settings (NavigationChrome):
    // only Navigation must be kept for that target!
    let edges_to_settings: Vec<&Value> = orders_surf["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["target_id"] == settings_id)
        .collect();
    assert_eq!(edges_to_settings.len(), 1);
    assert_eq!(edges_to_settings[0]["kind"], "navigation");

    // Verify manual state & manual layout node are preserved across re-scan.
    let orders_surf_id = orders_surf["id"].as_str().expect("orders surf id");
    let mut edited_orders: Surface =
        serde_json::from_value(orders_surf.clone()).expect("deserialize surface");
    edited_orders.states.empty = routeloom_model::StateCoverage::Covered;
    assert_eq!(
        send(
            &router,
            authed_req(
                Method::PUT,
                &format!("/api/surfaces/{orders_surf_id}"),
                Some(json!(edited_orders))
            ),
        )
        .await
        .0,
        StatusCode::OK
    );

    let mut layout = state.store.load_snapshot().expect("snapshot").layout;
    let orders_eid = EntityId::from(edited_orders.id.clone());
    assert!(layout.nodes.contains_key(&orders_eid));
    layout.nodes.get_mut(&orders_eid).unwrap().x = 777.0;
    layout.nodes.get_mut(&orders_eid).unwrap().y = 888.0;
    assert_eq!(
        send(
            &router,
            authed_req(Method::PUT, "/api/layout", Some(json!(layout))),
        )
        .await
        .0,
        StatusCode::OK
    );

    // 3. Second scan --apply is strictly idempotent and preserves manual edits.
    let (status, _, second) = send(
        &router,
        authed_req(Method::POST, "/api/scan?apply=true", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let s2 = &second["apply_summary"];
    assert_eq!(s2["surfaces_created"], 0);
    assert_eq!(s2["surfaces_updated"], 0);
    assert_eq!(s2["edges_wired"], 0);
    assert_eq!(s2["objects_created"], 0);
    assert_eq!(s2["objects_updated"], 0);
    assert_eq!(s2["roles_proposed"], 0);
    assert_eq!(s2["layout_placed"], 0);

    let (_, _, graph_after) = send(&router, authed_req(Method::GET, "/api/graph", None)).await;
    let orders_after = graph_after["surfaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == orders_surf_id)
        .expect("orders after");
    assert_eq!(orders_after["states"]["empty"], "covered");
    assert_eq!(
        graph_after["layout"]["nodes"][orders_surf_id]["x"],
        json!(777.0)
    );
    assert_eq!(
        graph_after["layout"]["nodes"][orders_surf_id]["y"],
        json!(888.0)
    );

    // 4. Ingestion pack endpoint responds cleanly within budget.
    let (status, _, ing_pack) = send(
        &router,
        authed_req(Method::GET, "/api/packs/ingestion", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(ing_pack["estimated_tokens"].as_u64().unwrap() <= 3000);
    assert!(ing_pack["pending_persona_drafts"].as_u64().unwrap() >= 2);
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn proposal_patches_create_persona_rule_scenario_and_hydrate_rls() {
    let (_dir, _state, router) = setup_repo();

    let s1 = make_surface("surf_01j9srf0000000000000000301", "Orders", None);
    send(
        &router,
        authed_req(Method::POST, "/api/surfaces", Some(json!(s1))),
    )
    .await;

    let mut obj = make_object("obj_01j90bj0000000000000000301", "Orders", BTreeMap::new());
    obj.table_name = Some("orders".to_owned());
    obj.rls_enabled = Some(true);
    obj.raw_policies = vec![routeloom_model::SqlPolicySummary {
        name: "orders_manager_rw".to_owned(),
        sql_roles: vec!["authenticated".to_owned()],
        app_roles: vec!["manager".to_owned()],
        commands: RlsPermissions {
            read: true,
            create: true,
            update: false,
            delete: false,
        },
    }];
    send(
        &router,
        authed_req(Method::POST, "/api/objects", Some(json!(obj))),
    )
    .await;

    // Older PUT payload omitting table_name/rls_enabled/raw_policies preserves them.
    let mut legacy_payload = json!(obj);
    legacy_payload.as_object_mut().unwrap().remove("table_name");
    legacy_payload
        .as_object_mut()
        .unwrap()
        .remove("rls_enabled");
    legacy_payload
        .as_object_mut()
        .unwrap()
        .remove("raw_policies");
    legacy_payload["description"] = json!("Updated description");
    let (status, _, updated_obj) = send(
        &router,
        authed_req(
            Method::PUT,
            &format!("/api/objects/{}", obj.id),
            Some(legacy_payload),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated_obj["table_name"], "orders");
    assert_eq!(updated_obj["rls_enabled"], true);
    assert_eq!(updated_obj["raw_policies"].as_array().unwrap().len(), 1);

    // Accept CreatePersona proposal -> creates Persona AND hydrates object RLS matrix.
    let persona_prop = json!({
        "author": "scanner-sql",
        "lens": ProposalLens::Security,
        "kind": ProposalKind::PersonaDraft,
        "target_ref": ProposalTargetRef::default(),
        "title": "Persona Manager",
        "rationale": "Discovered in SQL",
        "patch": ProposalPatch::CreatePersona {
            name: "Manager".to_owned(),
            role: "manager".to_owned(),
            plan: "pro".to_owned(),
            context: "Manages orders".to_owned(),
        }
    });
    let (status, _, p_created) = send(
        &router,
        authed_req(Method::POST, "/api/proposals", Some(persona_prop)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let p_id = p_created["id"].as_str().unwrap();
    assert_eq!(
        send(
            &router,
            authed_req(Method::POST, &format!("/api/proposals/{p_id}/accept"), None),
        )
        .await
        .0,
        StatusCode::OK
    );

    let (_, _, personas) = send(&router, authed_req(Method::GET, "/api/personas", None)).await;
    let manager_id = personas[0]["id"].as_str().expect("manager id");
    let (_, _, objects) = send(&router, authed_req(Method::GET, "/api/objects", None)).await;
    assert_eq!(objects[0]["rls_matrix"][manager_id]["read"], true);
    assert_eq!(objects[0]["rls_matrix"][manager_id]["create"], true);
    assert_eq!(objects[0]["rls_matrix"][manager_id]["delete"], false);

    // Accept CreateBusinessRule and CreateScenario proposals.
    let rule_prop = json!({
        "author": "mcp:test",
        "lens": ProposalLens::Security,
        "kind": ProposalKind::RuleDraft,
        "target_ref": ProposalTargetRef::default(),
        "title": "Rule RM-301",
        "rationale": "Business invariant",
        "patch": ProposalPatch::CreateBusinessRule {
            code: "RM-301".to_owned(),
            title: "Orders require positive total".to_owned(),
            statement: "Total cents must exceed zero.".to_owned(),
            severity: RuleSeverity::Must,
            object_id: Some(obj.id.clone()),
            surface_ids: vec![s1.id.clone()],
        }
    });
    let (_, _, r_created) = send(
        &router,
        authed_req(Method::POST, "/api/proposals", Some(rule_prop)),
    )
    .await;
    assert_eq!(
        send(
            &router,
            authed_req(
                Method::POST,
                &format!(
                    "/api/proposals/{}/accept",
                    r_created["id"].as_str().unwrap()
                ),
                None
            ),
        )
        .await
        .0,
        StatusCode::OK
    );

    let scen_prop = json!({
        "author": "mcp:test",
        "lens": ProposalLens::Simulator,
        "kind": ProposalKind::ScenarioDraft,
        "target_ref": ProposalTargetRef::default(),
        "title": "Scenario SC-301",
        "rationale": "Core flow",
        "patch": ProposalPatch::CreateScenario {
            code: "SC-301".to_owned(),
            title: "Review orders".to_owned(),
            goal: "Check pending orders".to_owned(),
            persona_id: Some(manager_id.parse().unwrap()),
            steps: vec![ScenarioStep {
                surface_id: s1.id.clone(),
                state: SurfaceStateKey::Normal,
                action: "Open orders list".to_owned(),
                expected_outcome: "Orders visible".to_owned(),
                friction_note: None,
            }],
        }
    });
    let (_, _, sc_created) = send(
        &router,
        authed_req(Method::POST, "/api/proposals", Some(scen_prop)),
    )
    .await;
    assert_eq!(
        send(
            &router,
            authed_req(
                Method::POST,
                &format!(
                    "/api/proposals/{}/accept",
                    sc_created["id"].as_str().unwrap()
                ),
                None
            ),
        )
        .await
        .0,
        StatusCode::OK
    );

    let (_, _, rules) = send(&router, authed_req(Method::GET, "/api/rules", None)).await;
    assert_eq!(rules.as_array().unwrap().len(), 1);
    let (_, _, scenarios) = send(&router, authed_req(Method::GET, "/api/scenarios", None)).await;
    assert_eq!(scenarios.as_array().unwrap().len(), 1);

    // Direct POST /api/personas also hydrates RLS matrix.
    let direct_persona = Persona {
        id: "pers_01j9prs0000000000000000399".parse().unwrap(),
        name: "Manager 2".to_owned(),
        role: "manager".to_owned(),
        plan: "team".to_owned(),
        context: String::new(),
        frequency: UsageFrequency::Daily,
        tech_comfort: TechComfort::High,
        error_cost: ErrorCost::Low,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_access: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };
    assert_eq!(
        send(
            &router,
            authed_req(Method::POST, "/api/personas", Some(json!(direct_persona))),
        )
        .await
        .0,
        StatusCode::OK
    );
    let (_, _, objects_after) = send(&router, authed_req(Method::GET, "/api/objects", None)).await;
    assert_eq!(
        objects_after[0]["rls_matrix"][direct_persona.id.as_str()]["read"],
        true
    );

    // GET /api/compile?only_gaps=true works cleanly and filters protected objects.
    let (status, _, full_bundle) =
        send(&router, authed_req(Method::GET, "/api/compile", None)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, gap_bundle) = send(
        &router,
        authed_req(Method::GET, "/api/compile?only_gaps=true", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        gap_bundle["spec_markdown"].as_str().unwrap().len()
            <= full_bundle["spec_markdown"].as_str().unwrap().len()
    );
}

#[tokio::test]
async fn page_ia_endpoints_and_update_wireframe_proposal_roundtrip() {
    let (_dir, _state, router) = setup_repo();

    let mut s1 = make_surface("surf_01j9srf0000000000000000401", "Invoices", None);
    s1.fidelity = Fidelity::Intention;
    s1.refresh_rev_hash().expect("refresh");
    let initial_rev = s1.rev_hash.clone();

    let s2 = make_surface("surf_01j9srf0000000000000000402", "Invoice Detail", None);
    let obj = make_object("obj_01j90bj0000000000000000401", "Invoice", BTreeMap::new());
    let persona = Persona {
        id: "pers_01j9prs0000000000000000401".parse().unwrap(),
        name: "Viewer".to_owned(),
        role: "viewer".to_owned(),
        plan: "free".to_owned(),
        context: String::new(),
        frequency: UsageFrequency::Occasional,
        tech_comfort: TechComfort::Medium,
        error_cost: ErrorCost::Low,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_access: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };

    s1.object_refs.push(obj.id.clone());
    s1.refresh_rev_hash().expect("refresh");

    for (path, body) in [
        ("/api/surfaces", json!(s1)),
        ("/api/surfaces", json!(s2)),
        ("/api/objects", json!(obj)),
        ("/api/personas", json!(persona)),
    ] {
        assert_eq!(
            send(&router, authed_req(Method::POST, path, Some(body)))
                .await
                .0,
            StatusCode::OK
        );
    }

    // 404 on unknown surface ID for both page-ia endpoints.
    let missing = "surf_01j9srf0000000000000000499";
    assert_eq!(
        send(
            &router,
            authed_req(
                Method::GET,
                &format!("/api/surfaces/{missing}/page-ia"),
                None
            ),
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(
            &router,
            authed_req(Method::GET, &format!("/api/packs/page-ia/{missing}"), None),
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );

    // 200 on existing surface for page-ia blueprint and pack (<= 2500 tokens).
    let (status, _, bp) = send(
        &router,
        authed_req(
            Method::GET,
            &format!("/api/surfaces/{}/page-ia", s1.id),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bp["surface_id"], s1.id.as_str());
    assert!(bp["proposed_blocks"].is_array());

    let (status, _, pack) = send(
        &router,
        authed_req(Method::GET, &format!("/api/packs/page-ia/{}", s1.id), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pack["surface_id"], s1.id.as_str());
    assert!(pack["estimated_tokens"].as_u64().expect("tokens") <= 2500);

    assert_wireframe_proposal_validation(&router, &s1).await;
    assert_wireframe_proposal_accept(&router, &s1, &s2, &obj, &persona, &initial_rev).await;
}

async fn assert_wireframe_proposal_validation(router: &axum::Router, s1: &Surface) {
    // Validation rejects empty blocks and empty block label with 400.
    let empty_blocks_prop = json!({
        "author": "mcp:test",
        "lens": ProposalLens::Ergonomics,
        "kind": ProposalKind::WireframeProposal,
        "target_ref": { "surface_id": s1.id },
        "title": "Empty wireframe",
        "rationale": "Should be rejected",
        "patch": ProposalPatch::UpdateWireframe {
            surface_id: s1.id.clone(),
            archetype: Some(SurfaceArchetype::BulkList),
            blocks: Vec::new(),
        }
    });
    assert_eq!(
        send(
            router,
            authed_req(Method::POST, "/api/proposals", Some(empty_blocks_prop)),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    let empty_label_prop = json!({
        "author": "mcp:test",
        "lens": ProposalLens::Ergonomics,
        "kind": ProposalKind::WireframeProposal,
        "target_ref": { "surface_id": s1.id },
        "title": "Blank label wireframe",
        "rationale": "Should be rejected",
        "patch": ProposalPatch::UpdateWireframe {
            surface_id: s1.id.clone(),
            archetype: Some(SurfaceArchetype::BulkList),
            blocks: vec![WireframeBlock {
                block_type: "header".to_owned(),
                label: "   ".to_owned(),
                intent: "Invalid".to_owned(),
                priority: ReadingPriority::P1,
                constraint: None,
                placement: None,
                target_surface_id: None,
                graph_refs: Vec::new(),
                hidden_for_personas: Vec::new(),
            }],
        }
    });
    assert_eq!(
        send(
            router,
            authed_req(Method::POST, "/api/proposals", Some(empty_label_prop)),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
}

async fn assert_wireframe_proposal_accept(
    router: &axum::Router,
    s1: &Surface,
    s2: &Surface,
    obj: &DomainObject,
    persona: &Persona,
    initial_rev: &RevHash,
) {
    // Accept valid UpdateWireframe proposal -> promotes Intention -> Wireframe and persists metadata.
    let valid_prop = json!({
        "author": "mcp:test",
        "lens": ProposalLens::Ergonomics,
        "kind": ProposalKind::WireframeProposal,
        "target_ref": { "surface_id": s1.id },
        "title": "Invoice list IA wireframe",
        "rationale": "Prioritize P1 table and CTA",
        "patch": ProposalPatch::UpdateWireframe {
            surface_id: s1.id.clone(),
            archetype: Some(SurfaceArchetype::BulkList),
            blocks: vec![WireframeBlock {
                block_type: "data_table".to_owned(),
                label: "Invoices table".to_owned(),
                intent: "Scan statuses and totals".to_owned(),
                priority: ReadingPriority::P1,
                constraint: Some("max 5 columns".to_owned()),
                placement: Some("main".to_owned()),
                target_surface_id: Some(s2.id.clone()),
                graph_refs: vec![EntityId::from(obj.id.clone())],
                hidden_for_personas: vec![persona.id.clone()],
            }],
        }
    });
    let (status, _, created) = send(
        router,
        authed_req(Method::POST, "/api/proposals", Some(valid_prop)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let prop_id = created["id"].as_str().expect("proposal id");

    assert_eq!(
        send(
            router,
            authed_req(
                Method::POST,
                &format!("/api/proposals/{prop_id}/accept"),
                None,
            ),
        )
        .await
        .0,
        StatusCode::OK
    );

    let (_, _, graph) = send(router, authed_req(Method::GET, "/api/graph", None)).await;
    let persisted = graph["surfaces"]
        .as_array()
        .expect("surfaces")
        .iter()
        .find(|s| s["id"] == s1.id.as_str())
        .expect("persisted surface");
    assert_eq!(persisted["fidelity"], "wireframe");
    assert_eq!(persisted["archetype"], "bulk_list");
    assert_ne!(persisted["rev_hash"].as_str(), Some(initial_rev.as_str()));

    let block = &persisted["wireframe"]["blocks"][0];
    assert_eq!(block["label"], "Invoices table");
    assert_eq!(block["placement"], "main");
    assert_eq!(block["target_surface_id"], s2.id.as_str());
    assert_eq!(block["graph_refs"], json!([obj.id.as_str()]));
    assert_eq!(block["hidden_for_personas"], json!([persona.id.as_str()]));
}

#[tokio::test]
async fn delete_surface_and_decision_remove_entities_and_layout() {
    let (_dir, state, router) = setup_repo();
    let dec = make_decision("dec_01j9d100000000000000000001", "DEC-900", "Temp");
    let surf = make_surface("surf_01j9d100000000000000000001", "Temp Page", Some(&dec));
    let mut d = dec.clone();
    let mut s = surf.clone();
    state.store.save_decision(&mut d).expect("save dec");
    state.store.save_surface(&mut s).expect("save surf");
    state.reload_graph().expect("reload");
    let router = &router;

    let (st_surf, _, _) = send(
        router,
        authed_req(Method::DELETE, &format!("/api/surfaces/{}", surf.id), None),
    )
    .await;
    assert_eq!(st_surf, StatusCode::OK);

    let (st_dec, _, _) = send(
        router,
        authed_req(Method::DELETE, &format!("/api/decisions/{}", dec.id), None),
    )
    .await;
    assert_eq!(st_dec, StatusCode::OK);

    let (_, _, graph) = send(router, authed_req(Method::GET, "/api/graph", None)).await;
    assert_eq!(graph["surfaces"].as_array().expect("surfaces").len(), 0);
    assert_eq!(graph["decisions"].as_array().expect("decisions").len(), 0);
}

#[tokio::test]
async fn readiness_feature_contract_and_canvas_notes_roundtrip() {
    let (_dir, state, router) = setup_repo();

    let mut v1 = make_surface("surf_01j9fc00000000000000000101", "Billing", None);
    v1.zone = Some("app".to_owned());
    v1.summary = "Manage billing subscriptions".to_owned();
    v1.code_binding = Some(routeloom_model::CodeBinding {
        route_pattern: "/app/billing".to_owned(),
        entry_file: "app/billing/page.tsx".parse().expect("entry"),
        fingerprint: "11111111".to_owned(),
        origin: routeloom_model::BindingOrigin::ScannerNextjs,
        confidence: routeloom_model::BindingConfidence::Exact,
    });

    let mut v2 = make_surface("surf_01j9fc00000000000000000102", "Billing V2", None);
    v2.zone = Some("app/v2".to_owned());
    v2.summary = "Discovered route /app/v2/billing".to_owned();
    v2.replaces_surface_id = Some(v1.id.clone());
    v2.code_binding = Some(routeloom_model::CodeBinding {
        route_pattern: "/app/v2/billing".to_owned(),
        entry_file: "app/v2/billing/page.tsx".parse().expect("entry"),
        fingerprint: "22222222".to_owned(),
        origin: routeloom_model::BindingOrigin::ScannerNextjs,
        confidence: routeloom_model::BindingConfidence::Exact,
    });

    state.store.save_surface(&mut v1).expect("save v1");
    state.store.save_surface(&mut v2).expect("save v2");
    state.reload_graph().expect("reload");

    // GET /api/readiness returns both zones with scores and parity avg.
    let (status, _, readiness) =
        send(&router, authed_req(Method::GET, "/api/readiness", None)).await;
    assert_eq!(status, StatusCode::OK);
    let zones = readiness.as_array().expect("zones array");
    assert_eq!(zones.len(), 2);
    let app_zone = zones.iter().find(|z| z["zone"] == "app").expect("app");
    assert_eq!(app_zone["intent_covered"], 1);
    assert!(app_zone["parity_avg"].is_number());
    let v2_zone = zones
        .iter()
        .find(|z| z["zone"] == "app/v2")
        .expect("app/v2");
    assert_eq!(v2_zone["intent_covered"], 0);

    // GET /api/feature-contract?zone=app/v2 handles slash in zone cleanly.
    let (status, _, contract) = send(
        &router,
        authed_req(Method::GET, "/api/feature-contract?zone=app%2Fv2", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(contract["zone"], "app/v2");
    assert_eq!(contract["surface_count"], 1);
    assert!(contract["markdown"]
        .as_str()
        .expect("md")
        .contains("Billing V2"));

    // Unknown zone returns 404.
    let (status, _, _) = send(
        &router,
        authed_req(Method::GET, "/api/feature-contract?zone=missing", None),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // PUT /api/layout persists CanvasNote sticky notes cleanly.
    let mut layout = CanvasLayout::default();
    layout.notes.push(routeloom_model::CanvasNote {
        id: "note_1".to_owned(),
        x: 50.0,
        y: 80.0,
        text: "Check empty state".to_owned(),
        color: "#fef08a".to_owned(),
        zone: Some("app/v2".to_owned()),
        created_at: "2026-12-24T08:30:00Z".to_owned(),
    });
    let (status, _, saved) = send(
        &router,
        authed_req(Method::PUT, "/api/layout", Some(json!(layout))),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["notes"][0]["id"], "note_1");

    let (_, _, graph) = send(&router, authed_req(Method::GET, "/api/graph", None)).await;
    assert_eq!(graph["layout"]["notes"][0]["text"], "Check empty state");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn v05_preferences_wave_digests_zone_promote_sandbox_and_audit_lints() {
    let (dir, state, router) = setup_repo();

    // 1. GET/PUT /api/preferences persists off-repo without writing to .routeloom/.
    let (status, _, initial_prefs) =
        send(&router, authed_req(Method::GET, "/api/preferences", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(initial_prefs["guidance_profile"], "standard");

    let (status, _, updated_prefs) = send(
        &router,
        authed_req(
            Method::PUT,
            "/api/preferences",
            Some(json!({ "guidance_profile": "guided" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated_prefs["guidance_profile"], "guided");
    assert!(!dir.path().join(".routeloom/preferences.json").exists());

    // 2. Seed a Sandbox zone + an Existing surface + an object with an invalid lifecycle transition.
    let mut sandbox_surf = make_surface(
        "surf_01j9srf0000000000000000501",
        "Sandbox Experiment",
        None,
    );
    sandbox_surf.zone = Some("sandbox/lab".to_owned());
    sandbox_surf.status = SurfaceStatus::Sandbox;
    let mut active_surf = make_surface("surf_01j9srf0000000000000000502", "Active Billing", None);
    active_surf.zone = Some("billing".to_owned());
    active_surf.status = SurfaceStatus::Existing;
    let mut bad_obj = make_object("obj_01j90bj0000000000000000501", "Invoice", BTreeMap::new());
    bad_obj.table_name = Some("invoices".to_owned());
    bad_obj.lifecycle = Some(routeloom_model::ObjectLifecycle {
        initial_state: "draft".to_owned(),
        states: vec!["draft".to_owned(), "paid".to_owned()],
        terminal_states: vec!["paid".to_owned()],
        transitions: vec![routeloom_model::LifecycleTransition {
            from: "draft".to_owned(),
            to: "ghost_state".to_owned(),
            trigger: "Jump".to_owned(),
            allowed_roles: Vec::new(),
            rule_codes: Vec::new(),
            side_effects: Vec::new(),
        }],
    });
    active_surf.object_refs.push(bad_obj.id.clone());

    state
        .store
        .save_surface(&mut sandbox_surf)
        .expect("save sandbox");
    state
        .store
        .save_surface(&mut active_surf)
        .expect("save active");
    state.store.save_object(&mut bad_obj).expect("save object");
    state.reload_graph().expect("reload");

    // 3. Sandbox surface produces zero Warning/Error diagnostics; invalid lifecycle is flagged.
    let (status, _, check) = send(&router, authed_req(Method::GET, "/api/check", None)).await;
    assert_eq!(status, StatusCode::OK);
    let items = check["items"].as_array().expect("items");
    assert!(
        items
            .iter()
            .filter(|i| i["entity_id"] == sandbox_surf.id.as_str())
            .all(|i| i["severity"] == "info"),
        "expected only info diagnostics for sandbox surface, got: {items:?}"
    );
    assert!(items
        .iter()
        .any(|i| i["code"] == "lifecycle_invalid_transition"));

    // 4. GET /api/wave-digests returns risk-ranked zones including sandbox flag.
    let (status, _, digests) =
        send(&router, authed_req(Method::GET, "/api/wave-digests", None)).await;
    assert_eq!(status, StatusCode::OK);
    let digests_arr = digests.as_array().expect("digests array");
    let lab = digests_arr
        .iter()
        .find(|d| d["zone"] == "sandbox/lab")
        .expect("sandbox/lab digest");
    assert_eq!(lab["sandbox_count"], 1);
    assert_eq!(lab["risk_tier"], "sandbox");

    // 5. POST /api/zones/promote validates empty zone and promotes sandbox surfaces to existing.
    let (status, _, _) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/zones/promote",
            Some(json!({ "zone": "  " })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _, promoted) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/zones/promote",
            Some(json!({ "zone": "sandbox/lab" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(promoted["promoted_count"], 1);
    assert_eq!(promoted["surface_ids"][0], sandbox_surf.id.as_str());

    let (_, _, surfaces_after) =
        send(&router, authed_req(Method::GET, "/api/surfaces", None)).await;
    let promoted_surf = surfaces_after
        .as_array()
        .expect("surfaces")
        .iter()
        .find(|s| s["surface"]["id"] == sandbox_surf.id.as_str())
        .expect("promoted surface");
    assert_eq!(promoted_surf["surface"]["status"], "existing");

    // 6. GET /api/audit runs SQL Expand/Contract migration linter and cross-references impacted surfaces.
    let mig_dir = dir.path().join("supabase/migrations");
    std::fs::create_dir_all(&mig_dir).expect("mkdir migrations");
    std::fs::write(
        mig_dir.join("0001_drop.sql"),
        "ALTER TABLE public.invoices DROP COLUMN legacy_code;\n",
    )
    .expect("write migration");

    let (status, _, audit) = send(&router, authed_req(Method::GET, "/api/audit", None)).await;
    assert_eq!(status, StatusCode::OK);
    let lints = audit["migration_lints"]
        .as_array()
        .expect("migration_lints array");
    assert_eq!(lints.len(), 1);
    assert_eq!(lints[0]["kind"], "drop_column");
    assert_eq!(lints[0]["impacted_surface_ids"][0], active_surf.id.as_str());
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn v06_registries_dom_probe_signals_and_contract_injection() {
    let (_dir, state, router) = setup_repo();

    // 1. GET /api/design/registries returns 30+ curated registries including all 10 originals.
    let (status, _, registries) = send(
        &router,
        authed_req(Method::GET, "/api/design/registries", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let reg_arr = registries.as_array().expect("registries array");
    assert!(
        reg_arr.len() >= 30,
        "expected >= 30 registries, got {}",
        reg_arr.len()
    );
    assert!(
        reg_arr[0].get("installed").is_some(),
        "expected enriched `installed` boolean field"
    );
    for expected in [
        "shadcn/ui",
        "Magic UI",
        "Aceternity UI",
        "Motion Primitives",
        "Cult UI",
        "Motion (Framer Motion)",
        "GSAP",
        "Lenis",
        "React Three Fiber",
        "Spline",
    ] {
        assert!(
            reg_arr.iter().any(|r| r["name"] == expected),
            "missing registry `{expected}`"
        );
    }
    let first_reg: routeloom_model::ApprovedRegistryEntry =
        serde_json::from_value(reg_arr[0].clone()).expect("deserialize registry");
    assert_ne!(first_reg.install_cmd, "");
    assert_ne!(first_reg.js_weight_note, "");

    // 2. Seed surface (zone = field), persona with field_constraints, and living DesignContract.
    let mut surf = make_surface("surf_01j9srf0000000000000000601", "Tournee Mobile", None);
    surf.zone = Some("field".to_owned());
    let blocked_surf = make_surface("surf_01j9srf0000000000000000602", "Admin Panel", None);
    let mut blocked_surf = blocked_surf;
    blocked_surf.zone = Some("admin".to_owned());
    state.store.save_surface(&mut surf).expect("save surf");
    state
        .store
        .save_surface(&mut blocked_surf)
        .expect("save blocked surf");

    let mut tech = Persona {
        id: "pers_01j9prs0000000000000000601".parse().unwrap(),
        name: "Technicien terrain".to_owned(),
        role: "field_tech".to_owned(),
        plan: "pro".to_owned(),
        context: "Intervention chantier".to_owned(),
        frequency: UsageFrequency::Daily,
        tech_comfort: TechComfort::Low,
        error_cost: ErrorCost::High,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_access: BTreeMap::from([(
            blocked_surf.id.clone(),
            routeloom_model::PersonaAccessLevel::Blocked,
        )]),
        validated_refs: BTreeMap::new(),
        field_constraints: Some(routeloom_model::FieldConstraints {
            device: "smartphone-5.8in".to_owned(),
            environment: "extérieur plein soleil".to_owned(),
            network: "3G instable".to_owned(),
            time_pressure: "high".to_owned(),
            min_touch_target_px: 48,
            require_aaa_contrast: true,
            offline_retry_required: true,
        }),
    };
    state.store.save_persona(&mut tech).expect("save persona");

    let mut design = routeloom_model::DesignContract {
        theme_summary: "Contraste élevé terrain".to_owned(),
        source_files: Vec::new(),
        canonical_glossary: vec!["Tournée".to_owned(), "Bon d'intervention".to_owned()],
        anti_patterns: vec!["Carrousel auto".to_owned(), "Icône sans label".to_owned()],
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        tokens: Vec::new(),
        components: Vec::new(),
        approved_registries: vec![first_reg.clone()],
        expressiveness_by_zone: BTreeMap::from([(
            "field".to_owned(),
            routeloom_model::ExpressivenessLevel::Surgical,
        )]),
        motion_profile: Some(routeloom_model::MotionProfile {
            style: "crisp_tactile".to_owned(),
            duration_ms_min: 100,
            duration_ms_max: 220,
            prefers_reduced_motion_fallback: true,
            allow_3d_depth: false,
        }),
        art_direction: Some(routeloom_model::ArtDirectionBrief {
            door: "guided".to_owned(),
            selected_direction: "Atelier Industriel Lisible".to_owned(),
            rejected_directions: vec!["Glassmorphism sombre".to_owned()],
            calm_to_spectacular: 2,
            warm_to_surgical: 8,
            editorial_to_app: 9,
            reference_urls: vec!["https://example.org/ref".to_owned()],
            layer_layout: "stack_cards".to_owned(),
            layer_palette: "high_contrast_light".to_owned(),
            layer_motion: "reduced_crisp".to_owned(),
        }),
    };
    state.store.save_design(&mut design).expect("save design");
    state.reload_graph().expect("reload");

    // 3. POST /api/surfaces/{id}/dom-probe (default replace, then append via query and wrapper).
    let f1 = json!({
        "viewport": "390x844",
        "kind": "touch_target_small",
        "selector": ".btn-save",
        "severity": "error",
        "message": "32px < 48px"
    });
    let f2 = json!({
        "viewport": "390x844",
        "kind": "overflow_x",
        "selector": ".summary-table",
        "severity": "warning",
        "message": "Horizontal scroll detected"
    });
    let (status, _, updated) = send(
        &router,
        authed_req(
            Method::POST,
            &format!("/api/surfaces/{}/dom-probe", surf.id),
            Some(json!([f1])),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["dom_probe_findings"].as_array().unwrap().len(), 1);

    let (status, _, appended) = send(
        &router,
        authed_req(
            Method::POST,
            &format!("/api/surfaces/{}/dom-probe?replace=false", surf.id),
            Some(json!([f2])),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(appended["dom_probe_findings"].as_array().unwrap().len(), 2);

    // Wrapper object with replace: true replaces cleanly.
    let (status, _, replaced) = send(
        &router,
        authed_req(
            Method::POST,
            &format!("/api/surfaces/{}/dom-probe", surf.id),
            Some(json!({ "findings": [f1, f2], "replace": true })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replaced["dom_probe_findings"].as_array().unwrap().len(), 2);

    // 4. POST /api/surfaces/{id}/signals accepts single signal and array (upsert by id).
    let (status, _, sig_surf) = send(
        &router,
        authed_req(
            Method::POST,
            &format!("/api/surfaces/{}/signals", surf.id),
            Some(json!({
                "id": "sig_01",
                "source": "support",
                "severity": "high",
                "summary": "Bouton Enregistrer difficile à cliquer avec des gants",
                "count": 7
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sig_surf["signals"].as_array().unwrap().len(), 1);

    let (status, _, sig_surf2) = send(
        &router,
        authed_req(
            Method::POST,
            &format!("/api/surfaces/{}/signals", surf.id),
            Some(json!([
                {
                    "id": "sig_01",
                    "source": "support",
                    "severity": "high",
                    "summary": "Bouton Enregistrer difficile à cliquer avec des gants",
                    "count": 12
                },
                {
                    "id": "sig_02",
                    "source": "analytics",
                    "severity": "medium",
                    "summary": "Timeout 3G lors de la soumission",
                    "count": 4
                }
            ])),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sig_surf2["signals"].as_array().unwrap().len(), 2);
    assert_eq!(sig_surf2["signals"][0]["count"], 12);

    // 5. Verify page-contract injects FieldConstraints, signals, probes, and Living DA.
    let (status, _, page_contract) = send(
        &router,
        authed_req(
            Method::GET,
            &format!("/api/surfaces/{}/page-contract", surf.id),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let md = page_contract["markdown"].as_str().expect("page md");
    assert!(md.contains(">= 48 px"));
    assert!(md.contains("AAA"));
    assert!(md.contains("offline / 3G"));
    assert!(md.contains("Plafond P1"));
    assert!(md.contains("sig_01"));
    assert!(md.contains("touch_target_small"));
    assert!(md.contains("surgical"));
    assert!(md.contains("crisp_tactile"));
    assert!(md.contains(&first_reg.install_cmd));
    assert!(md.contains(&first_reg.js_weight_note));
    assert!(md.contains("Bon d'intervention"));
    assert!(md.contains("Carrousel auto"));
    assert!(md.contains("Atelier Industriel Lisible"));

    // 6. Verify feature-contract injects aggregated signals/probes, FieldConstraints, and DA.
    let (status, _, feat_contract) = send(
        &router,
        authed_req(Method::GET, "/api/feature-contract?zone=field", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let fmd = feat_contract["markdown"].as_str().expect("feature md");
    assert!(fmd.contains(">= 48 px"));
    assert!(fmd.contains("16")); // 12 + 4 signal occurrences
    assert!(fmd.contains("`2` anomalie(s)"));
    assert!(fmd.contains("surgical"));
    assert!(fmd.contains("Atelier Industriel Lisible"));

    // Blocked zone does NOT receive FieldConstraints from blocked persona.
    let (status, _, admin_contract) = send(
        &router,
        authed_req(Method::GET, "/api/feature-contract?zone=admin", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let amd = admin_contract["markdown"].as_str().expect("admin md");
    assert!(!amd.contains(">= 48 px"));
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn phase4_agent_ops_duel_slice_ratchet_and_contract_verify() {
    let (dir, state, router) = setup_repo();

    // 1. AgentOps starts empty and records runs off-repo.
    let (status, _, initial_ops) =
        send(&router, authed_req(Method::GET, "/api/agent-ops", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(initial_ops["total_runs"], 0);
    assert_eq!(initial_ops["one_shot_rate_pct"], 0);

    let (status, _, after_first) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/agent-ops/runs",
            Some(json!({
                "task_tier": "tier1_scoped",
                "target": "billing",
                "one_shot": true,
                "iterations": 1
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after_first["total_runs"], 1);
    assert_eq!(after_first["one_shot_count"], 1);
    assert_eq!(after_first["one_shot_rate_pct"], 100);
    assert!(state.agent_ops.path().ends_with("agent-ops.json"));
    assert!(
        !state.agent_ops.path().starts_with(dir.path()),
        "agent-ops.json must be persisted strictly off-repo"
    );

    let (status, _, after_second) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/agent-ops/runs",
            Some(json!({
                "task_tier": "tier2_multi_layer",
                "target": "billing",
                "one_shot": false,
                "iterations": 3,
                "failure_reason": "rls_missing"
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after_second["total_runs"], 2);
    assert_eq!(after_second["one_shot_rate_pct"], 50);
    assert_eq!(after_second["top_failure_reasons"][0], "rls_missing");
    assert_eq!(after_second["by_tier"]["tier1_scoped"], 1);
    assert_eq!(after_second["by_tier"]["tier2_multi_layer"], 1);

    // 2. Proposal Duel creates an active Decision with losing option in alternatives_rejected.
    let (status, _, bad_duel) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/proposals/duel",
            Some(json!({
                "title": "Cache strategy",
                "code": "ADR-099",
                "option_a_title": "In-memory",
                "option_a_statement": "Keep graph in RwLock",
                "option_b_title": "External Redis",
                "option_b_statement": "Sync via Redis",
                "winner": "c",
                "rationale": "invalid winner"
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(bad_duel["error"].as_str().is_some());

    let mut events_rx = state.events_tx.subscribe();
    let (status, _, duel_dec) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/proposals/duel",
            Some(json!({
                "title": "Cache strategy",
                "code": "ADR-099",
                "option_a_title": "In-memory",
                "option_a_statement": "Keep graph in RwLock",
                "option_b_title": "External Redis",
                "option_b_statement": "Sync via Redis",
                "winner": "a",
                "rationale": "Local-first zero-infra constraint"
            })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(duel_dec["status"], "active");
    assert_eq!(duel_dec["code"], "ADR-099");
    assert_eq!(duel_dec["statement"], "Keep graph in RwLock");
    assert_eq!(
        duel_dec["alternatives_rejected"][0],
        "External Redis: Sync via Redis"
    );
    let emitted = events_rx.try_recv().expect("GraphUpdated event emitted");
    assert_eq!(routeloom_server::event_name(&emitted), "graph.updated");

    // 3. Seed two surfaces in zone `billing` sharing an object, then verify /api/slice.
    let mut obj = make_object("obj_01j90000000000000000000701", "Invoice", BTreeMap::new());
    state.store.save_object(&mut obj).expect("save obj");

    let mut s1 = make_surface("surf_01j9srf0000000000000000701", "Invoices List", None);
    s1.zone = Some("billing".to_owned());
    s1.direct_object_refs = vec![obj.id.clone()];
    let mut s2 = make_surface("surf_01j9srf0000000000000000702", "Invoice Detail", None);
    s2.zone = Some("billing".to_owned());
    s2.direct_object_refs = vec![obj.id.clone()];
    state.store.save_surface(&mut s1).expect("save s1");
    state.store.save_surface(&mut s2).expect("save s2");
    state.reload_graph().expect("reload");

    let (status, _, slice_plan) = send(
        &router,
        authed_req(Method::GET, "/api/slice?zone=billing", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(slice_plan["zone"], "billing");
    assert_eq!(slice_plan["total_surfaces"], 2);
    assert_ne!(slice_plan["waves"].as_array().unwrap().len(), 0);

    // 4. Verify /api/ratchet?base=HEAD works cleanly even without a Git snapshot.
    let (status, _, ratchet) = send(
        &router,
        authed_req(Method::GET, "/api/ratchet?base=HEAD", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ratchet["base_ref"], "HEAD");
    assert!(ratchet["passed"].is_boolean());
    assert!(ratchet["markdown"].as_str().is_some());

    // 5. Verify /api/contracts/verify for both surface ID and zone name.
    let (status, _, page_contract) = send(
        &router,
        authed_req(
            Method::GET,
            &format!("/api/surfaces/{}/page-contract", s1.id),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let current_hash = page_contract["contract_hash"]
        .as_str()
        .expect("contract_hash");
    assert_ne!(current_hash, "");

    let (status, _, verify_ok) = send(
        &router,
        authed_req(
            Method::GET,
            &format!(
                "/api/contracts/verify?target={}&base_hash={current_hash}",
                s1.id
            ),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(verify_ok["up_to_date"], true);

    let (status, _, verify_stale) = send(
        &router,
        authed_req(
            Method::GET,
            "/api/contracts/verify?target=billing&base_hash=deadbeef00000000",
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(verify_stale["up_to_date"], false);
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn phase5_tracker_providers_and_multi_tracker_sync() {
    let (dir, state, router) = setup_repo();

    // Seed a rule + surface + one existing Linear link so sync plans split to_create / to_update.
    let s1 = make_surface("surf_01j9srf0000000000000000801", "Checkout", None);
    send(
        &router,
        authed_req(Method::POST, "/api/surfaces", Some(json!(s1))),
    )
    .await;
    let obj = make_object("obj_01j90000000000000000000801", "Order", BTreeMap::new());
    send(
        &router,
        authed_req(Method::POST, "/api/objects", Some(json!(obj))),
    )
    .await;
    let rule = make_rule(
        "rm_01j9rm00000000000000000801",
        "RM-801",
        Some(obj.id.clone()),
        vec![s1.id.clone()],
    );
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
                "entity_id": rule.id,
                "provider": TrackerProvider::Linear,
                "ticket_key": "LIN-801",
                "title": "Existing rule ticket",
                "layer": "back",
                "status": TrackerTicketStatus::InProgress
            })),
        ),
    )
    .await;

    // 1. GET /api/tracker/providers lists Linear, GitHub Issues, and Jira cleanly.
    let (status, _, providers) = send(
        &router,
        authed_req(Method::GET, "/api/tracker/providers", None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let list = providers.as_array().expect("providers array");
    assert_eq!(list.len(), 3);
    let ids: Vec<&str> = list.iter().filter_map(|p| p["id"].as_str()).collect();
    assert_eq!(ids, vec!["linear", "github", "jira"]);
    assert!(list.iter().all(|p| p["supports_dry_run"] == true));
    assert!(list.iter().all(|p| p["live_write_available"] == false));

    // 2. POST /api/tracker/sync defaults to dry_run: true and splits to_create / to_update.
    let (status, _, linear_sync) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/tracker/sync",
            Some(json!({ "provider": "linear" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(linear_sync["plan"]["provider"], "linear");
    assert_eq!(linear_sync["plan"]["dry_run"], true);
    assert_eq!(linear_sync["live_executed"], false);
    assert_eq!(linear_sync["live_refused"], false);
    assert_eq!(linear_sync["payload"]["provider"], "linear");
    let to_update = linear_sync["plan"]["to_update"]
        .as_array()
        .expect("to_update");
    assert_ne!(to_update.len(), 0);
    assert!(to_update.iter().any(|l| l["ticket_key"] == "LIN-801"));

    // 3. GitHub Issues dry-run payload.
    let (status, _, gh_sync) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/tracker/sync",
            Some(json!({ "provider": "github", "dry_run": true })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(gh_sync["plan"]["provider"], "github");
    assert_eq!(gh_sync["plan"]["dry_run"], true);
    assert_eq!(gh_sync["payload"]["provider"], "github");
    assert_ne!(gh_sync["payload"]["issues"].as_array().unwrap().len(), 0);

    // 4. Jira with dry_run: false safely refuses live HTTP write on offline daemon.
    let (status, _, jira_sync) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/tracker/sync",
            Some(json!({ "provider": "jira", "dry_run": false })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(jira_sync["plan"]["provider"], "jira");
    assert_eq!(jira_sync["plan"]["dry_run"], true);
    assert_eq!(jira_sync["live_executed"], false);
    assert_eq!(jira_sync["live_refused"], true);
    assert!(jira_sync["notice"]
        .as_str()
        .expect("notice")
        .contains("--offline"));
    assert_eq!(jira_sync["payload"]["provider"], "jira");

    // 5. Invalid provider returns 400.
    let (status, _, _) = send(
        &router,
        authed_req(
            Method::POST,
            "/api/tracker/sync",
            Some(json!({ "provider": "unknown-tracker" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 6. --no-ai daemon (with offline=false) also refuses live write with explicit notice.
    let no_ai_data_dir = TempDir::new().expect("no-ai data dir");
    let no_ai_state = Arc::new(
        AppState::new_with_data_dir(
            state.store.clone(),
            4747,
            "deadbeef-token".to_owned(),
            false,
            true,
            Some(no_ai_data_dir.path().to_path_buf()),
        )
        .expect("no-ai state"),
    );
    let no_ai_router = build_router(no_ai_state);
    let (status, _, no_ai_resp) = send(
        &no_ai_router,
        authed_req(
            Method::POST,
            "/api/tracker/sync",
            Some(json!({ "provider": "linear", "dry_run": false })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(no_ai_resp["live_executed"], false);
    assert_eq!(no_ai_resp["live_refused"], true);
    assert!(no_ai_resp["notice"]
        .as_str()
        .expect("notice")
        .contains("--no-ai"));

    let _ = dir;
}
