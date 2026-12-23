use std::collections::BTreeMap;
use std::fs;

use chrono::{TimeZone, Utc};
use routeloom_graph::{DiagnosticScope, GraphError, ProductGraph, DEFAULT_FOCUSED_PACK_BUDGET};
use routeloom_model::{
    CanvasLayout, CanvasNodeLayout, Decision, DecisionId, DecisionStatus, DiagnosticCode,
    DiagnosticSeverity, EdgeKind, EntityId, ErrorCost, Fidelity, Persona, PersonaAccessLevel,
    PersonaId, Proposal, ProposalId, ProposalKind, ProposalLens, ProposalPatch, ProposalState,
    ProposalTargetRef, RevHash, Scenario, ScenarioId, ScenarioStep, StaleReason, StaleStatus,
    StateCoverage, Surface, SurfaceEdge, SurfaceId, SurfaceKind, SurfaceStateKey, SurfaceStates,
    SurfaceStatus, TechComfort, UsageFrequency,
};
use routeloom_store::RepoStore;
use tempfile::TempDir;

fn ts() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0)
        .single()
        .expect("valid timestamp")
}

fn make_decision(id: &str, code: &str, statement: &str) -> Decision {
    let mut d = Decision {
        id: id.parse::<DecisionId>().expect("valid decision id"),
        code: code.to_owned(),
        title: format!("Decision {code}"),
        status: DecisionStatus::Active,
        statement: statement.to_owned(),
        rationale: "Consistent product ergonomics".to_owned(),
        alternatives_rejected: Vec::new(),
        superseded_by: None,
        depends_on: Vec::new(),
        origin: "human".to_owned(),
        reviewed_by: Some("human".to_owned()),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse::<RevHash>().expect("valid rev_hash"),
        validated_refs: BTreeMap::new(),
    };
    d.refresh_rev_hash().expect("hash computed");
    d
}

fn make_surface(id: &str, title: &str) -> Surface {
    let mut s = Surface {
        id: id.parse::<SurfaceId>().expect("valid surface id"),
        title: title.to_owned(),
        summary: format!("Summary for {title}"),
        kind: SurfaceKind::Page,
        channel: None,
        fidelity: Fidelity::LiveMockup,
        status: SurfaceStatus::Existing,
        archetype: None,
        code_binding: None,
        states: SurfaceStates::default(),
        edges: Vec::new(),
        wireframe: None,
        validated_refs: BTreeMap::new(),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse::<RevHash>().expect("valid rev_hash"),
    };
    s.refresh_rev_hash().expect("hash computed");
    s
}

#[test]
fn modifying_one_decision_invalidates_dependents_in_ram_without_touching_surface_file() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Test").expect("init");

    let mut dec = make_decision(
        "dec_01j9dec0000000000000000001",
        "DEC-001",
        "Edit quotes in a side drawer",
    );
    store.save_decision(&mut dec).expect("save decision");

    let mut surf = make_surface("surf_01j9srf0000000000000000001", "Quotes List");
    surf.validated_refs
        .insert(EntityId::from(dec.id.clone()), dec.rev_hash.clone());
    let surf_path = store.save_surface(&mut surf).expect("save surface");
    let surf_bytes_before = fs::read(&surf_path).expect("read surface bytes before");

    // Initially fresh.
    let g1 = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot 1"));
    assert_eq!(
        g1.stale_status(&EntityId::from(surf.id.clone())),
        StaleStatus::Fresh
    );

    // Modify ONLY the Decision file.
    dec.statement = "Edit quotes in a full-screen focus mode".to_owned();
    store.save_decision(&mut dec).expect("update decision");

    // Surface file on disk MUST remain completely untouched.
    let surf_bytes_after = fs::read(&surf_path).expect("read surface bytes after");
    assert_eq!(surf_bytes_before, surf_bytes_after);

    // Reload -> Surface is Stale(HashMismatch) strictly in RAM.
    let g2 = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot 2"));
    match g2.stale_status(&EntityId::from(surf.id.clone())) {
        StaleStatus::Stale { reasons } => {
            assert_eq!(reasons.len(), 1);
            assert_eq!(reasons[0].reason, StaleReason::HashMismatch);
        }
        StaleStatus::Fresh => panic!("expected surface to be stale"),
    }

    // Supersede the Decision -> Stale(TargetSuperseded).
    dec.status = DecisionStatus::Superseded;
    store.save_decision(&mut dec).expect("supersede decision");
    let g3 = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot 3"));
    match g3.stale_status(&EntityId::from(surf.id.clone())) {
        StaleStatus::Stale { reasons } => {
            assert_eq!(reasons[0].reason, StaleReason::TargetSuperseded);
        }
        StaleStatus::Fresh => panic!("expected surface to be stale after supersede"),
    }
}

