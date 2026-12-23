use std::collections::BTreeMap;

use chrono::{TimeZone, Utc};
use routeloom_model::{
    all_json_schemas, BindingConfidence, BindingOrigin, CanvasLayout, CanvasNodeLayout,
    CodeBinding, Decision, DecisionId, DecisionStatus, EdgeKind, EntityId, Fidelity, Manifest,
    OffAppChannel, Proposal, ProposalId, ProposalKind, ProposalLens, ProposalPatch, ProposalState,
    ProposalTargetRef, RelativePath, RevHash, StateCoverage, Surface, SurfaceArchetype,
    SurfaceEdge, SurfaceId, SurfaceKind, SurfaceStateKey, SurfaceStates, SurfaceStatus,
};

fn sample_decision() -> Decision {
    let ts = Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap();
    let mut dec = Decision {
        id: DecisionId::try_from("dec_01j9dec0000000000000000001".to_owned()).unwrap(),
        code: "DEC-001".to_owned(),
        title: "Édition rapide en tiroir latéral".to_owned(),
        status: DecisionStatus::Active,
        statement: "Ouvrir l'édition dans un tiroir latéral.".to_owned(),
        rationale: "Préserve les filtres et le scroll.".to_owned(),
        alternatives_rejected: vec!["Page dédiée".to_owned()],
        superseded_by: None,
        depends_on: vec![],
        origin: "human".to_owned(),
        reviewed_by: Some("human".to_owned()),
        created_at: ts,
        updated_at: ts,
        rev_hash: RevHash::try_from("00000000".to_owned()).unwrap(),
        validated_refs: BTreeMap::new(),
    };
    dec.refresh_rev_hash().unwrap();
    dec
}

fn sample_surface(target_id: SurfaceId) -> Surface {
    let ts = Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap();
    let mut surf = Surface {
        id: SurfaceId::try_from("surf_01j9srf0000000000000000001".to_owned()).unwrap(),
        title: "Liste des devis".to_owned(),
        summary: "Filtrer et éditer les devis.".to_owned(),
        kind: SurfaceKind::Page,
        channel: None,
        fidelity: Fidelity::LiveMockup,
        status: SurfaceStatus::Existing,
        archetype: Some(SurfaceArchetype::BulkList),
        code_binding: Some(CodeBinding {
            route_pattern: "/quotes".to_owned(),
            entry_file: RelativePath::try_from("src/app/(app)/quotes/page.tsx".to_owned()).unwrap(),
            fingerprint: "f71d8a02".to_owned(),
            origin: BindingOrigin::ScannerNextjs,
            confidence: BindingConfidence::Exact,
        }),
        states: SurfaceStates {
            normal: StateCoverage::Covered,
            empty: StateCoverage::Missing,
            loading: StateCoverage::Covered,
            error: StateCoverage::Covered,
            unauthorized: StateCoverage::Missing,
        },
        edges: vec![SurfaceEdge {
            target_id,
            kind: EdgeKind::Navigation,
            trigger: Some("Clic sur une ligne".to_owned()),
            from_state: Some(SurfaceStateKey::Normal),
            to_state: Some(SurfaceStateKey::Normal),
            preserves_context: Some(true),
        }],
        wireframe: None,
        validated_refs: BTreeMap::new(),
        created_at: ts,
        updated_at: ts,
        rev_hash: RevHash::try_from("00000000".to_owned()).unwrap(),
    };
    surf.refresh_rev_hash().unwrap();
    surf
}

#[test]
fn validates_prefixed_ulid_identifiers() {
    assert!(DecisionId::try_from("dec_01j9dec0000000000000000001".to_owned()).is_ok());
    assert!(DecisionId::try_from("surf_01j9dec0000000000000000001".to_owned()).is_err());
    assert!(DecisionId::try_from("dec_01J9DEC0000000000000000001".to_owned()).is_err());
    assert!(DecisionId::try_from("dec_invalid".to_owned()).is_err());
    assert!(DecisionId::try_from("no_underscore".to_owned()).is_err());
    assert!(EntityId::try_from("rm_01j9dec0000000000000000001".to_owned()).is_ok());
    assert!(EntityId::try_from("unknown_01j9dec0000000000000000001".to_owned()).is_err());
    let generated = SurfaceId::generate();
    assert!(generated.as_str().starts_with("surf_"));
}

#[test]
fn rejects_unsafe_relative_paths() {
    assert!(RelativePath::try_from("src/app/(app)/quotes/page.tsx".to_owned()).is_ok());
    assert!(RelativePath::try_from("/etc/passwd".to_owned()).is_err());
    assert!(RelativePath::try_from("../secret.env".to_owned()).is_err());
    assert!(RelativePath::try_from("a/../../b".to_owned()).is_err());
    assert!(RelativePath::try_from("C:\\Windows\\System32".to_owned()).is_err());
    assert!(RelativePath::try_from("bad\0path".to_owned()).is_err());
    assert!(RelativePath::try_from(String::new()).is_err());
}

