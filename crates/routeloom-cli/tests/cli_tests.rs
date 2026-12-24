use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::{TimeZone, Utc};
use routeloom_model::{
    BusinessRule, DomainObject, ErrorCost, Fidelity, ObjectField, ObjectId, Persona,
    PersonaAccessLevel, PersonaId, RevHash, RlsPermissions, RuleId, RuleSeverity, Surface,
    SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus, TechComfort, UsageFrequency,
};
use routeloom_store::RepoStore;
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
    assert_eq!(applied["apply_summary"]["surfaces_created"], 13);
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
    assert_eq!(second["apply_summary"]["surfaces_created"], 0);
    assert_eq!(second["apply_summary"]["surfaces_updated"], 0);
    assert_eq!(second["apply_summary"]["edges_wired"], 0);
    assert_eq!(second["apply_summary"]["layout_placed"], 0);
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

    // 9. `pack page-ia` returns compact intra-page IA pack within budget.
    let page_ia = run_json(temp.path(), &["pack", "page-ia", quotes_id, "--json"]);
    assert_eq!(page_ia["surface_id"], quotes_id);
    assert!(page_ia["estimated_tokens"].as_u64().expect("tokens") <= 2500);
    assert!(page_ia["inferred_archetype"].is_string());
    assert!(page_ia["cognitive_budget"].is_object());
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
        12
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

