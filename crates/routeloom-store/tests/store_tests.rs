use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Barrier};
use std::thread;

use chrono::{TimeZone, Utc};
use routeloom_model::{
    BindingConfidence, BindingOrigin, CanvasLayout, CanvasNodeLayout, CodeBinding, Decision,
    DecisionId, DecisionStatus, EntityId, Fidelity, Proposal, ProposalId, ProposalKind,
    ProposalLens, ProposalPatch, ProposalState, ProposalTargetRef, RelativePath, RevHash, Surface,
    SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus,
};
use routeloom_store::{classify_watch_path, ProposalOrigin, RepoStore, StoreError, WatchKind};
use tempfile::TempDir;

fn sample_time() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0)
        .single()
        .expect("valid timestamp")
}

fn make_decision(id: &str, code: &str, statement: &str) -> Decision {
    let mut dec = Decision {
        id: id.parse::<DecisionId>().expect("valid decision id"),
        code: code.to_owned(),
        title: format!("Decision {code}"),
        status: DecisionStatus::Active,
        statement: statement.to_owned(),
        rationale: "Keep workflows calm".to_owned(),
        alternatives_rejected: vec!["Complex modal".to_owned()],
        superseded_by: None,
        depends_on: Vec::new(),
        origin: "human".to_owned(),
        reviewed_by: Some("human".to_owned()),
        created_at: sample_time(),
        updated_at: sample_time(),
        rev_hash: "00000000".parse::<RevHash>().expect("valid placeholder"),
        validated_refs: BTreeMap::new(),
    };
    dec.refresh_rev_hash().expect("hash computed");
    dec
}

fn make_surface(id: &str, title: &str, dec_ref: Option<&Decision>) -> Surface {
    let mut validated_refs = BTreeMap::new();
    if let Some(d) = dec_ref {
        validated_refs.insert(EntityId::from(d.id.clone()), d.rev_hash.clone());
    }
    let mut surf = Surface {
        id: id.parse::<SurfaceId>().expect("valid surface id"),
        title: title.to_owned(),
        summary: "Test surface".to_owned(),
        kind: SurfaceKind::Page,
        channel: None,
        fidelity: Fidelity::LiveMockup,
        status: SurfaceStatus::Existing,
        archetype: None,
        code_binding: Some(CodeBinding {
            route_pattern: "/quotes".to_owned(),
            entry_file: "src/app/quotes/page.tsx"
                .parse::<RelativePath>()
                .expect("valid relative path"),
            fingerprint: "abcd1234".to_owned(),
            origin: BindingOrigin::ScannerNextjs,
            confidence: BindingConfidence::Exact,
        }),
        states: SurfaceStates::default(),
        edges: Vec::new(),
        wireframe: None,
        validated_refs,
        created_at: sample_time(),
        updated_at: sample_time(),
        rev_hash: "00000000".parse::<RevHash>().expect("valid placeholder"),
    };
    surf.refresh_rev_hash().expect("hash computed");
    surf
}

fn make_proposal(id: &str, state: ProposalState) -> Proposal {
    Proposal {
        id: id.parse::<ProposalId>().expect("valid proposal id"),
        author: "mcp:test-agent".to_owned(),
        lens: ProposalLens::Ergonomics,
        kind: ProposalKind::Finding,
        title: "Add empty state guidance".to_owned(),
        rationale: "Empty table needs a clear CTA.".to_owned(),
        state,
        rejection_reason: None,
        created_at: sample_time(),
        target_ref: ProposalTargetRef::default(),
        patch: ProposalPatch::AddFinding {
            message: "Missing empty state".to_owned(),
        },
    }
}

