use std::collections::BTreeMap;
use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use chrono::Utc;
use routeloom_mcp::{McpMode, McpServer};
use routeloom_model::{
    Decision, DecisionId, DecisionStatus, EntityId, RevHash, StaleReason, StaleStatus,
};
use routeloom_server::{spawn_server, ServerConfig};
use routeloom_store::RepoStore;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_routeloom")
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("mkdir dst");
    for entry in fs::read_dir(src).expect("read_dir src") {
        let entry = entry.expect("entry");
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path);
        } else {
            fs::copy(&src_path, &dst_path).expect("copy file");
        }
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("utf8 git output")
}

async fn http_get_raw(addr: SocketAddr, path: &str, token: Option<&str>) -> String {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let token_header = token.map_or_else(String::new, |t| format!("X-RouteLoom-Token: {t}\r\n"));
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n{token_header}Connection: close\r\n\r\n",
        addr.port()
    );
    stream.write_all(req.as_bytes()).await.expect("write req");
    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    let mut line = String::new();
    while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
        resp.push_str(&line);
        line.clear();
    }
    resp
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn v01_exit_criteria_scan_speed_one_file_cascade_embedded_studio_and_mcp_session() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo-saas");
    let temp = TempDir::new().expect("tempdir");
    copy_dir_recursive(&fixture, temp.path());

    // Initialize a real Git repo so we can assert exact `git status --porcelain`.
    git(temp.path(), &["init", "-b", "main"]);
    git(temp.path(), &["config", "user.name", "RouteLoom Test"]);
    git(temp.path(), &["config", "user.email", "test@example.com"]);

    // Criterion 1: Init + scan --apply completes well under 5 seconds.
    let started = Instant::now();
    let init_out = Command::new(bin())
        .arg("--root")
        .arg(temp.path())
        .args(["init", "--name", "demo-saas", "--json"])
        .output()
        .expect("routeloom init");
    assert!(init_out.status.success());

    let scan_out = Command::new(bin())
        .arg("--root")
        .arg(temp.path())
        .args(["scan", "--apply", "--json"])
        .output()
        .expect("routeloom scan --apply");
    assert!(scan_out.status.success());
    let scan_elapsed = started.elapsed();
    assert!(
        scan_elapsed < Duration::from_secs(5),
        "init + scan exceeded 5s budget: {scan_elapsed:?}"
    );
    let scan_json: Value = serde_json::from_slice(&scan_out.stdout).expect("scan json");
    assert_eq!(scan_json["apply_summary"]["surfaces_created"], 13);

    // Create DEC-001 and bind `/quotes` surface to it via validated_refs.
    let store = RepoStore::new(temp.path());
    let now = Utc::now();
    let mut dec1 = Decision {
        id: "dec_01j9dec0000000000000000001"
            .parse::<DecisionId>()
            .expect("dec1 id"),
        code: "DEC-001".to_owned(),
        title: "Quick edit drawer".to_owned(),
        status: DecisionStatus::Active,
        statement: "Edit quotes inside a side drawer to keep list filters.".to_owned(),
        rationale: "Reduces context switching.".to_owned(),
        alternatives_rejected: vec!["Dedicated page".to_owned()],
        superseded_by: None,
        depends_on: Vec::new(),
        origin: "human".to_owned(),
        reviewed_by: Some("human".to_owned()),
        created_at: now,
        updated_at: now,
        rev_hash: "00000000".parse::<RevHash>().expect("placeholder"),
        validated_refs: BTreeMap::new(),
    };
    store.save_decision(&mut dec1).expect("save dec1");

    let snapshot = store.load_snapshot().expect("snapshot");
    let mut quotes_surface = snapshot
        .surfaces
        .values()
        .find(|s| {
            s.code_binding
                .as_ref()
                .is_some_and(|b| b.route_pattern == "/quotes")
        })
        .cloned()
        .expect("quotes surface");
    quotes_surface
        .validated_refs
        .insert(EntityId::from(dec1.id.clone()), dec1.rev_hash.clone());
    store
        .save_surface(&mut quotes_surface)
        .expect("save quotes");

    git(temp.path(), &["add", "."]);
    git(temp.path(), &["commit", "-m", "chore: baseline"]);
    assert_eq!(git(temp.path(), &["status", "--porcelain"]).trim(), "");

    // Start live daemon on loopback.
    let mut cfg = ServerConfig::new(temp.path());
    cfg.port = 0;
    let running = spawn_server(cfg).await.expect("spawn daemon");
    assert_eq!(running.addr.ip(), Ipv4Addr::LOCALHOST);

    // Embedded Studio HTML served on `/` with HttpOnly SameSite=Strict session cookie.
    let index_raw = http_get_raw(running.addr, "/", None).await;
    assert!(index_raw.starts_with("HTTP/1.1 200 OK"));
    assert!(index_raw.contains("HttpOnly"));
    assert!(index_raw.contains("SameSite=Strict"));
    assert!(index_raw.contains("RouteLoom Studio"));

    // Criterion 2: Modifying DEC-001 touches EXACTLY 1 Git file and invalidates `/quotes` in RAM.
    dec1.statement = "Edit quotes in a focused modal with draft autosave.".to_owned();
    store.save_decision(&mut dec1).expect("update dec1");
    let status_lines: Vec<String> = git(temp.path(), &["status", "--porcelain"])
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        status_lines.len(),
        1,
        "expected exactly 1 modified file, got: {status_lines:?}"
    );
    assert!(status_lines[0].contains(".routeloom/decisions/dec_01j9dec0000000000000000001.toml"));

    running.state.reload_graph().expect("reload graph");
    {
        let guard = running.state.graph.read().expect("read graph");
        match guard.stale_status(&EntityId::from(quotes_surface.id.clone())) {
            StaleStatus::Stale { reasons } => {
                assert_eq!(reasons[0].reason, StaleReason::HashMismatch);
            }
            StaleStatus::Fresh => panic!("expected /quotes to be stale in RAM"),
        }
    }

    // Supersede DEC-001 with DEC-002 and commit baseline.
    let mut dec2 = Decision {
        id: "dec_01j9dec0000000000000000002"
            .parse::<DecisionId>()
            .expect("dec2 id"),
        code: "DEC-002".to_owned(),
        title: "Full focus quote editor".to_owned(),
        status: DecisionStatus::Active,
        statement: "Use a dedicated focus editor for multi-line quotes.".to_owned(),
        rationale: "More room for line items.".to_owned(),
        alternatives_rejected: Vec::new(),
        superseded_by: None,
        depends_on: Vec::new(),
        origin: "human".to_owned(),
        reviewed_by: Some("human".to_owned()),
        created_at: now,
        updated_at: now,
        rev_hash: "00000000".parse::<RevHash>().expect("placeholder"),
        validated_refs: BTreeMap::new(),
    };
    dec1.status = DecisionStatus::Superseded;
    dec1.superseded_by = Some(dec2.id.clone());
    store.save_decision(&mut dec2).expect("save dec2");
    store.save_decision(&mut dec1).expect("supersede dec1");
    running.state.reload_graph().expect("reload graph");

    git(temp.path(), &["add", "."]);
    git(temp.path(), &["commit", "-m", "chore: supersede DEC-001"]);
    assert_eq!(git(temp.path(), &["status", "--porcelain"]).trim(), "");

    // Criterion 3: Real MCP session (< 3 000 tokens, zero superseded DEC-001, zero Git pollution).
    let mut mcp = McpServer::new(temp.path(), McpMode::Propose);

    let macro_raw = mcp
        .handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": "read_macro_index", "arguments": {} }
            })
            .to_string(),
        )
        .await
        .expect("macro response");
    let macro_json: Value = serde_json::from_str(&macro_raw).expect("parse macro");
    let macro_pack = &macro_json["result"]["structuredContent"];
    assert!(macro_pack["estimated_tokens"].as_u64().expect("tokens") <= 2000);
    assert!(!macro_pack.to_string().contains("DEC-001"));
    assert!(macro_pack.to_string().contains("DEC-002"));

    let focused_raw = mcp
        .handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "read_context_pack",
                    "arguments": { "target_id": quotes_surface.id.as_str(), "max_tokens": 3000 }
                }
            })
            .to_string(),
        )
        .await
        .expect("focused response");
    let focused_json: Value = serde_json::from_str(&focused_raw).expect("parse focused");
    let focused_pack = &focused_json["result"]["structuredContent"];
    assert!(focused_pack["estimated_tokens"].as_u64().expect("tokens") <= 3000);
    assert!(!focused_pack
        .to_string()
        .contains("Edit quotes in a focused modal"));

    // Emit a live SSE-subscribed proposal via MCP bridge.
    let mut sse_stream = TcpStream::connect(running.addr).await.expect("connect sse");
    let sse_req = format!(
        "GET /api/events HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-RouteLoom-Token: {}\r\nConnection: close\r\n\r\n",
        running.addr.port(),
        running.token
    );
    sse_stream.write_all(sse_req.as_bytes()).await.expect("sse");

    let prop_raw = mcp
        .handle_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "propose_change",
                    "arguments": {
                        "lens": "ergonomics",
                        "kind": "finding",
                        "target_ref": { "surface_id": quotes_surface.id.as_str() },
                        "title": "Add empty quotes CTA",
                        "rationale": "First-time users see a blank table.",
                        "patch": { "op": "add_finding", "message": "Add Create quote button" }
                    }
                }
            })
            .to_string(),
        )
        .await
        .expect("prop response");
    let prop_json: Value = serde_json::from_str(&prop_raw).expect("parse prop");
    let prop_id = prop_json["result"]["structuredContent"]["id"]
        .as_str()
        .expect("prop id");

    let mut sse_reader = BufReader::new(sse_stream);
    let mut collected = String::new();
    let deadline = tokio::time::sleep(Duration::from_secs(2));
    tokio::pin!(deadline);
    loop {
        let mut line = String::new();
        tokio::select! {
            res = sse_reader.read_line(&mut line) => {
                if res.unwrap_or(0) == 0 { break; }
                collected.push_str(&line);
                if collected.contains("proposal.added") && collected.contains(prop_id) {
                    break;
                }
            }
            () = &mut deadline => break,
        }
    }
    drop(sse_reader);
    assert!(collected.contains("event: proposal.added") && collected.contains(prop_id));

    // Quarantined proposal MUST NOT pollute `git status`.
    assert_eq!(git(temp.path(), &["status", "--porcelain"]).trim(), "");

    running.shutdown().await.expect("shutdown");
}
