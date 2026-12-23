use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use tempfile::TempDir;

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

fn count_toml_files(dir: &Path) -> usize {
    if !dir.is_dir() {
        return 0;
    }
    fs::read_dir(dir)
        .expect("read dir")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("toml"))
        .count()
}

fn run_json(root: &Path, args: &[&str]) -> Value {
    let output = Command::new(bin())
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .expect("execute routeloom");
    assert!(
        output.status.success(),
        "command {:?} failed: stderr={}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("valid JSON stdout")
}

#[test]
fn vertical_slice_init_scan_apply_idempotent_check_and_packs() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo-saas");
    let temp = TempDir::new().expect("tempdir");
    copy_dir_recursive(&fixture, temp.path());

    // 1. Initialize `.routeloom/`.
    let init = run_json(temp.path(), &["init", "--name", "demo-saas", "--json"]);
    assert_eq!(init["name"], "demo-saas");

    // 2. Dry-run scan writes zero surface files.
    let dry = run_json(temp.path(), &["scan", "--json"]);
    assert_eq!(dry["applied"], false);
    assert_eq!(
        dry["scan"]["surfaces"].as_array().expect("surfaces").len(),
        13
    );
    assert_eq!(
        count_toml_files(&temp.path().join(".routeloom/surfaces")),
        0
    );

    // 3. Apply scan persists 13 surfaces and wires real navigation edges.
    let applied = run_json(temp.path(), &["scan", "--apply", "--json"]);
    assert_eq!(applied["applied"], true);
    assert_eq!(applied["apply_summary"]["created"], 13);
    assert!(
        applied["apply_summary"]["edges_wired"]
            .as_u64()
            .expect("edges_wired")
            > 0
    );
    assert_eq!(
        count_toml_files(&temp.path().join(".routeloom/surfaces")),
        13
    );

    // 4. Second `--apply` is completely idempotent (0 created, 0 updated, 0 duplicates).
    let second = run_json(temp.path(), &["scan", "--apply", "--json"]);
    assert_eq!(second["apply_summary"]["created"], 0);
    assert_eq!(second["apply_summary"]["updated"], 0);
    assert_eq!(second["apply_summary"]["edges_wired"], 0);
    assert_eq!(
        count_toml_files(&temp.path().join(".routeloom/surfaces")),
        13
    );

    // 5. `check` passes with 0 errors and 0 corrupt files.
    let check = run_json(temp.path(), &["check", "--json"]);
    assert_eq!(check["report"]["error_count"], 0);
    assert_eq!(
        check["parse_errors"]
            .as_array()
            .expect("parse_errors")
            .len(),
        0
    );

    // 6. `pack macro` lists all 13 surfaces.
    let macro_pack = run_json(temp.path(), &["pack", "macro", "--json"]);
    let surfaces = macro_pack["surfaces"].as_array().expect("macro surfaces");
    assert_eq!(surfaces.len(), 13);
    let quotes_id = surfaces
        .iter()
        .find(|s| s["route_pattern"] == "/quotes")
        .and_then(|s| s["id"].as_str())
        .expect("quotes surface id");

    // 7. `pack focused` respects budget.
    let focused = run_json(
        temp.path(),
        &[
            "pack",
            "focused",
            quotes_id,
            "--max-tokens",
            "3000",
            "--json",
        ],
    );
    assert_eq!(focused["target_id"], quotes_id);
    assert!(focused["estimated_tokens"].as_u64().expect("tokens") <= 3000);

    // 8. `pack entity` returns full surface fiche.
    let entity = run_json(temp.path(), &["pack", "entity", quotes_id, "--json"]);
    assert_eq!(entity["kind"], "surface");
    assert_eq!(entity["id"], quotes_id);
    assert_eq!(entity["untrusted"], false);
}

#[test]
fn cli_mcp_stdio_and_proposal_stage_work_end_to_end() {
    use std::io::Write;
    use std::process::Stdio;

    let temp = TempDir::new().expect("tempdir");
    let _ = run_json(temp.path(), &["init", "--name", "demo-saas", "--json"]);

    // Pipe `initialize` and `tools/list` into `routeloom mcp --mcp-mode read-only`.
    let mut child = Command::new(bin())
        .arg("--root")
        .arg(temp.path())
        .args(["mcp", "--mcp-mode", "read-only"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mcp");

    {
        let mut stdin = child.stdin.take().expect("stdin");
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{}}}}"#
        )
        .expect("write init");
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{{}}}}"#
        )
        .expect("write tools/list");
    }

    let output = child.wait_with_output().expect("mcp output");
    assert!(
        output.status.success(),
        "mcp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
    let lines: Vec<Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).expect("pure JSON-RPC line on stdout"))
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "routeloom-mcp");
    assert_eq!(
        lines[1]["result"]["tools"].as_array().expect("tools").len(),
        5
    );

    // Emit a proposal in Propose mode, then stage it via `routeloom proposal stage --all`.
    let mut rw_child = Command::new(bin())
        .arg("--root")
        .arg(temp.path())
        .args(["mcp", "--mcp-mode", "propose"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mcp rw");
    {
        let mut stdin = rw_child.stdin.take().expect("stdin");
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"propose_change","arguments":{{"lens":"ergonomics","kind":"finding","title":"CLI prop","rationale":"Stage test","patch":{{"op":"add_finding","message":"ok"}}}}}}}}"#
        )
        .expect("write propose");
    }
    let rw_out = rw_child.wait_with_output().expect("rw out");
    assert!(rw_out.status.success());

    let staged = run_json(temp.path(), &["proposal", "stage", "--all", "--json"]);
    assert_eq!(staged["staged"].as_array().expect("staged").len(), 1);
}
