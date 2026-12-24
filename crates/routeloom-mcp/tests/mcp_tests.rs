use std::fs;
use std::time::Duration;

use routeloom_mcp::{McpMode, McpServer, MAX_REQUEST_BYTES};
use routeloom_server::{spawn_server, ServerConfig};
use routeloom_store::RepoStore;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

fn init_fixture_repo() -> TempDir {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "MCP test").expect("init");
    dir
}

fn parse_resp(raw: Option<String>) -> Value {
    let text = raw.expect("expected JSON-RPC response");
    serde_json::from_str(&text).expect("valid JSON-RPC response")
}

#[tokio::test]
async fn mcp_lists_tools_per_mode_and_enforces_security_limits() {
    let dir = init_fixture_repo();

    // ReadOnly mode exposes 12 tools and blocks propose_change.
    let mut ro = McpServer::new(dir.path(), McpMode::ReadOnly);
    let list_ro = parse_resp(
        ro.handle_line(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string())
            .await,
    );
    assert_eq!(
        list_ro["result"]["tools"].as_array().expect("tools").len(),
        15
    );

    let blocked = parse_resp(
        ro.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "propose_change",
                    "arguments": {
                        "lens": "ergonomics",
                        "kind": "finding",
                        "title": "Blocked",
                        "rationale": "ReadOnly must deny",
                        "patch": { "op": "add_finding", "message": "nope" }
                    }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(blocked["error"]["code"], -32602);

    // Propose mode exposes 16 tools and rejects oversized / unknown fields / invalid off_app patch.
    let mut rw = McpServer::new(dir.path(), McpMode::Propose).with_rate_limit(3);
    let propose_tools = parse_resp(
        rw.handle_line(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string())
            .await,
    );
    assert_eq!(
        propose_tools["result"]["tools"]
            .as_array()
            .expect("tools")
            .len(),
        16
    );

    let unknown = parse_resp(
        rw.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "read_macro_index",
                    "arguments": { "evil": true }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(unknown["error"]["code"], -32602);

    let bad_off_app = parse_resp(
        rw.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "propose_change",
                    "arguments": {
                        "lens": "explorer",
                        "kind": "ghost_surface",
                        "title": "Welcome email",
                        "rationale": "Missing channel",
                        "patch": {
                            "op": "create_surface",
                            "title": "Welcome email",
                            "kind": "off_app"
                        }
                    }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(bad_off_app["error"]["code"], -32602);

    // Oversized line (> 64 KiB) rejected with -32600.
    let huge = "a".repeat(MAX_REQUEST_BYTES + 10);
    let err_huge = parse_resp(rw.handle_line(&huge).await);
    assert_eq!(err_huge["error"]["code"], -32600);

    // Rate limit triggered on 5th call within minute.
    let limited = parse_resp(
        rw.handle_line(&json!({"jsonrpc":"2.0","id":5,"method":"ping"}).to_string())
            .await,
    );
    assert_eq!(limited["error"]["code"], -32029);
}

#[tokio::test]
async fn mcp_standalone_mode_writes_only_to_local_proposals() {
    let dir = init_fixture_repo();
    let mut mcp = McpServer::new(dir.path(), McpMode::Propose);

    let resp = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "propose_change",
                    "arguments": {
                        "lens": "ergonomics",
                        "kind": "finding",
                        "title": "Add empty state",
                        "rationale": "User clarity",
                        "patch": { "op": "add_finding", "message": "Show CTA" }
                    }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(resp["result"]["isError"], false);

    let rl = dir.path().join(".routeloom");
    assert_eq!(
        fs::read_dir(rl.join("decisions"))
            .expect("decisions dir")
            .count(),
        0
    );
    assert_eq!(
        fs::read_dir(rl.join("surfaces"))
            .expect("surfaces dir")
            .count(),
        0
    );
    assert_eq!(
        fs::read_dir(rl.join("local/proposals"))
            .expect("local proposals dir")
            .count(),
        1
    );
}

#[tokio::test]
async fn mcp_bridge_relays_to_live_daemon_and_emits_sse_proposal_added() {
    let dir = init_fixture_repo();
    let mut cfg = ServerConfig::new(dir.path());
    cfg.port = 0;
    let running = spawn_server(cfg).await.expect("spawn daemon");

    // Subscribe to live SSE stream before issuing propose_change via MCP.
    let mut stream = TcpStream::connect(running.addr).await.expect("connect sse");
    let sse_req = format!(
        "GET /api/events HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-RouteLoom-Token: {}\r\nConnection: close\r\n\r\n",
        running.addr.port(),
        running.token
    );
    stream.write_all(sse_req.as_bytes()).await.expect("sse req");

    let mut mcp = McpServer::new(dir.path(), McpMode::Propose);
    let prop_resp = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 42,
                "method": "tools/call",
                "params": {
                    "name": "propose_change",
                    "arguments": {
                        "lens": "ergonomics",
                        "kind": "finding",
                        "title": "Live bridged proposal",
                        "rationale": "Should stream via SSE",
                        "patch": { "op": "add_finding", "message": "Live!" }
                    }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(prop_resp["result"]["isError"], false);
    let prop_id = prop_resp["result"]["structuredContent"]["id"]
        .as_str()
        .expect("proposal id");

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
                if collected.contains("proposal.added") && collected.contains(prop_id) {
                    break;
                }
            }
            () = &mut deadline => break,
        }
    }

    drop(reader);
    assert!(
        collected.contains("event: proposal.added") && collected.contains(prop_id),
        "expected live SSE proposal.added for {prop_id}, got: {collected}"
    );

    running.shutdown().await.expect("shutdown");
}

async fn call_propose(
    mcp: &mut McpServer,
    id: u64,
    lens: &str,
    kind: &str,
    title: &str,
    patch: Value,
) -> Value {
    parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": {
                    "name": "propose_change",
                    "arguments": {
                        "lens": lens,
                        "kind": kind,
                        "title": title,
                        "rationale": "Draft validation test",
                        "patch": patch
                    }
                }
            })
            .to_string(),
        )
        .await,
    )
}