fn seed_security_cli_fixture(root: &Path) {
    let store = RepoStore::new(root);
    let ts = Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap();

    let mut surf = Surface {
        id: "surf_01j9srf0000000000000000081"
            .parse::<SurfaceId>()
            .unwrap(),
        title: "Quotes".to_owned(),
        summary: "Liste et édition des devis".to_owned(),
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
        validated_refs: BTreeMap::new(),
        created_at: ts,
        updated_at: ts,
        rev_hash: "00000000".parse::<RevHash>().unwrap(),
    };
    store.save_surface(&mut surf).expect("save surface");

    let mut guest = Persona {
        id: "pers_01j9prs0000000000000000081"
            .parse::<PersonaId>()
            .unwrap(),
        name: "Invité".to_owned(),
        role: "guest".to_owned(),
        plan: "free".to_owned(),
        context: String::new(),
        frequency: UsageFrequency::Occasional,
        tech_comfort: TechComfort::Low,
        error_cost: ErrorCost::Low,
        created_at: ts,
        updated_at: ts,
        rev_hash: "00000000".parse::<RevHash>().unwrap(),
        surface_access: BTreeMap::from([(surf.id.clone(), PersonaAccessLevel::Allowed)]),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };
    store.save_persona(&mut guest).expect("save persona");

    let mut quote_obj = DomainObject {
        id: "obj_01j90bj0000000000000000081"
            .parse::<ObjectId>()
            .unwrap(),
        name: "Quote".to_owned(),
        description: "Devis".to_owned(),
        table_name: None,
        rls_enabled: None,
        created_at: ts,
        updated_at: ts,
        rev_hash: "00000000".parse::<RevHash>().unwrap(),
        endpoints: vec!["GET /api/quotes".to_owned()],
        fields: vec![ObjectField {
            name: "amount".to_owned(),
            field_type: "i64".to_owned(),
            required: true,
            notes: String::new(),
        }],
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::from([(
            guest.id,
            RlsPermissions {
                read: false,
                create: false,
                update: false,
                delete: false,
            },
        )]),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    store.save_object(&mut quote_obj).expect("save object");

    let mut rule = BusinessRule {
        id: "rm_01j9rm00000000000000000081".parse::<RuleId>().unwrap(),
        code: "RM-001".to_owned(),
        title: "Accès devis".to_owned(),
        statement: "Vérifier RLS sur Quote.".to_owned(),
        severity: RuleSeverity::Must,
        object_id: Some(quote_obj.id),
        created_at: ts,
        updated_at: ts,
        rev_hash: "00000000".parse::<RevHash>().unwrap(),
        surface_ids: vec![surf.id],
        validated_refs: BTreeMap::new(),
    };
    store.save_rule(&mut rule).expect("save rule");
}

#[test]
fn cli_check_security_sarif_and_compile_out_dir_and_stdout() {
    let temp = TempDir::new().expect("tempdir");
    let _ = run_json(temp.path(), &["init", "--name", "demo-saas", "--json"]);
    seed_security_cli_fixture(temp.path());

    // 1. `check --scope security --format sarif` emits valid SARIF 2.1.0 with `rls_ui_asymmetry`.
    let sarif = run_json(
        temp.path(),
        &["check", "--scope", "security", "--format", "sarif"],
    );
    assert_eq!(sarif["version"], "2.1.0");
    assert_eq!(
        sarif["$schema"],
        "https://json.schemastore.org/sarif-2.1.0.json"
    );
    let results = sarif["runs"][0]["results"]
        .as_array()
        .expect("sarif results");
    assert!(results
        .iter()
        .any(|r| r["ruleId"] == "rls_ui_asymmetry" && r["level"] == "warning"));

    // 2. `--format json` matches `--json` backward-compat structure.
    let check_fmt_json = run_json(
        temp.path(),
        &["check", "--scope", "security", "--format", "json"],
    );
    assert_eq!(check_fmt_json["report"]["warning_count"], 1);

    // 3. `compile --out-dir <dir> --format all` writes SPEC.md, ROADMAP.md, linear-backlog.json.
    let out_dir = temp.path().join("compiled-out");
    let out_arg = out_dir.to_string_lossy().into_owned();
    let compile_disk = Command::new(bin())
        .arg("--root")
        .arg(temp.path())
        .args(["compile", "--out-dir", &out_arg, "--format", "all"])
        .output()
        .expect("run compile out-dir");
    assert!(
        compile_disk.status.success(),
        "compile --out-dir failed: {}",
        String::from_utf8_lossy(&compile_disk.stderr)
    );
    let spec_md = fs::read_to_string(out_dir.join("SPEC.md")).expect("read SPEC.md");
    let roadmap_md = fs::read_to_string(out_dir.join("ROADMAP.md")).expect("read ROADMAP.md");
    let linear_raw =
        fs::read_to_string(out_dir.join("linear-backlog.json")).expect("read linear-backlog.json");
    assert!(spec_md.contains("RM-001"));
    assert!(roadmap_md.contains("Jalon 1"));
    let linear_json: Value = serde_json::from_str(&linear_raw).expect("valid linear json");
    assert_eq!(linear_json["provider"], "linear");
    assert!(linear_json["issues"].as_array().expect("issues").len() >= 3);

    // 4. `compile --format linear-json` and `--format markdown` print directly to stdout.
    let linear_stdout = run_json(temp.path(), &["compile", "--format", "linear-json"]);
    assert_eq!(linear_stdout["project"], "demo-saas");

    let md_stdout = Command::new(bin())
        .arg("--root")
        .arg(temp.path())
        .args(["compile", "--format", "markdown"])
        .output()
        .expect("run compile markdown");
    assert!(md_stdout.status.success());
    let md_text = String::from_utf8(md_stdout.stdout).expect("utf8 markdown");
    assert!(md_text.contains("Spécification Produit"));
    assert!(md_text.contains("Backlog de tickets"));

    // 5. `pack ingestion` emits compact onboarding JSON within budget.
    let ingestion = run_json(temp.path(), &["pack", "ingestion", "--json"]);
    assert!(ingestion["estimated_tokens"].as_u64().expect("tokens") <= 3000);
    assert_eq!(ingestion["total_objects"], 1);

    // 6. `compile --only-gaps --format linear-json` succeeds and omits already-protected objects.
    let gaps_json = run_json(
        temp.path(),
        &["compile", "--only-gaps", "--format", "linear-json"],
    );
    assert_eq!(gaps_json["project"], "demo-saas");
    assert!(
        gaps_json["issues"].as_array().expect("issues").len()
            <= linear_json["issues"].as_array().expect("issues").len()
    );

    // 7. `pack feature-contract` emits raw Markdown and structured JSON.
    let fc_json = run_json(
        temp.path(),
        &["pack", "feature-contract", "non-classé", "--json"],
    );
    assert_eq!(fc_json["zone"], "non-classé");
    assert_eq!(fc_json["surface_count"], 1);
    let fc_md = Command::new(bin())
        .arg("--root")
        .arg(temp.path())
        .args(["pack", "feature-contract", "non-classé"])
        .output()
        .expect("run pack feature-contract");
    assert!(fc_md.status.success());
    let fc_text = String::from_utf8(fc_md.stdout).expect("utf8 feature contract");
    assert!(fc_text.contains("# Contrat de Fonctionnalité — non-classé"));
    assert!(fc_text.contains("Quotes"));
}

#[test]
fn cli_probe_import_matches_route_pattern_and_surface_flag() {
    let temp = TempDir::new().expect("tempdir");
    run_json(temp.path(), &["init", "--name", "probe-demo", "--json"]);

    let store = RepoStore::new(temp.path());
    let mut s1 = make_surface_with_route("surf_01j9prb0000000000000000001", "Quotes", "/quotes");
    let mut s2 =
        make_surface_with_route("surf_01j9prb0000000000000000002", "Invoices", "/invoices");
    store.save_surface(&mut s1).expect("save s1");
    store.save_surface(&mut s2).expect("save s2");

    // 1. Map keyed by route_pattern + surface_id.
    let map_file = temp.path().join("probes-map.json");
    fs::write(
        &map_file,
        serde_json::to_string_pretty(&serde_json::json!({
            "/quotes": [{
                "viewport": "390x844",
                "kind": "overflow_x",
                "selector": ".quotes-table",
                "severity": "error",
                "message": "Overflow on mobile"
            }],
            s2.id.as_str(): [{
                "viewport": "1280x720",
                "kind": "contrast_low",
                "selector": ".badge",
                "severity": "warning",
                "message": "Low contrast 3.2:1"
            }],
            "/unknown-route": [{
                "viewport": "390x844",
                "kind": "overflow_x",
                "selector": "body",
                "severity": "info",
                "message": "Ignored"
            }]
        }))
        .expect("json"),
    )
    .expect("write map_file");

    let map_arg = map_file.to_string_lossy().into_owned();
    let out = run_json(temp.path(), &["probe", "import", &map_arg, "--json"]);
    assert_eq!(out["surfaces_updated"], 2);
    assert_eq!(out["findings_imported"], 2);
    assert_eq!(out["unmatched_keys"], serde_json::json!(["/unknown-route"]));

    let snap = store.load_snapshot().expect("reload");
    assert_eq!(snap.surfaces[&s1.id].dom_probe_findings.len(), 1);
    assert_eq!(snap.surfaces[&s2.id].dom_probe_findings.len(), 1);

    // 2. Raw array with --surface and --append.
    let raw_file = temp.path().join("probes-raw.json");
    fs::write(
        &raw_file,
        serde_json::to_string_pretty(&serde_json::json!([{
            "viewport": "390x844",
            "kind": "touch_target_small",
            "selector": ".cta",
            "severity": "error",
            "message": "28px < 44px"
        }]))
        .expect("json"),
    )
    .expect("write raw_file");
    let raw_arg = raw_file.to_string_lossy().into_owned();
    let out2 = run_json(
        temp.path(),
        &[
            "probe",
            "import",
            &raw_arg,
            "--surface",
            s1.id.as_str(),
            "--append",
            "--json",
        ],
    );
    assert_eq!(out2["surfaces_updated"], 1);
    assert_eq!(out2["findings_imported"], 1);

    let snap2 = store.load_snapshot().expect("reload 2");
    assert_eq!(snap2.surfaces[&s1.id].dom_probe_findings.len(), 2);
}

#[test]
fn cli_verify_contract_slice_and_diff_ratchet() {
    let temp = TempDir::new().expect("tempdir");
    run_json(temp.path(), &["init", "--name", "phase4-cli", "--json"]);

    let store = RepoStore::new(temp.path());
    let mut s1 = make_surface_with_route("surf_01j9p4c0000000000000000001", "Quotes", "/quotes");
    s1.zone = Some("sales".to_owned());
    store.save_surface(&mut s1).expect("save s1");

    // 1. Contract includes non-empty blake3 hash & task tier.
    let fc = run_json(
        temp.path(),
        &["pack", "feature-contract", "sales", "--json"],
    );
    let hash = fc["contract_hash"].as_str().expect("contract_hash");
    assert_eq!(hash.len(), 16);
    assert!(fc["task_tier"].is_string());

    // 2. verify-contract reports up_to_date for matching hash and false for stale hash.
    let vc_ok = run_json(
        temp.path(),
        &["verify-contract", "sales", "--base-hash", hash, "--json"],
    );
    assert_eq!(vc_ok["up_to_date"], true);

    let vc_stale = run_json(
        temp.path(),
        &[
            "verify-contract",
            s1.id.as_str(),
            "--base-hash",
            "0000000000000000",
            "--json",
        ],
    );
    assert_eq!(vc_stale["up_to_date"], false);

    // 3. slice returns wave plan JSON.
    let slice = run_json(temp.path(), &["slice", "sales", "--json"]);
    assert_eq!(slice["zone"], "sales");
    assert_eq!(slice["total_surfaces"], 1);
    assert_eq!(slice["waves"][0]["parallel_safe"], true);

    // 4. diff --ratchet runs cleanly even before first git commit.
    let ratchet = run_json(
        temp.path(),
        &["diff", "HEAD", "--ratchet", "--format", "json"],
    );
    assert_eq!(ratchet["passed"], true);
}

fn make_surface_with_route(id: &str, title: &str, route: &str) -> routeloom_model::Surface {
    let ts = chrono::Utc::now();
    let mut s = routeloom_model::Surface {
        id: id.parse().expect("surface id"),
        title: title.to_owned(),
        summary: format!("Route {route}"),
        kind: routeloom_model::SurfaceKind::Page,
        channel: None,
        fidelity: routeloom_model::Fidelity::Intention,
        status: routeloom_model::SurfaceStatus::Existing,
        archetype: None,
        zone: None,
        external_entry: false,
        object_refs: Vec::new(),
        direct_object_refs: Vec::new(),
        replaces_surface_id: None,
        code_binding: Some(routeloom_model::CodeBinding {
            route_pattern: route.to_owned(),
            entry_file: format!("app{route}/page.tsx").parse().expect("entry"),
            fingerprint: "00000000".to_owned(),
            origin: routeloom_model::BindingOrigin::ScannerNextjs,
            confidence: routeloom_model::BindingConfidence::Exact,
        }),
        states: routeloom_model::SurfaceStates::default(),
        edges: Vec::new(),
        signals: Vec::new(),
        dom_probe_findings: Vec::new(),
        wireframe: None,
        validated_refs: std::collections::BTreeMap::new(),
        created_at: ts,
        updated_at: ts,
        rev_hash: "00000000".parse().expect("hash"),
    };
    s.refresh_rev_hash().expect("refresh");
    s
}