#[test]
fn init_creates_canonical_tree_and_refuses_double_init() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());

    let manifest = store
        .init("demo-saas", "Fixture repo")
        .expect("init succeeds");
    assert_eq!(manifest.project.name, "demo-saas");
    assert!(store.routeloom_dir().join("manifest.toml").is_file());
    assert!(store.routeloom_dir().join("canvas/layout.toml").is_file());
    assert!(store.routeloom_dir().join("decisions").is_dir());
    assert!(store.routeloom_dir().join("surfaces").is_dir());
    assert!(store.routeloom_dir().join("staged-proposals").is_dir());
    assert!(store.routeloom_dir().join("local/proposals").is_dir());
    assert_eq!(
        fs::read_to_string(store.routeloom_dir().join(".gitignore")).expect("gitignore"),
        "local/\n"
    );

    let err = store
        .init("demo-saas", "Again")
        .expect_err("double init must fail");
    assert!(matches!(err, StoreError::AlreadyInitialized(_)));
}

#[test]
fn canonical_toml_roundtrip_is_lf_normalized_and_deterministic() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Fixture").expect("init");

    let mut dec = make_decision("dec_01j9dec0000000000000000001", "DEC-001", "Use a drawer");
    let dec_path = store.save_decision(&mut dec).expect("save decision");
    let first_bytes = fs::read_to_string(&dec_path).expect("read first");
    assert!(first_bytes.ends_with('\n'));
    assert!(!first_bytes.contains("\r\n"));

    let mut surf = make_surface("surf_01j9srf0000000000000000001", "Quotes", Some(&dec));
    store.save_surface(&mut surf).expect("save surface");

    let mut layout = CanvasLayout::default();
    layout.nodes.insert(
        EntityId::from(surf.id.clone()),
        CanvasNodeLayout {
            x: 100.0,
            y: 200.0,
            collapsed: true,
            group: Some("Quotes".to_owned()),
        },
    );
    store.save_layout(&layout).expect("save layout");

    // Re-save identically -> byte-for-byte identical file.
    store.save_decision(&mut dec).expect("re-save decision");
    let second_bytes = fs::read_to_string(&dec_path).expect("read second");
    assert_eq!(first_bytes, second_bytes);

    let snapshot = store.load_snapshot().expect("load snapshot");
    assert_eq!(snapshot.parse_errors, []);
    assert_eq!(snapshot.decisions.len(), 1);
    assert_eq!(snapshot.surfaces.len(), 1);
    assert_eq!(snapshot.layout, layout);
}

#[test]
fn corrupt_toml_is_reported_without_crashing_or_modifying_file() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Fixture").expect("init");

    let mut valid_dec = make_decision("dec_01j9dec0000000000000000001", "DEC-001", "Valid");
    store.save_decision(&mut valid_dec).expect("save valid");

    let corrupt_path = store
        .routeloom_dir()
        .join("decisions/dec_01j9dec0000000000000000002.toml");
    let corrupt_content = "id = \"dec_01j9dec0000000000000000002\"\nbroken = ===\n";
    fs::write(&corrupt_path, corrupt_content).expect("write corrupt");

    let snapshot = store.load_snapshot().expect("snapshot still loads");
    assert_eq!(snapshot.decisions.len(), 1);
    assert_eq!(snapshot.parse_errors.len(), 1);
    let err = &snapshot.parse_errors[0];
    assert_eq!(
        err.relative_path,
        "decisions/dec_01j9dec0000000000000000002.toml"
    );
    assert_eq!(err.line, Some(2));
    assert!(err.column.is_some());
    assert_eq!(
        fs::read_to_string(&corrupt_path).expect("read corrupt"),
        corrupt_content
    );
}

#[cfg(unix)]
#[test]
fn symlink_escaping_routeloom_dir_is_rejected() {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new().expect("tempdir");
    let outside = TempDir::new().expect("outside");
    let secret = outside.path().join("secret.toml");
    fs::write(&secret, "id = \"dec_01j9dec0000000000000000099\"\n").expect("write secret");

    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Fixture").expect("init");

    let link_path = store
        .routeloom_dir()
        .join("decisions/dec_01j9dec0000000000000000099.toml");
    symlink(&secret, &link_path).expect("create symlink");

    let snapshot = store.load_snapshot().expect("load snapshot");
    assert!(snapshot.decisions.is_empty());
    assert_eq!(snapshot.parse_errors.len(), 1);
    assert!(snapshot.parse_errors[0].message.contains("escapes"));
}