#[tokio::test]
async fn mcp_read_ingestion_pack_and_draft_patch_validation() {
    let dir = init_fixture_repo();
    let mut mcp = McpServer::new(dir.path(), McpMode::Propose);

    let pack_resp = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "read_ingestion_pack",
                    "arguments": {}
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(pack_resp["result"]["isError"], false);
    assert!(pack_resp["result"]["structuredContent"]["estimated_tokens"]
        .as_u64()
        .is_some());
    assert!(pack_resp["result"]["structuredContent"]["zones"].is_array());

    // Invalid CreatePersona, CreateBusinessRule, and CreateScenario patches are rejected.
    for (id, lens, kind, title, patch) in [
        (
            2,
            "explorer",
            "persona_draft",
            "Bad persona",
            json!({ "op": "create_persona", "name": "Admin", "role": "   " }),
        ),
        (
            3,
            "security",
            "rule_draft",
            "Bad rule",
            json!({ "op": "create_business_rule", "code": "RM-001", "title": "Rule", "statement": "" }),
        ),
        (
            4,
            "simulator",
            "scenario_draft",
            "Bad scenario",
            json!({ "op": "create_scenario", "code": "", "title": "Checkout" }),
        ),
    ] {
        let err_resp = call_propose(&mut mcp, id, lens, kind, title, patch).await;
        assert_eq!(
            err_resp["error"]["code"], -32602,
            "expected -32602 for invalid {kind}"
        );
    }

    // Valid CreatePersona, CreateBusinessRule, and CreateScenario succeed.
    for (id, kind, title, patch) in [
        (
            5,
            "persona_draft",
            "Owner persona",
            json!({ "op": "create_persona", "name": "Owner", "role": "owner" }),
        ),
        (
            6,
            "rule_draft",
            "Billing rule",
            json!({
                "op": "create_business_rule",
                "code": "RM-010",
                "title": "Billing lock",
                "statement": "Only owners can cancel plans."
            }),
        ),
        (
            7,
            "scenario_draft",
            "Upgrade flow",
            json!({ "op": "create_scenario", "code": "SC-010", "title": "Upgrade to Pro" }),
        ),
    ] {
        let ok_resp = call_propose(&mut mcp, id, "explorer", kind, title, patch).await;
        assert_eq!(
            ok_resp["result"]["isError"], false,
            "expected ok for {kind}"
        );
    }
}

