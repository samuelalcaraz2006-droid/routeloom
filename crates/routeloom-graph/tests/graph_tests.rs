use std::collections::BTreeMap;
use std::fs;

use chrono::{TimeZone, Utc};
use routeloom_graph::{
    CompileOptions, DiagnosticScope, GraphError, ProductGraph, DEFAULT_FOCUSED_PACK_BUDGET,
    DEFAULT_INGESTION_PACK_BUDGET, DEFAULT_PAGE_IA_PACK_BUDGET,
};
use routeloom_model::{
    BindingConfidence, BindingOrigin, BusinessRule, CanvasLayout, CanvasNodeLayout, CodeBinding,
    Decision, DecisionId, DecisionStatus, DiagnosticCode, DiagnosticSeverity, DomainObject,
    EdgeKind, EntityId, ErrorCost, Fidelity, ObjectField, ObjectId, OffAppChannel, PageObjectRole,
    Persona, PersonaAccessLevel, PersonaId, Proposal, ProposalId, ProposalKind, ProposalLens,
    ProposalPatch, ProposalState, ProposalTargetRef, ReadingPriority, RelativePath, RevHash,
    RlsPermissions, RuleId, RuleSeverity, Scenario, ScenarioId, ScenarioStep, StaleReason,
    StaleStatus, StateCoverage, Surface, SurfaceArchetype, SurfaceEdge, SurfaceId, SurfaceKind,
    SurfaceStateKey, SurfaceStates, SurfaceStatus, TechComfort, TrackerLink, TrackerLinksFile,
    TrackerProvider, TrackerTicketStatus, UsageFrequency, WireframeBlock, WireframeSpec,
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
        field_constraints: None,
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

#[allow(clippy::too_many_lines)]
fn build_security_fixture(store: &RepoStore) -> (Decision, Surface, DomainObject, BusinessRule) {
    let mut dec = make_decision("dec_01j9dec0000000000000000077", "DEC-077", "Strict RLS");
    store.save_decision(&mut dec).expect("save dec");

    let mut quotes_surf = make_surface("surf_01j9srf0000000000000000077", "Quotes Editor");
    quotes_surf.validated_refs.insert(
        EntityId::from(dec.id.clone()),
        "deadbeef".parse::<RevHash>().unwrap(), // intentionally stale!
    );
    store.save_surface(&mut quotes_surf).expect("save surface");

    let mut guest = Persona {
        id: "pers_01j9prs0000000000000000071"
            .parse::<PersonaId>()
            .unwrap(),
        name: "Invité".to_owned(),
        role: "guest".to_owned(),
        plan: "free".to_owned(),
        context: String::new(),
        frequency: UsageFrequency::Occasional,
        tech_comfort: TechComfort::Low,
        error_cost: ErrorCost::Low,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        // Allowed by default on quotes_surf, but has ZERO RLS rights below -> asymmetry (a)
        surface_access: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };
    store.save_persona(&mut guest).expect("save guest");

    let mut blocked_editor = Persona {
        id: "pers_01j9prs0000000000000000072"
            .parse::<PersonaId>()
            .unwrap(),
        name: "Auditeur".to_owned(),
        role: "auditor".to_owned(),
        plan: "pro".to_owned(),
        context: String::new(),
        frequency: UsageFrequency::Weekly,
        tech_comfort: TechComfort::High,
        error_cost: ErrorCost::High,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        // Blocked in UI, yet holds update=true in RLS below -> asymmetry (b)
        surface_access: BTreeMap::from([(quotes_surf.id.clone(), PersonaAccessLevel::Blocked)]),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };
    store
        .save_persona(&mut blocked_editor)
        .expect("save auditor");

    let mut admin = Persona {
        id: "pers_01j9prs0000000000000000073"
            .parse::<PersonaId>()
            .unwrap(),
        name: "Admin".to_owned(),
        role: "admin".to_owned(),
        plan: "pro".to_owned(),
        context: String::new(),
        frequency: UsageFrequency::Daily,
        tech_comfort: TechComfort::High,
        error_cost: ErrorCost::High,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_access: BTreeMap::from([(quotes_surf.id.clone(), PersonaAccessLevel::Allowed)]),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };
    store.save_persona(&mut admin).expect("save admin");

    let mut quote_obj = DomainObject {
        id: "obj_01j90bj0000000000000000071"
            .parse::<ObjectId>()
            .unwrap(),
        name: "Quote".to_owned(),
        description: "Devis client".to_owned(),
        table_name: None,
        rls_enabled: None,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: vec![
            "GET /api/quotes".to_owned(),
            "PATCH /api/quotes/:id".to_owned(),
        ],
        fields: vec![ObjectField {
            name: "amount_cents".to_owned(),
            field_type: "i64".to_owned(),
            required: true,
            notes: "Positif".to_owned(),
        }],
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::from([
            (
                guest.id.clone(),
                RlsPermissions {
                    read: false,
                    create: false,
                    update: false,
                    delete: false,
                },
            ),
            (
                blocked_editor.id.clone(),
                RlsPermissions {
                    read: true,
                    create: false,
                    update: true,
                    delete: false,
                },
            ),
            (
                admin.id.clone(),
                RlsPermissions {
                    read: true,
                    create: true,
                    update: true,
                    delete: true,
                },
            ),
        ]),
        validated_refs: BTreeMap::from([(EntityId::from(dec.id.clone()), dec.rev_hash.clone())]),
        lifecycle: None,
    };
    store.save_object(&mut quote_obj).expect("save quote_obj");

    let mut empty_rls_obj = DomainObject {
        id: "obj_01j90bj0000000000000000072"
            .parse::<ObjectId>()
            .unwrap(),
        name: "Invoice".to_owned(),
        description: "Facture sans RLS".to_owned(),
        table_name: None,
        rls_enabled: None,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    store
        .save_object(&mut empty_rls_obj)
        .expect("save empty_rls_obj");

    let mut bound_rule = BusinessRule {
        id: "rm_01j9rm00000000000000000071".parse::<RuleId>().unwrap(),
        code: "RM-001".to_owned(),
        title: "Édition devis sécurisée".to_owned(),
        statement: "Seuls les rôles autorisés peuvent éditer un devis.".to_owned(),
        severity: RuleSeverity::Must,
        object_id: Some(quote_obj.id.clone()),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_ids: vec![quotes_surf.id.clone()],
        validated_refs: BTreeMap::from([(EntityId::from(dec.id.clone()), dec.rev_hash.clone())]),
    };
    store.save_rule(&mut bound_rule).expect("save bound_rule");

    let mut unbound_rule = BusinessRule {
        id: "rm_01j9rm00000000000000000072".parse::<RuleId>().unwrap(),
        code: "RM-002".to_owned(),
        title: "Règle orpheline".to_owned(),
        statement: "Non reliée pour l'instant.".to_owned(),
        severity: RuleSeverity::Info,
        object_id: None,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_ids: Vec::new(),
        validated_refs: BTreeMap::new(),
    };
    store
        .save_rule(&mut unbound_rule)
        .expect("save unbound_rule");

    let mut dup_rule = BusinessRule {
        id: "rm_01j9rm00000000000000000073".parse::<RuleId>().unwrap(),
        code: "RM-001".to_owned(),
        title: "Doublon RM-001".to_owned(),
        statement: "Code en doublon.".to_owned(),
        severity: RuleSeverity::Should,
        object_id: Some(quote_obj.id.clone()),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_ids: Vec::new(),
        validated_refs: BTreeMap::new(),
    };
    store.save_rule(&mut dup_rule).expect("save dup_rule");

    let mut scen = Scenario {
        id: "scen_01j9scn0000000000000000071"
            .parse::<ScenarioId>()
            .unwrap(),
        code: "SC-071".to_owned(),
        title: "Éditer un devis".to_owned(),
        goal: "Valider un devis conforme".to_owned(),
        persona_id: Some(admin.id),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        steps: vec![ScenarioStep {
            surface_id: quotes_surf.id.clone(),
            state: SurfaceStateKey::Normal,
            action: "Modifier le montant".to_owned(),
            expected_outcome: "Devis enregistré".to_owned(),
            friction_note: None,
        }],
        validated_refs: BTreeMap::new(),
    };
    store.save_scenario(&mut scen).expect("save scenario");

    let links = TrackerLinksFile {
        links: vec![
            TrackerLink {
                id: "trk_stale".to_owned(),
                entity_id: EntityId::from(quotes_surf.id.clone()),
                provider: TrackerProvider::Linear,
                ticket_key: "ENG-101".to_owned(),
                title: "Build quotes editor".to_owned(),
                url: None,
                layer: "front".to_owned(),
                status: TrackerTicketStatus::InProgress,
                created_at: ts(),
                updated_at: ts(),
            },
            TrackerLink {
                id: "trk_todo".to_owned(),
                entity_id: EntityId::from(quotes_surf.id.clone()),
                provider: TrackerProvider::Linear,
                ticket_key: "ENG-102".to_owned(),
                title: "Todo ticket ignored".to_owned(),
                url: None,
                layer: "front".to_owned(),
                status: TrackerTicketStatus::Todo,
                created_at: ts(),
                updated_at: ts(),
            },
        ],
    };
    store.save_tracker_links(&links).expect("save links");

    (dec, quotes_surf, quote_obj, bound_rule)
}

#[test]
fn security_pass_duplicate_rule_code_packs_and_compiler_work_end_to_end() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store
        .init("demo-saas", "Security & Compiler")
        .expect("init");

    let (dec, quotes_surf, quote_obj, bound_rule) = build_security_fixture(&store);
    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));

    // Security scope checks all 4 Functional Security Pass diagnostics.
    let sec = graph.run_diagnostics(DiagnosticScope::Security);
    let asymmetries: Vec<_> = sec
        .items
        .iter()
        .filter(|i| i.code == DiagnosticCode::RlsUiAsymmetry)
        .collect();
    assert_eq!(
        asymmetries.len(),
        2,
        "expected both (a) and (b) asymmetries"
    );
    assert!(asymmetries
        .iter()
        .all(|i| i.severity == DiagnosticSeverity::Warning));

    assert!(sec
        .items
        .iter()
        .any(|i| i.code == DiagnosticCode::ObjectMissingRls
            && i.severity == DiagnosticSeverity::Warning));
    assert!(sec
        .items
        .iter()
        .any(|i| i.code == DiagnosticCode::RuleUnbound && i.severity == DiagnosticSeverity::Info));

    let stale_tickets: Vec<_> = sec
        .items
        .iter()
        .filter(|i| i.code == DiagnosticCode::StaleTrackerTicket)
        .collect();
    assert_eq!(
        stale_tickets.len(),
        1,
        "only InProgress/Done tracker links targeting stale entities should warn"
    );

    // Scope All includes security diagnostics + DuplicateCode for RM-001.
    let all = graph.run_diagnostics(DiagnosticScope::All);
    assert!(all
        .items
        .iter()
        .any(|i| i.code == DiagnosticCode::DuplicateCode && i.message.contains("RM-001")));
    assert!(all
        .items
        .iter()
        .any(|i| i.code == DiagnosticCode::RlsUiAsymmetry));

    // Blast radius includes rule and object referencing DEC-077.
    let blast = graph.simulate_blast_radius(&dec.id).expect("blast");
    assert!(blast
        .impacted
        .iter()
        .any(|n| n.id == EntityId::from(bound_rule.id.clone())));
    assert!(blast
        .impacted
        .iter()
        .any(|n| n.id == EntityId::from(quote_obj.id.clone())));

    assert_rule_object_packs_and_compiler(&graph, &quotes_surf, &quote_obj, &bound_rule);
}