#[test]
fn moving_canvas_layout_produces_zero_staleness() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Test").expect("init");

    let mut dec = make_decision("dec_01j9dec0000000000000000001", "DEC-001", "Calm UI");
    store.save_decision(&mut dec).expect("save decision");

    let mut surf = make_surface("surf_01j9srf0000000000000000001", "Home");
    surf.validated_refs
        .insert(EntityId::from(dec.id.clone()), dec.rev_hash.clone());
    store.save_surface(&mut surf).expect("save surface");

    let mut layout = CanvasLayout::default();
    layout.nodes.insert(
        EntityId::from(surf.id.clone()),
        CanvasNodeLayout {
            x: 999.0,
            y: -42.5,
            collapsed: false,
            group: Some("Core".to_owned()),
        },
    );
    store.save_layout(&layout).expect("save layout");

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    assert_eq!(
        graph.stale_status(&EntityId::from(surf.id.clone())),
        StaleStatus::Fresh
    );
    assert_eq!(graph.run_diagnostics(DiagnosticScope::Stale).items, []);
}

#[test]
fn normative_decision_cycles_are_rejected_while_surface_navigation_cycles_are_allowed() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Test").expect("init");

    let mut d1 = make_decision("dec_01j9dec0000000000000000001", "DEC-001", "A");
    let mut d2 = make_decision("dec_01j9dec0000000000000000002", "DEC-002", "B");
    let mut d3 = make_decision("dec_01j9dec0000000000000000003", "DEC-003", "Self");
    d1.depends_on.push(d2.id.clone());
    d2.depends_on.push(d1.id.clone());
    d3.depends_on.push(d3.id.clone());
    store.save_decision(&mut d1).expect("save d1");
    store.save_decision(&mut d2).expect("save d2");
    store.save_decision(&mut d3).expect("save d3");

    let mut s1 = make_surface("surf_01j9srf0000000000000000001", "List");
    let mut s2 = make_surface("surf_01j9srf0000000000000000002", "Detail");
    s1.edges.push(SurfaceEdge {
        target_id: s2.id.clone(),
        kind: EdgeKind::Navigation,
        trigger: Some("Open".to_owned()),
        from_state: None,
        to_state: None,
        preserves_context: Some(true),
    });
    s2.edges.push(SurfaceEdge {
        target_id: s1.id.clone(),
        kind: EdgeKind::Navigation,
        trigger: Some("Back".to_owned()),
        from_state: None,
        to_state: None,
        preserves_context: Some(true),
    });
    store.save_surface(&mut s1).expect("save s1");
    store.save_surface(&mut s2).expect("save s2");

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let cycles = graph.find_decision_cycles();
    assert_eq!(cycles.len(), 2);
    assert!(graph.would_create_decision_cycle(&d1.id, &d2.id));
    assert!(graph.would_create_decision_cycle(&d1.id, &d1.id));

    let report = graph.run_diagnostics(DiagnosticScope::All);
    let cycle_errors: Vec<_> = report
        .items
        .iter()
        .filter(|i| i.code == DiagnosticCode::DecisionCycle)
        .collect();
    assert_eq!(cycle_errors.len(), 2);
    assert!(cycle_errors
        .iter()
        .all(|i| i.severity == DiagnosticSeverity::Error));
}

#[test]
fn missing_ref_is_materialized_and_blast_radius_returns_bfs_depths() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Test").expect("init");

    let mut d1 = make_decision("dec_01j9dec0000000000000000001", "DEC-001", "Root");
    store.save_decision(&mut d1).expect("save d1");

    let mut d2 = make_decision("dec_01j9dec0000000000000000002", "DEC-002", "Child");
    d2.depends_on.push(d1.id.clone());
    d2.validated_refs
        .insert(EntityId::from(d1.id.clone()), d1.rev_hash.clone());
    store.save_decision(&mut d2).expect("save d2");

    let mut s1 = make_surface("surf_01j9srf0000000000000000001", "Quotes");
    s1.validated_refs
        .insert(EntityId::from(d2.id.clone()), d2.rev_hash.clone());
    let missing_id = "dec_01j9dec0000000000000000099"
        .parse::<EntityId>()
        .expect("valid missing id");
    s1.validated_refs.insert(
        missing_id.clone(),
        "deadbeef".parse::<RevHash>().expect("valid hash"),
    );
    store.save_surface(&mut s1).expect("save s1");

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    assert!(graph.missing_refs().contains(&missing_id));

    let missing_diag = graph.run_diagnostics(DiagnosticScope::MissingRefs);
    assert_eq!(missing_diag.error_count, 1);
    assert_eq!(missing_diag.items[0].code, DiagnosticCode::MissingRef);

    let blast = graph.simulate_blast_radius(&d1.id).expect("blast radius");
    assert_eq!(blast.total, 2);
    assert_eq!(blast.impacted[0].id, EntityId::from(d2.id.clone()));
    assert_eq!(blast.impacted[0].depth, 1);
    assert_eq!(blast.impacted[1].id, EntityId::from(s1.id.clone()));
    assert_eq!(blast.impacted[1].depth, 2);
}