fn seed_orders_surface(store: &RepoStore) -> routeloom_model::Surface {
    use std::collections::BTreeMap;

    use chrono::{TimeZone, Utc};
    use routeloom_model::{
        Fidelity, RevHash, Surface, SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus,
    };

    let now = Utc
        .with_ymd_and_hms(2026, 12, 23, 12, 0, 0)
        .single()
        .expect("timestamp");
    let mut surface = Surface {
        id: "surf_01j9srf0000000000000000801"
            .parse::<SurfaceId>()
            .expect("surface id"),
        title: "Orders".to_owned(),
        summary: "Orders list".to_owned(),
        kind: SurfaceKind::Page,
        channel: None,
        fidelity: Fidelity::Intention,
        status: SurfaceStatus::Existing,
        archetype: None,
        zone: None,
        external_entry: true,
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
        created_at: now,
        updated_at: now,
        rev_hash: "00000000".parse::<RevHash>().expect("rev hash"),
    };
    store.save_surface(&mut surface).expect("save surface");
    surface
}

#[tokio::test]
async fn mcp_read_page_ia_pack_and_update_wireframe_validation() {
    let dir = init_fixture_repo();
    let store = RepoStore::new(dir.path());
    let surface = seed_orders_surface(&store);
    let mut mcp = McpServer::new(dir.path(), McpMode::Propose);

    let ia_resp = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "read_page_ia_pack",
                    "arguments": { "surface_id": surface.id.as_str() }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(ia_resp["result"]["isError"], false);
    assert_eq!(
        ia_resp["result"]["structuredContent"]["surface_title"],
        "Orders"
    );
    assert!(ia_resp["result"]["structuredContent"]["estimated_tokens"]
        .as_u64()
        .is_some());

    for (id, title, patch) in [
        (
            2,
            "Empty wireframe",
            json!({
                "op": "update_wireframe",
                "surface_id": surface.id.as_str(),
                "blocks": []
            }),
        ),
        (
            3,
            "Blank label",
            json!({
                "op": "update_wireframe",
                "surface_id": surface.id.as_str(),
                "blocks": [{
                    "block_type": "header",
                    "label": "   ",
                    "intent": "Top header",
                    "priority": "P1"
                }]
            }),
        ),
    ] {
        let err = call_propose(
            &mut mcp,
            id,
            "ergonomics",
            "wireframe_proposal",
            title,
            patch,
        )
        .await;
        assert_eq!(err["error"]["code"], -32602);
    }

    let valid = call_propose(
        &mut mcp,
        4,
        "ergonomics",
        "wireframe_proposal",
        "Orders wireframe",
        json!({
            "op": "update_wireframe",
            "surface_id": surface.id.as_str(),
            "archetype": "bulk_list",
            "blocks": [{
                "block_type": "header",
                "label": "Orders",
                "intent": "Top header",
                "priority": "P1"
            }]
        }),
    )
    .await;
    assert_eq!(valid["result"]["isError"], false);
}