#[test]
fn decision_rev_hash_ignores_metadata_and_tracks_semantics() {
    let base = sample_decision();
    let mut meta_changed = base.clone();
    meta_changed.code = "DEC-999".to_owned();
    meta_changed.reviewed_by = Some("other-reviewer".to_owned());
    meta_changed.updated_at = Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap();
    meta_changed.validated_refs.insert(
        EntityId::from(DecisionId::generate()),
        RevHash::try_from("deadbeef".to_owned()).unwrap(),
    );
    assert_eq!(base.rev_hash, meta_changed.compute_semantic_hash().unwrap());

    let mut semantic_changed = base.clone();
    semantic_changed.statement = "Ouvrir dans une page dédiée.".to_owned();
    assert_ne!(
        base.rev_hash,
        semantic_changed.compute_semantic_hash().unwrap()
    );
}

#[test]
fn surface_rev_hash_is_order_independent_for_edges() {
    let t1 = SurfaceId::try_from("surf_01j9srf0000000000000000002".to_owned()).unwrap();
    let t2 = SurfaceId::try_from("surf_01j9srf0000000000000000003".to_owned()).unwrap();
    let mut s1 = sample_surface(t1.clone());
    s1.edges.push(SurfaceEdge {
        target_id: t2,
        kind: EdgeKind::DataImpact,
        trigger: None,
        from_state: None,
        to_state: None,
        preserves_context: None,
    });
    let mut s2 = s1.clone();
    s2.edges.reverse();
    s2.code_binding = None;

    assert_eq!(
        s1.compute_semantic_hash().unwrap(),
        s2.compute_semantic_hash().unwrap()
    );

    s2.states.empty = StateCoverage::Covered;
    assert_ne!(
        s1.compute_semantic_hash().unwrap(),
        s2.compute_semantic_hash().unwrap()
    );
}

#[test]
fn validates_off_app_channel_and_finite_layout_coordinates() {
    let mut surf = sample_surface(SurfaceId::generate());
    surf.kind = SurfaceKind::OffApp;
    surf.channel = None;
    assert!(surf.validate().is_err());

    surf.channel = Some(OffAppChannel::Email);
    assert!(surf.validate().is_ok());

    let mut layout = CanvasLayout::default();
    layout.nodes.insert(
        EntityId::from(surf.id),
        CanvasNodeLayout {
            x: f64::NAN,
            y: 10.0,
            collapsed: true,
            group: None,
        },
    );
    assert!(layout.validate().is_err());
}

#[test]
fn toml_roundtrip_is_deterministic_for_all_core_documents() {
    let manifest = Manifest::new("demo-saas", "Fixture");
    let m_toml_1 = toml::to_string_pretty(&manifest).unwrap();
    let m_parsed: Manifest = toml::from_str(&m_toml_1).unwrap();
    let m_toml_2 = toml::to_string_pretty(&m_parsed).unwrap();
    assert_eq!(m_toml_1, m_toml_2);

    let dec = sample_decision();
    let d_toml = toml::to_string_pretty(&dec).unwrap();
    let d_parsed: Decision = toml::from_str(&d_toml).unwrap();
    assert_eq!(dec, d_parsed);
    d_parsed.validate().unwrap();

    let surf = sample_surface(SurfaceId::generate());
    let s_toml = toml::to_string_pretty(&surf).unwrap();
    let s_parsed: Surface = toml::from_str(&s_toml).unwrap();
    assert_eq!(surf, s_parsed);

    let prop = Proposal {
        id: ProposalId::generate(),
        author: "mcp:test".to_owned(),
        lens: ProposalLens::Ergonomics,
        kind: ProposalKind::GhostSurface,
        title: "Tiroir d'édition".to_owned(),
        rationale: "Conforme à DEC-001".to_owned(),
        state: ProposalState::Pending,
        rejection_reason: None,
        created_at: Utc.with_ymd_and_hms(2026, 12, 23, 12, 5, 0).unwrap(),
        target_ref: ProposalTargetRef {
            surface_id: Some(surf.id.clone()),
            decision_id: Some(dec.id),
        },
        patch: ProposalPatch::CreateSurface {
            title: "Tiroir d'édition".to_owned(),
            summary: "Édition rapide".to_owned(),
            kind: SurfaceKind::Drawer,
            channel: None,
            fidelity: Fidelity::Intention,
            status: SurfaceStatus::Ghost,
            archetype: Some(SurfaceArchetype::Editor),
        },
    };
    let p_toml = toml::to_string_pretty(&prop).unwrap();
    let p_parsed: Proposal = toml::from_str(&p_toml).unwrap();
    assert_eq!(prop, p_parsed);
}

#[test]
fn generates_all_json_schemas() {
    let schemas = all_json_schemas();
    assert_eq!(schemas.len(), 10);
    for (name, schema) in schemas {
        let json = serde_json::to_string(&schema).unwrap();
        assert!(!json.is_empty(), "empty schema for {name}");
    }
}