#[test]
fn context_packs_exclude_superseded_decisions_respect_budget_and_flag_untrusted_proposals() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Test").expect("init");

    let mut active = make_decision(
        "dec_01j9dec0000000000000000001",
        "DEC-001",
        "Active canonical decision",
    );
    store.save_decision(&mut active).expect("save active");

    let mut superseded = make_decision(
        "dec_01j9dec0000000000000000002",
        "DEC-002",
        "Old obsolete decision that must never leak",
    );
    superseded.status = DecisionStatus::Superseded;
    store
        .save_decision(&mut superseded)
        .expect("save superseded");

    let mut s1 = make_surface("surf_01j9srf0000000000000000001", "Quotes");
    let mut s2 = make_surface("surf_01j9srf0000000000000000002", "Quote Drawer");
    s1.validated_refs
        .insert(EntityId::from(active.id.clone()), active.rev_hash.clone());
    s1.validated_refs.insert(
        EntityId::from(superseded.id.clone()),
        superseded.rev_hash.clone(),
    );
    s1.edges.push(SurfaceEdge {
        target_id: s2.id.clone(),
        kind: EdgeKind::Navigation,
        trigger: Some("Edit".to_owned()),
        from_state: None,
        to_state: None,
        preserves_context: Some(true),
    });
    store.save_surface(&mut s1).expect("save s1");
    store.save_surface(&mut s2).expect("save s2");

    let prop = Proposal {
        id: "prop_01j9prp0000000000000000001"
            .parse::<ProposalId>()
            .expect("valid prop id"),
        author: "mcp:agent".to_owned(),
        lens: ProposalLens::Ergonomics,
        kind: ProposalKind::Finding,
        title: "Check empty state".to_owned(),
        rationale: "Improve onboarding".to_owned(),
        state: ProposalState::Pending,
        rejection_reason: None,
        created_at: ts(),
        target_ref: ProposalTargetRef {
            surface_id: Some(s1.id.clone()),
            decision_id: None,
        },
        patch: ProposalPatch::AddFinding {
            message: "Add CTA on empty table".to_owned(),
        },
    };
    store.save_local_proposal(&prop).expect("save proposal");

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));

    // N1 Macro index excludes superseded decisions.
    let macro_pack = graph.build_macro_index_pack();
    assert_eq!(macro_pack.active_decisions.len(), 1);
    assert_eq!(macro_pack.active_decisions[0].id, active.id);
    assert_eq!(macro_pack.surfaces.len(), 2);
    assert!(macro_pack.estimated_tokens > 0);

    // N2 Focused pack excludes superseded decisions and marks proposals untrusted.
    let target = EntityId::from(s1.id.clone());
    let focused = graph
        .build_focused_context_pack(&target, DEFAULT_FOCUSED_PACK_BUDGET)
        .expect("focused pack");
    assert!(focused.estimated_tokens <= DEFAULT_FOCUSED_PACK_BUDGET);
    assert!(focused
        .items
        .iter()
        .all(|item| item.id != EntityId::from(superseded.id.clone())));
    let prop_item = focused
        .items
        .iter()
        .find(|item| item.id == EntityId::from(prop.id.clone()))
        .expect("proposal included");
    assert!(prop_item.untrusted);
    assert_eq!(prop_item.provenance, "proposal:mcp:agent");

    // Tight budget truncates lower-priority items deterministically.
    let tight = graph
        .build_focused_context_pack(&target, 180)
        .expect("tight pack");
    assert!(tight.estimated_tokens <= 180);
    assert_ne!(tight.truncated_ids, []);

    // N2 refuses superseded decision as direct authoritative target.
    let err = graph
        .build_focused_context_pack(
            &EntityId::from(superseded.id.clone()),
            DEFAULT_FOCUSED_PACK_BUDGET,
        )
        .expect_err("superseded target rejected");
    assert!(matches!(err, GraphError::EntityNotFound(_)));

    // N3 Entity pack includes full fiche and marks proposals untrusted.
    let entity_pack = graph
        .build_entity_pack(&EntityId::from(prop.id))
        .expect("entity pack");
    assert_eq!(entity_pack.kind, "proposal");
    assert!(entity_pack.untrusted);
}