fn assert_rule_object_packs_and_compiler(
    graph: &ProductGraph,
    quotes_surf: &Surface,
    quote_obj: &DomainObject,
    bound_rule: &BusinessRule,
) {
    // N1 / N2 / N3 packs include rules & objects + linked rules in surface N2 pack.
    let macro_pack = graph.build_macro_index_pack();
    assert_eq!(macro_pack.rules.len(), 3);
    assert_eq!(macro_pack.objects.len(), 2);

    assert_eq!(
        graph
            .build_entity_pack(&EntityId::from(bound_rule.id.clone()))
            .expect("rule entity pack")
            .kind,
        "rule"
    );
    assert_eq!(
        graph
            .build_entity_pack(&EntityId::from(quote_obj.id.clone()))
            .expect("object entity pack")
            .kind,
        "object"
    );

    let focused_surf = graph
        .build_focused_context_pack(
            &EntityId::from(quotes_surf.id.clone()),
            DEFAULT_FOCUSED_PACK_BUDGET,
        )
        .expect("focused surf");
    assert!(focused_surf
        .items
        .iter()
        .any(|i| i.id == EntityId::from(bound_rule.id.clone()) && i.provenance == "store:rule"));

    let focused_rule = graph
        .build_focused_context_pack(
            &EntityId::from(bound_rule.id.clone()),
            DEFAULT_FOCUSED_PACK_BUDGET,
        )
        .expect("focused rule");
    assert!(focused_rule
        .items
        .iter()
        .any(|i| i.id == EntityId::from(quote_obj.id.clone())));

    let focused_obj = graph
        .build_focused_context_pack(
            &EntityId::from(quote_obj.id.clone()),
            DEFAULT_FOCUSED_PACK_BUDGET,
        )
        .expect("focused obj");
    assert!(focused_obj
        .items
        .iter()
        .any(|i| i.id == EntityId::from(bound_rule.id.clone())));

    // Deterministic offline compiler produces spec, 4-milestone roadmap, and 4 ticket layers.
    let b1 = graph.compile_product_spec();
    let b2 = graph.compile_product_spec();
    assert_eq!(b1.project_name, "demo-saas");
    assert_eq!(b1.spec_markdown, b2.spec_markdown);
    assert_eq!(b1.roadmap_markdown, b2.roadmap_markdown);
    assert_eq!(b1.tickets, b2.tickets);
    assert!(b1.spec_markdown.contains("RM-001"));
    assert!(b1.spec_markdown.contains("Quote"));
    assert!(b1.roadmap_markdown.contains("Jalon 1"));
    assert!(b1.roadmap_markdown.contains("Jalon 2"));
    assert!(b1.roadmap_markdown.contains("Jalon 3"));
    assert!(b1.roadmap_markdown.contains("Jalon 4"));

    for expected_layer in ["back", "front", "tests", "product"] {
        assert!(
            b1.tickets.iter().any(|t| t.layer == expected_layer),
            "missing compiled ticket layer `{expected_layer}`"
        );
    }
}