#[test]
fn fs2_lock_serializes_concurrent_writes() {
    let dir = TempDir::new().expect("tempdir");
    let store = Arc::new(RepoStore::new(dir.path()));
    store.init("demo-saas", "Fixture").expect("init");

    let barrier = Arc::new(Barrier::new(4));
    let handles: Vec<_> = (1_u8..=4)
        .map(|i| {
            let store = Arc::clone(&store);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                let mut dec = make_decision(
                    &format!("dec_01j9dec000000000000000000{i}"),
                    &format!("DEC-00{i}"),
                    &format!("Statement {i}"),
                );
                store.save_decision(&mut dec).expect("save decision");
            })
        })
        .collect();

    for h in handles {
        h.join().expect("thread finished");
    }

    let snapshot = store.load_snapshot().expect("load snapshot");
    assert_eq!(snapshot.decisions.len(), 4);
    assert_eq!(snapshot.parse_errors, []);
}

#[test]
fn stage_proposal_copies_pending_proposal_without_touching_official_entities() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Fixture").expect("init");

    let pending = make_proposal("prop_01j9prp0000000000000000001", ProposalState::Pending);
    store
        .save_local_proposal(&pending)
        .expect("save local proposal");

    let staged_path = store.stage_proposal(&pending.id).expect("stage proposal");
    assert!(staged_path.is_file());
    assert!(staged_path
        .to_string_lossy()
        .ends_with("staged-proposals/prop_01j9prp0000000000000000001.toml"));

    let snapshot = store.load_snapshot().expect("load snapshot");
    assert!(snapshot.decisions.is_empty());
    assert!(snapshot.surfaces.is_empty());
    let loaded = snapshot
        .proposals
        .get(&pending.id)
        .expect("proposal loaded");
    assert_eq!(loaded.origin, ProposalOrigin::Staged);

    let accepted = make_proposal("prop_01j9prp0000000000000000002", ProposalState::Accepted);
    store.save_local_proposal(&accepted).expect("save accepted");
    let err = store
        .stage_proposal(&accepted.id)
        .expect_err("non-pending must fail");
    assert!(matches!(err, StoreError::ProposalNotPending(_, "accepted")));
}

#[test]
fn watch_classifier_filters_noise_and_routes_expected_kinds() {
    let root = Path::new("/repo");

    assert_eq!(
        classify_watch_path(root, Path::new("/repo/.git/index.lock")),
        None
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/repo/.routeloom/local/cache/ast.bin")),
        None
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/repo/.routeloom/local/thumbs/s1.webp")),
        None
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/repo/.routeloom/local/repo.lock")),
        None
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/repo/.routeloom/local/daemon.json")),
        None
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/repo/.routeloom/decisions/.tmpfile")),
        None
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/repo/.routeloom/canvas/layout.toml")),
        Some(WatchKind::LayoutChanged)
    );
    assert_eq!(
        classify_watch_path(
            root,
            Path::new("/repo/.routeloom/local/proposals/prop_1.toml")
        ),
        Some(WatchKind::ProposalChanged)
    );
    assert_eq!(
        classify_watch_path(
            root,
            Path::new("/repo/.routeloom/staged-proposals/prop_1.toml")
        ),
        Some(WatchKind::ProposalChanged)
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/repo/.routeloom/decisions/dec_1.toml")),
        Some(WatchKind::GraphChanged)
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/repo/.routeloom/surfaces/surf_1.toml")),
        Some(WatchKind::GraphChanged)
    );
    assert_eq!(
        classify_watch_path(root, Path::new("/repo/.routeloom/manifest.toml")),
        Some(WatchKind::GraphChanged)
    );
}