#[tokio::test]
async fn mcp_bridge_relays_read_page_ia_pack_to_compact_pack_route() {
    let dir = init_fixture_repo();
    let store = RepoStore::new(dir.path());
    let surface = seed_orders_surface(&store);

    let mut cfg = ServerConfig::new(dir.path());
    cfg.port = 0;
    let running = spawn_server(cfg).await.expect("spawn daemon");

    let mut mcp = McpServer::new(dir.path(), McpMode::ReadOnly);
    let resp = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "read_page_ia_pack",
                    "arguments": { "surface_id": surface.id.as_str() }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(resp["result"]["isError"], false);
    let content = &resp["result"]["structuredContent"];
    assert_eq!(content["surface_title"], "Orders");
    assert!(
        content["estimated_tokens"]
            .as_u64()
            .is_some_and(|t| t > 0 && t <= 2_500),
        "bridged read_page_ia_pack must return compact pack with estimated_tokens <= 2500, got: {content}"
    );
    assert!(content["instructions"].is_string());

    running.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn mcp_read_feature_contract_standalone_and_bridged() {
    let dir = init_fixture_repo();
    let store = RepoStore::new(dir.path());
    let mut surface = seed_orders_surface(&store);
    surface.zone = Some("app/orders".to_owned());
    store.save_surface(&mut surface).expect("update zone");

    // Standalone call handles zones containing `/`.
    let mut mcp = McpServer::new(dir.path(), McpMode::ReadOnly);
    let standalone = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "read_feature_contract",
                    "arguments": { "zone": "app/orders" }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(standalone["result"]["isError"], false);
    assert_eq!(
        standalone["result"]["structuredContent"]["zone"],
        "app/orders"
    );
    assert!(standalone["result"]["structuredContent"]["markdown"]
        .as_str()
        .expect("md")
        .contains("Orders"));

    // Unknown zone fails cleanly with -32602.
    let missing = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "read_feature_contract",
                    "arguments": { "zone": "nope" }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(missing["error"]["code"], -32602);

    // Bridged call relays through the live daemon with query encoding.
    let mut cfg = ServerConfig::new(dir.path());
    cfg.port = 0;
    let running = spawn_server(cfg).await.expect("spawn daemon");
    let bridged = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "read_feature_contract",
                    "arguments": { "zone": "app/orders" }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(bridged["result"]["isError"], false);
    assert_eq!(bridged["result"]["structuredContent"]["zone"], "app/orders");
    running.shutdown().await.expect("shutdown");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn mcp_verify_contract_and_read_feature_slices() {
    let dir = init_fixture_repo();
    let store = RepoStore::new(dir.path());
    let mut surface = seed_orders_surface(&store);
    surface.zone = Some("orders".to_owned());
    store.save_surface(&mut surface).expect("update zone");

    let mut mcp = McpServer::new(dir.path(), McpMode::ReadOnly);

    // Fetch current feature contract hash.
    let fc = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "read_feature_contract",
                    "arguments": { "zone": "orders" }
                }
            })
            .to_string(),
        )
        .await,
    );
    let hash = fc["result"]["structuredContent"]["contract_hash"]
        .as_str()
        .expect("contract_hash")
        .to_owned();
    assert_eq!(hash.len(), 16);

    // verify_contract matches current hash.
    let ok = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "verify_contract",
                    "arguments": { "target": "orders", "base_hash": hash }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(ok["result"]["isError"], false);
    assert_eq!(ok["result"]["structuredContent"]["up_to_date"], true);

    // verify_contract flags outdated hash on surface ID.
    let stale = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "verify_contract",
                    "arguments": { "target": surface.id.as_str(), "base_hash": "deadbeefdeadbeef" }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(stale["result"]["isError"], false);
    assert_eq!(stale["result"]["structuredContent"]["up_to_date"], false);

    // read_feature_slices returns wave plan.
    let slices = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "read_feature_slices",
                    "arguments": { "zone": "orders" }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(slices["result"]["isError"], false);
    assert_eq!(slices["result"]["structuredContent"]["total_surfaces"], 1);
    assert_eq!(
        slices["result"]["structuredContent"]["waves"]
            .as_array()
            .expect("waves")
            .len(),
        1
    );

    // read_compliance_report and run_ratchet_check work standalone.
    let compliance = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "read_compliance_report",
                    "arguments": { "format": "md" }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(compliance["result"]["isError"], false);
    assert!(compliance["result"]["structuredContent"]["audit_trail_markdown"].is_string());

    let ratchet = parse_resp(
        mcp.handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 6,
                "method": "tools/call",
                "params": {
                    "name": "run_ratchet_check",
                    "arguments": { "base_ref": "HEAD" }
                }
            })
            .to_string(),
        )
        .await,
    );
    assert_eq!(ratchet["result"]["isError"], false);
    assert_eq!(ratchet["result"]["structuredContent"]["passed"], true);
}