#[test]
fn external_entry_and_off_app_skip_orphan_surface_and_na_state_is_not_missing() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Orphan rules").expect("init");

    let mut isolated = make_surface("surf_01j9srf0000000000000000101", "Isolated Page");
    let mut entry = make_surface("surf_01j9srf0000000000000000102", "Marketing Landing");
    entry.external_entry = true;
    let mut email = make_surface("surf_01j9srf0000000000000000103", "Welcome Email");
    email.kind = SurfaceKind::OffApp;
    email.channel = Some(OffAppChannel::Email);
    email.states = SurfaceStates {
        normal: StateCoverage::Covered,
        empty: StateCoverage::Na,
        loading: StateCoverage::Na,
        error: StateCoverage::Covered,
        unauthorized: StateCoverage::Na,
    };

    for s in [&mut isolated, &mut entry, &mut email] {
        store.save_surface(s).expect("save surface");
    }

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let ergo = graph.run_diagnostics(DiagnosticScope::Ergonomics);
    let orphans: Vec<_> = ergo
        .items
        .iter()
        .filter(|i| i.code == DiagnosticCode::OrphanSurface)
        .filter_map(|i| i.entity_id.as_ref())
        .collect();

    assert_eq!(orphans, vec![&EntityId::from(isolated.id)]);
    assert_eq!(routeloom_graph::missing_states_for(&email), []);
}