fn build_guest_and_scenarios(
    store: &RepoStore,
    dec: &Decision,
    s1: &Surface,
    s2: &Surface,
    s3: &Surface,
) -> (Persona, Scenario, Scenario, Scenario) {
    let mut guest = Persona {
        id: "pers_01j9prs0000000000000000001"
            .parse::<PersonaId>()
            .unwrap(),
        name: "Invité".to_owned(),
        role: "guest".to_owned(),
        plan: "free".to_owned(),
        context: "Découverte".to_owned(),
        frequency: UsageFrequency::Occasional,
        tech_comfort: TechComfort::Low,
        error_cost: ErrorCost::Low,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_access: BTreeMap::from([(s3.id.clone(), PersonaAccessLevel::Blocked)]),
        validated_refs: BTreeMap::from([(EntityId::from(dec.id.clone()), dec.rev_hash.clone())]),
    };
    store.save_persona(&mut guest).expect("save guest");

    let mut empty_scen = Scenario {
        id: "scen_01j9scn0000000000000000001"
            .parse::<ScenarioId>()
            .unwrap(),
        code: "SC-001".to_owned(),
        title: "Vide".to_owned(),
        goal: String::new(),
        persona_id: None,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        steps: Vec::new(),
        validated_refs: BTreeMap::new(),
    };
    store.save_scenario(&mut empty_scen).expect("save empty");

    let mut bad_scen = Scenario {
        id: "scen_01j9scn0000000000000000002"
            .parse::<ScenarioId>()
            .unwrap(),
        code: "SC-002".to_owned(),
        title: "Parcours bloqué".to_owned(),
        goal: "Détecter les trous".to_owned(),
        persona_id: Some(guest.id.clone()),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        steps: vec![
            ScenarioStep {
                surface_id: s1.id.clone(),
                state: SurfaceStateKey::Normal,
                action: "Entrer".to_owned(),
                expected_outcome: "Voir dashboard".to_owned(),
                friction_note: None,
            },
            ScenarioStep {
                surface_id: s2.id.clone(),
                state: SurfaceStateKey::Empty,
                action: "Ouvrir devis".to_owned(),
                expected_outcome: "Voir état vide".to_owned(),
                friction_note: None,
            },
            ScenarioStep {
                surface_id: s3.id.clone(),
                state: SurfaceStateKey::Normal,
                action: "Ouvrir facturation".to_owned(),
                expected_outcome: "Ne doit pas accéder".to_owned(),
                friction_note: None,
            },
        ],
        validated_refs: BTreeMap::from([(EntityId::from(dec.id.clone()), dec.rev_hash.clone())]),
    };
    store.save_scenario(&mut bad_scen).expect("save bad");

    let mut unauth_scen = Scenario {
        id: "scen_01j9scn0000000000000000003"
            .parse::<ScenarioId>()
            .unwrap(),
        code: "SC-003".to_owned(),
        title: "Refus attendu".to_owned(),
        goal: "Vérifier l'écran unauthorized".to_owned(),
        persona_id: Some(guest.id.clone()),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        steps: vec![ScenarioStep {
            surface_id: s3.id.clone(),
            state: SurfaceStateKey::Unauthorized,
            action: "Tenter facturation".to_owned(),
            expected_outcome: "Voir écran non autorisé".to_owned(),
            friction_note: None,
        }],
        validated_refs: BTreeMap::new(),
    };
    store.save_scenario(&mut unauth_scen).expect("save unauth");

    (guest, empty_scen, bad_scen, unauth_scen)
}

#[test]
fn ergonomics_linter_checks_scenarios_blast_radius_and_packs() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Scenarios test").expect("init");

    let mut dec = make_decision(
        "dec_01j9dec0000000000000000099",
        "DEC-099",
        "Guests cannot access billing",
    );
    store.save_decision(&mut dec).expect("save decision");

    let mut s1 = make_surface("surf_01j9srf0000000000000000010", "Dashboard");
    s1.states.normal = StateCoverage::Covered;
    let mut s2 = make_surface("surf_01j9srf0000000000000000011", "Quotes");
    s2.states.empty = StateCoverage::Missing;
    let mut s3 = make_surface("surf_01j9srf0000000000000000012", "Billing");
    s3.states.normal = StateCoverage::Covered;
    s3.states.unauthorized = StateCoverage::Covered;
    s1.edges.push(SurfaceEdge {
        target_id: s2.id.clone(),
        kind: EdgeKind::Navigation,
        trigger: Some("Voir devis".to_owned()),
        from_state: None,
        to_state: None,
        preserves_context: None,
    });
    for s in [&mut s1, &mut s2, &mut s3] {
        store.save_surface(s).expect("save surface");
    }

    let (guest, empty_scen, bad_scen, unauth_scen) =
        build_guest_and_scenarios(&store, &dec, &s1, &s2, &s3);

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let report = graph.run_diagnostics(DiagnosticScope::Ergonomics);
    let has_code = |code: DiagnosticCode, id: &EntityId| {
        report
            .items
            .iter()
            .any(|i| i.code == code && i.entity_id.as_ref() == Some(id))
    };
    assert!(has_code(
        DiagnosticCode::ScenarioEmpty,
        &EntityId::from(empty_scen.id.clone())
    ));
    assert!(has_code(
        DiagnosticCode::ScenarioMissingStepState,
        &EntityId::from(bad_scen.id.clone())
    ));
    assert!(has_code(
        DiagnosticCode::ScenarioBlockedStep,
        &EntityId::from(bad_scen.id.clone())
    ));
    assert!(has_code(
        DiagnosticCode::ScenarioBrokenTransition,
        &EntityId::from(bad_scen.id.clone())
    ));
    // Expected unauthorized state on a blocked surface MUST NOT emit ScenarioBlockedStep.
    assert!(!has_code(
        DiagnosticCode::ScenarioBlockedStep,
        &EntityId::from(unauth_scen.id.clone())
    ));

    assert_blast_radius_and_packs(&graph, &dec, &s1, &s2, &guest, &bad_scen, &unauth_scen);
}

fn assert_blast_radius_and_packs(
    graph: &ProductGraph,
    dec: &Decision,
    s1: &Surface,
    s2: &Surface,
    guest: &Persona,
    bad_scen: &Scenario,
    unauth_scen: &Scenario,
) {
    // Blast radius includes Persona and Scenario referencing the Decision.
    let blast = graph.simulate_blast_radius(&dec.id).expect("blast");
    assert_eq!(blast.total, 2);
    assert!(blast
        .impacted
        .iter()
        .any(|n| n.id == EntityId::from(guest.id.clone())));
    assert!(blast
        .impacted
        .iter()
        .any(|n| n.id == EntityId::from(bad_scen.id.clone())));

    // N1 / N2 / N3 packs include Personas & Scenarios.
    let macro_pack = graph.build_macro_index_pack();
    assert_eq!(macro_pack.personas.len(), 1);
    assert_eq!(macro_pack.scenarios.len(), 3);

    assert_eq!(
        graph
            .build_entity_pack(&EntityId::from(guest.id.clone()))
            .expect("persona entity pack")
            .kind,
        "persona"
    );
    assert_eq!(
        graph
            .build_entity_pack(&EntityId::from(bad_scen.id.clone()))
            .expect("scenario entity pack")
            .kind,
        "scenario"
    );

    let focused_scen = graph
        .build_focused_context_pack(
            &EntityId::from(bad_scen.id.clone()),
            DEFAULT_FOCUSED_PACK_BUDGET,
        )
        .expect("focused scenario pack");
    assert!(focused_scen
        .items
        .iter()
        .any(|item| item.id == EntityId::from(guest.id.clone())));
    assert!(focused_scen
        .items
        .iter()
        .any(|item| item.id == EntityId::from(s2.id.clone())));

    let focused_pers = graph
        .build_focused_context_pack(
            &EntityId::from(guest.id.clone()),
            DEFAULT_FOCUSED_PACK_BUDGET,
        )
        .expect("focused persona pack");
    assert!(focused_pers
        .items
        .iter()
        .any(|item| item.id == EntityId::from(unauth_scen.id.clone())));

    let focused_s1 = graph
        .build_focused_context_pack(&EntityId::from(s1.id.clone()), DEFAULT_FOCUSED_PACK_BUDGET)
        .expect("focused surface pack");
    assert!(focused_s1
        .items
        .iter()
        .any(|item| item.provenance == "store:scenario"));
}