#[test]
#[allow(clippy::too_many_lines)]
fn direct_object_refs_trigger_rls_ui_asymmetry_and_disabled_rls_warns_without_personas() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Direct refs").expect("init");

    // Disabled RLS warns even when zero personas exist.
    let mut disabled_obj = DomainObject {
        id: "obj_01j90bj0000000000000000101"
            .parse::<ObjectId>()
            .unwrap(),
        name: "AuditLog".to_owned(),
        description: "No SQL RLS".to_owned(),
        table_name: Some("audit_logs".to_owned()),
        rls_enabled: Some(false),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    store.save_object(&mut disabled_obj).expect("save disabled");
    let g_no_personas = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let sec_no_personas = g_no_personas.run_diagnostics(DiagnosticScope::Security);
    assert!(sec_no_personas
        .items
        .iter()
        .any(|i| i.code == DiagnosticCode::ObjectMissingRls
            && i.entity_id.as_ref() == Some(&EntityId::from(disabled_obj.id.clone()))));

    // Add persona + protected object linked directly via surface.object_refs (no BusinessRule).
    let mut guest = Persona {
        id: "pers_01j9prs0000000000000000101"
            .parse::<PersonaId>()
            .unwrap(),
        name: "Guest".to_owned(),
        role: "guest".to_owned(),
        plan: "free".to_owned(),
        context: String::new(),
        frequency: UsageFrequency::Occasional,
        tech_comfort: TechComfort::Low,
        error_cost: ErrorCost::Low,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_access: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };
    let mut blocked_mgr = guest.clone();
    blocked_mgr.id = "pers_01j9prs0000000000000000102"
        .parse::<PersonaId>()
        .unwrap();
    blocked_mgr.name = "Manager".to_owned();
    blocked_mgr.role = "manager".to_owned();

    let mut protected_obj = DomainObject {
        id: "obj_01j90bj0000000000000000102"
            .parse::<ObjectId>()
            .unwrap(),
        name: "Order".to_owned(),
        description: "Orders".to_owned(),
        table_name: Some("orders".to_owned()),
        rls_enabled: Some(true),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::from([
            (guest.id.clone(), RlsPermissions::default()),
            (
                blocked_mgr.id.clone(),
                RlsPermissions {
                    read: true,
                    create: false,
                    update: true,
                    delete: false,
                },
            ),
        ]),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    store.save_object(&mut protected_obj).expect("save order");

    let mut surf = make_surface("surf_01j9srf0000000000000000104", "Orders Page");
    surf.object_refs.push(protected_obj.id.clone());
    store.save_surface(&mut surf).expect("save orders surface");

    blocked_mgr
        .surface_access
        .insert(surf.id.clone(), PersonaAccessLevel::Blocked);
    store.save_persona(&mut guest).expect("save guest");
    store.save_persona(&mut blocked_mgr).expect("save mgr");

    // Also add a BusinessRule linking the same (surface, object) to verify deduplication.
    let mut rule = BusinessRule {
        id: "rm_01j9rm00000000000000000101".parse::<RuleId>().unwrap(),
        code: "RM-101".to_owned(),
        title: "Orders rule".to_owned(),
        statement: "Protected by RLS.".to_owned(),
        severity: RuleSeverity::Must,
        object_id: Some(protected_obj.id.clone()),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_ids: vec![surf.id.clone()],
        validated_refs: BTreeMap::new(),
    };
    store.save_rule(&mut rule).expect("save rule");

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let sec = graph.run_diagnostics(DiagnosticScope::Security);
    let asymmetries: Vec<_> = sec
        .items
        .iter()
        .filter(|i| i.code == DiagnosticCode::RlsUiAsymmetry)
        .collect();
    assert_eq!(asymmetries.len(), 2, "must deduplicate rule + object_refs");

    // Remove the rule -> direct object_refs alone still detects both asymmetries.
    let _ = fs::remove_file(
        dir.path()
            .join(".routeloom/rules/rm_01j9rm00000000000000000101.toml"),
    );
    let graph_no_rule = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let sec_no_rule = graph_no_rule.run_diagnostics(DiagnosticScope::Security);
    let asymmetries_direct: Vec<_> = sec_no_rule
        .items
        .iter()
        .filter(|i| i.code == DiagnosticCode::RlsUiAsymmetry)
        .collect();
    assert_eq!(asymmetries_direct.len(), 2);

    // Exactly one ObjectMissingRls for disabled_obj (no double emission).
    let missing_rls: Vec<_> = sec_no_rule
        .items
        .iter()
        .filter(|i| i.code == DiagnosticCode::ObjectMissingRls)
        .collect();
    assert_eq!(missing_rls.len(), 1);
}

#[test]
fn ingestion_pack_shape_and_token_budget_hold_for_large_graphs() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Ingestion pack").expect("init");

    for idx in 0..35_u32 {
        let mut s = make_surface(
            &format!("surf_01j9srf000000000000000{idx:04}"),
            &format!("Route {idx}"),
        );
        s.summary = format!("Discovered route /app/item-{idx}");
        s.zone = Some(if idx % 2 == 0 {
            "billing".to_owned()
        } else {
            "crm".to_owned()
        });
        s.code_binding = Some(CodeBinding {
            route_pattern: format!("/app/item-{idx}"),
            entry_file: format!("app/item-{idx}/page.tsx")
                .parse::<RelativePath>()
                .unwrap(),
            fingerprint: "abc".to_owned(),
            origin: BindingOrigin::ScannerNextjs,
            confidence: BindingConfidence::Exact,
        });
        store.save_surface(&mut s).expect("save surface");
    }

    for idx in 0..40_u32 {
        let mut obj = DomainObject {
            id: format!("obj_01j90bj000000000000000{idx:04}")
                .parse::<ObjectId>()
                .unwrap(),
            name: format!("Entity{idx}"),
            description: "Table".to_owned(),
            table_name: Some(format!("entities_{idx}")),
            rls_enabled: Some(idx % 5 != 0),
            created_at: ts(),
            updated_at: ts(),
            rev_hash: "00000000".parse().unwrap(),
            endpoints: Vec::new(),
            fields: Vec::new(),
            raw_policies: Vec::new(),
            endpoint_audits: Vec::new(),
            rls_matrix: BTreeMap::new(),
            validated_refs: BTreeMap::new(),
            lifecycle: None,
        };
        store.save_object(&mut obj).expect("save obj");
    }

    let draft = Proposal {
        id: "prop_01j9prp0000000000000000201"
            .parse::<ProposalId>()
            .unwrap(),
        author: "mcp:agent".to_owned(),
        lens: ProposalLens::Explorer,
        kind: ProposalKind::PersonaDraft,
        title: "Draft persona".to_owned(),
        rationale: "Onboarding".to_owned(),
        state: ProposalState::Pending,
        rejection_reason: None,
        created_at: ts(),
        target_ref: ProposalTargetRef::default(),
        patch: ProposalPatch::CreatePersona {
            name: "Admin".to_owned(),
            role: "admin".to_owned(),
            plan: "pro".to_owned(),
            context: "Owner".to_owned(),
        },
    };
    store.save_local_proposal(&draft).expect("save draft");

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let pack = graph.build_ingestion_pack();

    assert_eq!(pack["total_objects"], 40);
    assert_eq!(pack["objects_missing_rls_count"], 40);
    assert_eq!(pack["pending_persona_drafts"], 1);
    assert!(pack["zones"].as_array().expect("zones").len() >= 2);
    assert!(
        pack["surfaces_without_intent"]
            .as_array()
            .expect("surfaces_without_intent")
            .len()
            <= 20
    );
    assert!(pack["instructions"]
        .as_str()
        .expect("instructions")
        .contains("propose_change"));
    let est = pack["estimated_tokens"].as_u64().expect("estimated_tokens");
    assert!(
        est > 0 && est <= DEFAULT_INGESTION_PACK_BUDGET as u64,
        "ingestion pack exceeded budget: {est}"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn compile_only_gaps_filters_completed_entities_and_groups_milestone_2_by_zone() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Only gaps").expect("init");

    let mut admin = Persona {
        id: "pers_01j9prs0000000000000000301"
            .parse::<PersonaId>()
            .unwrap(),
        name: "Admin".to_owned(),
        role: "admin".to_owned(),
        plan: "pro".to_owned(),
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
    store.save_persona(&mut admin).expect("save admin");

    let mut done_obj = DomainObject {
        id: "obj_01j90bj0000000000000000301"
            .parse::<ObjectId>()
            .unwrap(),
        name: "ProtectedObject".to_owned(),
        description: "Has RLS".to_owned(),
        table_name: Some("protected_items".to_owned()),
        rls_enabled: Some(true),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::from([(
            admin.id.clone(),
            RlsPermissions {
                read: true,
                create: true,
                update: true,
                delete: true,
            },
        )]),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    let mut gap_obj = DomainObject {
        id: "obj_01j90bj0000000000000000302"
            .parse::<ObjectId>()
            .unwrap(),
        name: "UnprotectedObject".to_owned(),
        description: "Missing RLS".to_owned(),
        table_name: Some("open_items".to_owned()),
        rls_enabled: Some(false),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    store.save_object(&mut done_obj).expect("save done_obj");
    store.save_object(&mut gap_obj).expect("save gap_obj");

    let mut complete_surf = make_surface("surf_01j9srf0000000000000000301", "Complete Screen");
    complete_surf.zone = Some("billing".to_owned());
    complete_surf.external_entry = true;
    complete_surf.states = SurfaceStates {
        normal: StateCoverage::Covered,
        empty: StateCoverage::Covered,
        loading: StateCoverage::Covered,
        error: StateCoverage::Covered,
        unauthorized: StateCoverage::Na,
    };

    let mut missing_state_surf = make_surface("surf_01j9srf0000000000000000302", "Billing Gaps");
    missing_state_surf.zone = Some("billing".to_owned());
    missing_state_surf.external_entry = true;
    missing_state_surf.states.normal = StateCoverage::Covered;

    let mut ghost_surf = make_surface("surf_01j9srf0000000000000000303", "Future Screen");
    ghost_surf.status = SurfaceStatus::Ghost;
    ghost_surf.external_entry = true;

    for s in [&mut complete_surf, &mut missing_state_surf, &mut ghost_surf] {
        store.save_surface(s).expect("save surface");
    }

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let full = graph.compile_product_spec();
    let gaps = graph.compile_product_spec_with_options(CompileOptions { only_gaps: true });

    assert!(full
        .tickets
        .iter()
        .any(|t| t.title.contains("Complete Screen")));
    assert!(full
        .tickets
        .iter()
        .any(|t| t.title.contains("ProtectedObject")));

    assert!(!gaps
        .tickets
        .iter()
        .any(|t| t.title.contains("Complete Screen")));
    assert!(!gaps
        .tickets
        .iter()
        .any(|t| t.title.contains("ProtectedObject")));
    assert!(gaps
        .tickets
        .iter()
        .any(|t| t.title.contains("Billing Gaps")));
    assert!(gaps
        .tickets
        .iter()
        .any(|t| t.title.contains("Future Screen")));
    assert!(gaps
        .tickets
        .iter()
        .any(|t| t.title.contains("UnprotectedObject")));

    let billing_ticket = gaps
        .tickets
        .iter()
        .find(|t| t.title.contains("Billing Gaps"))
        .expect("billing ticket");
    assert!(billing_ticket.labels.contains(&"zone:billing".to_owned()));

    let future_ticket = gaps
        .tickets
        .iter()
        .find(|t| t.title.contains("Future Screen"))
        .expect("future ticket");
    assert!(!future_ticket.labels.iter().any(|l| l.starts_with("zone:")));

    assert!(gaps.roadmap_markdown.contains("### Zone : Non classé"));
    assert!(gaps.roadmap_markdown.contains("### Zone : billing"));
    let idx_unclassified = gaps
        .roadmap_markdown
        .find("### Zone : Non classé")
        .expect("unclassified heading");
    let idx_billing = gaps
        .roadmap_markdown
        .find("### Zone : billing")
        .expect("billing heading");
    assert!(
        idx_unclassified < idx_billing,
        "zones in Milestone 2 must be sorted alphabetically"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn rls_ui_asymmetry_silences_unconfigured_direct_refs_and_groups_tickets_by_surface() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "RLS noise grouping").expect("init");

    let mk_persona = |id: &str, name: &str, role: &str| Persona {
        id: id.parse::<PersonaId>().unwrap(),
        name: name.to_owned(),
        role: role.to_owned(),
        plan: "pro".to_owned(),
        context: String::new(),
        frequency: UsageFrequency::Daily,
        tech_comfort: TechComfort::Medium,
        error_cost: ErrorCost::Medium,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_access: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };

    let mut admin = mk_persona("pers_01j9prs0000000000000000401", "Admin", "admin");
    let mut viewer = mk_persona("pers_01j9prs0000000000000000402", "Viewer", "viewer");
    let mut unconfigured = mk_persona("pers_01j9prs0000000000000000403", "Observer", "observer");

    let mut orders = DomainObject {
        id: "obj_01j90bj0000000000000000401"
            .parse::<ObjectId>()
            .unwrap(),
        name: "Order".to_owned(),
        description: "Orders".to_owned(),
        table_name: Some("orders".to_owned()),
        rls_enabled: Some(true),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        // `unconfigured` is deliberately absent from rls_matrix and surface_access.
        rls_matrix: BTreeMap::from([
            (admin.id.clone(), RlsPermissions::default()),
            (
                viewer.id.clone(),
                RlsPermissions {
                    read: true,
                    create: false,
                    update: true,
                    delete: false,
                },
            ),
        ]),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    let mut invoices = DomainObject {
        id: "obj_01j90bj0000000000000000402"
            .parse::<ObjectId>()
            .unwrap(),
        name: "Invoice".to_owned(),
        description: "Invoices".to_owned(),
        table_name: Some("invoices".to_owned()),
        rls_enabled: Some(true),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::from([(admin.id.clone(), RlsPermissions::default())]),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    store.save_object(&mut orders).expect("save orders");
    store.save_object(&mut invoices).expect("save invoices");

    let mut surf = make_surface("surf_01j9srf0000000000000000401", "Orders Console");
    surf.object_refs = vec![orders.id.clone(), invoices.id.clone()];
    store.save_surface(&mut surf).expect("save surface");

    admin
        .surface_access
        .insert(surf.id.clone(), PersonaAccessLevel::Allowed);
    viewer
        .surface_access
        .insert(surf.id.clone(), PersonaAccessLevel::Blocked);
    for p in [&mut admin, &mut viewer, &mut unconfigured] {
        store.save_persona(p).expect("save persona");
    }

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let sec = graph.run_diagnostics(DiagnosticScope::Security);
    let asymmetries: Vec<_> = sec
        .items
        .iter()
        .filter(|i| i.code == DiagnosticCode::RlsUiAsymmetry)
        .collect();

    // Expected: admin/orders, viewer/orders, admin/invoices (3 total; observer silenced on both).
    assert_eq!(
        asymmetries.len(),
        3,
        "unexpected asymmetries: {asymmetries:?}"
    );
    assert!(
        !asymmetries.iter().any(|i| i.message.contains("Observer")),
        "unconfigured persona absent from rls_matrix must be silenced on direct object_refs"
    );

    // Compiler groups all 3 RLS/UI asymmetries on the same surface into exactly 1 urgent ticket.
    let bundle = graph.compile_product_spec();
    let rls_tickets: Vec<_> = bundle
        .tickets
        .iter()
        .filter(|t| t.labels.contains(&"rls".to_owned()) && t.layer == "tests")
        .collect();
    assert_eq!(rls_tickets.len(), 1);
    assert_eq!(rls_tickets[0].priority, "urgent");
    assert!(rls_tickets[0].title.contains("3 asymétrie(s)"));
    assert!(rls_tickets[0].title.contains("Orders Console"));
}

#[test]
#[allow(clippy::too_many_lines)]
fn analyze_page_ia_ranks_objects_budgets_p1_simulates_personas_and_fits_pack_budget() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store.init("demo-saas", "Page IA").expect("init");

    let mut admin = Persona {
        id: "pers_01j9prs0000000000000000501"
            .parse::<PersonaId>()
            .unwrap(),
        name: "Admin".to_owned(),
        role: "admin".to_owned(),
        plan: "pro".to_owned(),
        context: String::new(),
        frequency: UsageFrequency::Daily,
        tech_comfort: TechComfort::High,
        error_cost: ErrorCost::Medium,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_access: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };
    let mut viewer = Persona {
        id: "pers_01j9prs0000000000000000502"
            .parse::<PersonaId>()
            .unwrap(),
        name: "Viewer".to_owned(),
        role: "viewer".to_owned(),
        plan: "free".to_owned(),
        context: String::new(),
        frequency: UsageFrequency::Weekly,
        tech_comfort: TechComfort::Medium,
        error_cost: ErrorCost::Low,
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        surface_access: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };

    let full_crud = RlsPermissions {
        read: true,
        create: true,
        update: true,
        delete: true,
    };
    let read_only = RlsPermissions {
        read: true,
        create: false,
        update: false,
        delete: false,
    };

    let mut orders = DomainObject {
        id: "obj_01j90bj0000000000000000501"
            .parse::<ObjectId>()
            .unwrap(),
        name: "Order".to_owned(),
        description: "Customer orders".to_owned(),
        table_name: Some("orders".to_owned()),
        rls_enabled: Some(true),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: (0..6)
            .map(|i| ObjectField {
                name: format!("field_{i}"),
                field_type: "text".to_owned(),
                required: i == 0,
                notes: String::new(),
            })
            .collect(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::from([
            (admin.id.clone(), full_crud),
            (viewer.id.clone(), read_only),
        ]),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    let mut invoices = DomainObject {
        id: "obj_01j90bj0000000000000000502"
            .parse::<ObjectId>()
            .unwrap(),
        name: "Invoice".to_owned(),
        description: "Linked invoices".to_owned(),
        table_name: Some("invoices".to_owned()),
        rls_enabled: Some(true),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::from([
            (admin.id.clone(), full_crud),
            (viewer.id.clone(), RlsPermissions::default()),
        ]),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    let mut audit_logs = DomainObject {
        id: "obj_01j90bj0000000000000000503"
            .parse::<ObjectId>()
            .unwrap(),
        name: "AuditLog".to_owned(),
        description: "System audit trail".to_owned(),
        table_name: Some("audit_logs".to_owned()),
        rls_enabled: Some(true),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::from([
            (admin.id.clone(), read_only),
            (viewer.id.clone(), RlsPermissions::default()),
        ]),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    for obj in [&mut orders, &mut invoices, &mut audit_logs] {
        store.save_object(obj).expect("save object");
    }

    let mut detail = make_surface("surf_01j9srf0000000000000000502", "Order Detail");
    detail.code_binding = Some(CodeBinding {
        route_pattern: "/orders/[id]".to_owned(),
        entry_file: "app/orders/[id]/page.tsx".parse::<RelativePath>().unwrap(),
        fingerprint: "det".to_owned(),
        origin: BindingOrigin::ScannerNextjs,
        confidence: BindingConfidence::Exact,
    });
    let mut list = make_surface("surf_01j9srf0000000000000000501", "Orders");
    list.code_binding = Some(CodeBinding {
        route_pattern: "/orders".to_owned(),
        entry_file: "app/orders/page.tsx".parse::<RelativePath>().unwrap(),
        fingerprint: "lst".to_owned(),
        origin: BindingOrigin::ScannerNextjs,
        confidence: BindingConfidence::Exact,
    });
    list.object_refs = vec![
        orders.id.clone(),
        invoices.id.clone(),
        audit_logs.id.clone(),
    ];
    list.edges.push(SurfaceEdge {
        target_id: detail.id.clone(),
        kind: EdgeKind::Navigation,
        trigger: Some("open".to_owned()),
        from_state: None,
        to_state: None,
        preserves_context: Some(true),
    });
    store.save_surface(&mut detail).expect("save detail");
    store.save_surface(&mut list).expect("save list");

    let mut rule = BusinessRule {
        id: "rm_01j9rm00000000000000000501".parse::<RuleId>().unwrap(),
        code: "RM-501".to_owned(),
        title: "Positive order total".to_owned(),
        statement: "Orders must have a positive amount.".to_owned(),
        severity: RuleSeverity::Must,
        object_id: Some(orders.id.clone()),
        surface_ids: vec![list.id.clone()],
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        validated_refs: BTreeMap::new(),
    };
    store.save_rule(&mut rule).expect("save rule");
    store.save_persona(&mut admin).expect("save admin");
    store.save_persona(&mut viewer).expect("save viewer");

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let bp = graph.analyze_page_ia(&list.id).expect("page ia blueprint");

    assert_eq!(bp.inferred_archetype, SurfaceArchetype::BulkList);
    assert_eq!(bp.ranked_objects.len(), 3);
    assert_eq!(bp.ranked_objects[0].name, "Order");
    assert_eq!(bp.ranked_objects[0].role, PageObjectRole::Pivot);
    assert_eq!(bp.ranked_objects[1].name, "Invoice");
    assert_eq!(bp.ranked_objects[1].role, PageObjectRole::Satellite);
    assert_eq!(bp.ranked_objects[2].name, "AuditLog");
    assert_eq!(bp.ranked_objects[2].role, PageObjectRole::Technical);

    assert!(bp.cognitive_budget.p1_blocks <= 3);
    assert!(bp.cognitive_budget.primary_ctas <= 1);
    assert_eq!(bp.outgoing_targets, vec!["Order Detail (/orders/[id])"]);
    assert_eq!(bp.unrepresented_rules, Vec::<String>::new());
    assert_eq!(bp.unrepresented_outgoing, Vec::<String>::new());
    assert!((3..=5).contains(&bp.grill_questions.len()));

    // Viewer cannot access Invoice or AuditLog, so drawer block must hide for viewer.
    let drawer = bp
        .proposed_blocks
        .iter()
        .find(|b| b.block_type == "drawer")
        .expect("drawer block");
    assert!(drawer.hidden_for_personas.contains(&viewer.id));
    assert!(!drawer.hidden_for_personas.contains(&admin.id));

    let viewer_preview = bp
        .persona_previews
        .iter()
        .find(|p| p.persona_id == viewer.id)
        .expect("viewer preview");
    assert!(viewer_preview.hidden_blocks >= 1);
    assert!(viewer_preview.read_only_blocks >= 1);

    let pack = graph.build_page_ia_pack(&list.id).expect("page ia pack");
    let est = pack["estimated_tokens"].as_u64().expect("estimated_tokens");
    assert!(
        est > 0 && est <= DEFAULT_PAGE_IA_PACK_BUDGET as u64,
        "page ia pack exceeded budget: {est}"
    );
    assert!(pack["instructions"]
        .as_str()
        .expect("instructions")
        .contains("wireframe_proposal"));

    let missing_id = "surf_01j9srf0000000000000000999"
        .parse::<SurfaceId>()
        .unwrap();
    assert!(matches!(
        graph.analyze_page_ia(&missing_id),
        Err(GraphError::SurfaceNotFound(_))
    ));
}

#[test]
#[allow(clippy::too_many_lines)]
fn intra_page_wireframe_diagnostics_flag_overload_unrepresented_rule_and_orphan_block() {
    let dir = TempDir::new().expect("tempdir");
    let store = RepoStore::new(dir.path());
    store
        .init("demo-saas", "Intra-page diagnostics")
        .expect("init");

    let mut orders = DomainObject {
        id: "obj_01j90bj0000000000000000601"
            .parse::<ObjectId>()
            .unwrap(),
        name: "Order".to_owned(),
        description: "Orders".to_owned(),
        table_name: Some("orders".to_owned()),
        rls_enabled: Some(true),
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        endpoints: Vec::new(),
        fields: Vec::new(),
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        lifecycle: None,
    };
    store.save_object(&mut orders).expect("save orders");

    let mut overloaded = make_surface("surf_01j9srf0000000000000000601", "Overloaded Orders");
    overloaded.object_refs.push(orders.id.clone());
    overloaded.wireframe = Some(WireframeSpec {
        blocks: vec![
            WireframeBlock {
                block_type: "header".to_owned(),
                label: "Header".to_owned(),
                intent: "Title".to_owned(),
                priority: ReadingPriority::P1,
                constraint: None,
                placement: None,
                target_surface_id: None,
                graph_refs: vec![EntityId::from(orders.id.clone())],
                hidden_for_personas: Vec::new(),
            },
            WireframeBlock {
                block_type: "primary_action".to_owned(),
                label: "CTA 1".to_owned(),
                intent: "Action A".to_owned(),
                priority: ReadingPriority::P1,
                constraint: None,
                placement: None,
                target_surface_id: None,
                graph_refs: vec![EntityId::from(orders.id.clone())],
                hidden_for_personas: Vec::new(),
            },
            WireframeBlock {
                block_type: "primary_action".to_owned(),
                label: "CTA 2".to_owned(),
                intent: "Action B".to_owned(),
                priority: ReadingPriority::P1,
                constraint: None,
                placement: None,
                target_surface_id: None,
                graph_refs: vec![EntityId::from(orders.id.clone())],
                hidden_for_personas: Vec::new(),
            },
            WireframeBlock {
                block_type: "alert_banner".to_owned(),
                label: "Banner".to_owned(),
                intent: "Notice".to_owned(),
                priority: ReadingPriority::P1,
                constraint: None,
                placement: None,
                target_surface_id: None,
                graph_refs: Vec::new(),
                hidden_for_personas: Vec::new(),
            },
        ],
    });
    store
        .save_surface(&mut overloaded)
        .expect("save overloaded");

    let mut rule = BusinessRule {
        id: "rm_01j9rm00000000000000000601".parse::<RuleId>().unwrap(),
        code: "RM-601".to_owned(),
        title: "Lock approved orders".to_owned(),
        statement: "Approved orders cannot be edited.".to_owned(),
        severity: RuleSeverity::Must,
        object_id: Some(orders.id.clone()),
        surface_ids: vec![overloaded.id.clone()],
        created_at: ts(),
        updated_at: ts(),
        rev_hash: "00000000".parse().unwrap(),
        validated_refs: BTreeMap::new(),
    };
    store.save_rule(&mut rule).expect("save rule");

    // Also test a surface with >20 objects and no wireframe emits Info SurfaceCognitiveOverload.
    let mut dense = make_surface("surf_01j9srf0000000000000000602", "Dense Hub");
    for i in 0..21_u32 {
        dense.object_refs.push(
            format!("obj_01j90bj00000000000000007{i:02}")
                .parse::<ObjectId>()
                .unwrap(),
        );
    }
    store.save_surface(&mut dense).expect("save dense");

    let graph = ProductGraph::from_snapshot(store.load_snapshot().expect("snapshot"));
    let ergo = graph.run_diagnostics(DiagnosticScope::Ergonomics);

    assert!(ergo.items.iter().any(|i| {
        i.code == DiagnosticCode::SurfaceCognitiveOverload
            && i.severity == DiagnosticSeverity::Warning
            && i.entity_id.as_ref() == Some(&EntityId::from(overloaded.id.clone()))
    }));
    assert!(ergo.items.iter().any(|i| {
        i.code == DiagnosticCode::SurfaceCognitiveOverload
            && i.severity == DiagnosticSeverity::Info
            && i.entity_id.as_ref() == Some(&EntityId::from(dense.id.clone()))
    }));
    assert!(ergo.items.iter().any(|i| {
        i.code == DiagnosticCode::WireframeUnrepresentedRule
            && i.severity == DiagnosticSeverity::Warning
            && i.message.contains("RM-601")
    }));
    assert!(ergo.items.iter().any(|i| {
        i.code == DiagnosticCode::WireframeOrphanBlock
            && i.severity == DiagnosticSeverity::Info
            && i.message.contains("Banner")
    }));

    let bp = graph
        .analyze_page_ia(&overloaded.id)
        .expect("blueprint for overloaded surface");
    assert_eq!(bp.unrepresented_rules.len(), 1);
    assert!(bp.unrepresented_rules[0].contains("RM-601"));
    assert_eq!(bp.cognitive_budget.level, "overloaded");
}

#[test]
fn off_app_skips_missing_states_and_dead_end_and_e2e_direct_nav_is_info() {
    let dir = TempDir::new().unwrap();
    let store = RepoStore::new(dir.path());
    store.init("demo", "Test").unwrap();
    let mut s1 = make_surface("surf_01j9srf0000000000000000901", "Page A");
    let mut s2 = make_surface("surf_01j9srf0000000000000000902", "Page B");
    let mut email = make_surface("surf_01j9srf0000000000000000903", "Email Welcome");
    email.kind = SurfaceKind::OffApp;
    email.channel = Some(OffAppChannel::Email);
    email.states = SurfaceStates::default();
    s1.edges.push(SurfaceEdge {
        target_id: email.id.clone(),
        kind: EdgeKind::Navigation,
        trigger: Some("send".to_owned()),
        from_state: None,
        to_state: None,
        preserves_context: None,
    });
    let s1_id = s1.id.clone();
    let s2_id = s2.id.clone();
    let email_id = email.id.clone();
    for s in [&mut s1, &mut s2, &mut email] {
        store.save_surface(s).unwrap();
    }

    let now = ts();
    let rev: RevHash = "00000000".parse().unwrap();
    let make_sc = |id: &str, code: &str| Scenario {
        id: id.parse::<ScenarioId>().unwrap(),
        code: code.to_owned(),
        title: code.to_owned(),
        goal: String::new(),
        persona_id: None,
        steps: vec![
            ScenarioStep {
                surface_id: s1_id.clone(),
                state: SurfaceStateKey::Normal,
                action: "open A".to_owned(),
                expected_outcome: "A shown".to_owned(),
                friction_note: None,
            },
            ScenarioStep {
                surface_id: s2_id.clone(),
                state: SurfaceStateKey::Normal,
                action: "goto B".to_owned(),
                expected_outcome: "B shown".to_owned(),
                friction_note: None,
            },
        ],
        validated_refs: BTreeMap::new(),
        created_at: now,
        updated_at: now,
        rev_hash: rev.clone(),
    };
    let mut e2e_sc = make_sc("scen_01j9scn0000000000000000901", "E2E-001");
    let mut manual_sc = make_sc("scen_01j9scn0000000000000000902", "SC-001");
    let e2e_eid = EntityId::from(e2e_sc.id.clone());
    let manual_eid = EntityId::from(manual_sc.id.clone());
    store.save_scenario(&mut e2e_sc).unwrap();
    store.save_scenario(&mut manual_sc).unwrap();

    let graph = ProductGraph::from_snapshot(store.load_snapshot().unwrap());
    let report = graph.run_diagnostics(DiagnosticScope::All);
    assert_eq!(
        routeloom_graph::missing_states_for(graph.surface(&email_id).unwrap()),
        Vec::<SurfaceStateKey>::new()
    );
    assert!(!report.items.iter().any(|i| {
        i.code == DiagnosticCode::DeadEndSurface
            && i.entity_id.as_ref() == Some(&EntityId::from(email_id.clone()))
    }));
    let e2e_broken = report
        .items
        .iter()
        .find(|i| {
            i.code == DiagnosticCode::ScenarioBrokenTransition
                && i.entity_id.as_ref() == Some(&e2e_eid)
        })
        .expect("e2e broken transition");
    assert_eq!(e2e_broken.severity, DiagnosticSeverity::Info);
    assert!(e2e_broken.message.contains("navigation directe E2E"));

    let manual_broken = report
        .items
        .iter()
        .find(|i| {
            i.code == DiagnosticCode::ScenarioBrokenTransition
                && i.entity_id.as_ref() == Some(&manual_eid)
        })
        .expect("manual broken transition");
    assert_eq!(manual_broken.severity, DiagnosticSeverity::Warning);
}
