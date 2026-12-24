use std::collections::BTreeMap;

use chrono::{TimeZone, Utc};
use routeloom_model::{
    all_json_schemas, BindingConfidence, BindingOrigin, BusinessRule, CanvasLayout,
    CanvasNodeLayout, CanvasNote, CodeBinding, CompiledBundle, Decision, DecisionId,
    DecisionStatus, DiagnosticReport, DomainObject, EdgeKind, EntityId, ErrorCost, Fidelity,
    GeneratedTicket, LifecycleTransition, Manifest, ObjectField, ObjectId, ObjectLifecycle,
    OffAppChannel, Persona, PersonaAccessLevel, PersonaId, Proposal, ProposalId, ProposalKind,
    ProposalLens, ProposalPatch, ProposalState, ProposalTargetRef, ReadingPriority, RelativePath,
    RevHash, RlsPermissions, RuleId, RuleSeverity, Scenario, ScenarioId, ScenarioStep,
    SqlPolicySummary, StateCoverage, Surface, SurfaceArchetype, SurfaceEdge, SurfaceId,
    SurfaceKind, SurfaceStateKey, SurfaceStates, SurfaceStatus, TechComfort, TrackerLink,
    TrackerLinksFile, TrackerProvider, TrackerTicketStatus, UsageFrequency, WireframeBlock,
    WireframeSpec,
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
        zone: Some("quotes".to_owned()),
        external_entry: true,
        object_refs: vec![ObjectId::try_from("obj_01j90bj0000000000000000001".to_owned()).unwrap()],
        direct_object_refs: Vec::new(),
        replaces_surface_id: None,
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

    let mut note_layout = CanvasLayout::default();
    note_layout.notes.push(CanvasNote {
        id: "   ".to_owned(),
        x: 10.0,
        y: 20.0,
        text: "Empty id note".to_owned(),
        color: "#fef08a".to_owned(),
        zone: Some("quotes".to_owned()),
        created_at: "2026-12-24T08:00:00Z".to_owned(),
    });
    assert!(note_layout.validate().is_err());

    note_layout.notes[0].id = "note_1".to_owned();
    note_layout.notes[0].y = f64::INFINITY;
    assert!(note_layout.validate().is_err());
}

#[test]
fn canvas_layout_with_nodes_and_notes_roundtrips_toml_cleanly() {
    let surf_id = SurfaceId::try_from("surf_01j9srf0000000000000000099".to_owned()).unwrap();
    let mut layout = CanvasLayout::default();
    layout.nodes.insert(
        EntityId::from(surf_id),
        CanvasNodeLayout {
            x: 120.5,
            y: 240.0,
            collapsed: false,
            group: Some("billing".to_owned()),
        },
    );
    layout.notes.push(CanvasNote {
        id: "note_01".to_owned(),
        x: 40.0,
        y: -15.5,
        text: "Verify empty state copy".to_owned(),
        color: "#fef08a".to_owned(),
        zone: Some("billing".to_owned()),
        created_at: "2026-12-24T08:30:00Z".to_owned(),
    });
    layout.notes.push(CanvasNote {
        id: "note_02".to_owned(),
        x: 320.0,
        y: 64.0,
        text: "Unscoped sticky note".to_owned(),
        color: "#bfdbfe".to_owned(),
        zone: None,
        created_at: "2026-12-24T08:31:00Z".to_owned(),
    });

    layout.validate().unwrap();
    let serialized =
        toml::to_string_pretty(&layout).expect("TOML serialize without ValueAfterTable");
    let parsed: CanvasLayout = toml::from_str(&serialized).expect("TOML parse");
    assert_eq!(layout, parsed);

    // Empty notes field is skipped on serialization and defaults cleanly when absent.
    let empty_notes = CanvasLayout::default();
    let empty_toml = toml::to_string_pretty(&empty_notes).unwrap();
    assert!(!empty_toml.contains("notes"));
    let parsed_empty: CanvasLayout = toml::from_str("").unwrap();
    assert_eq!(parsed_empty.notes, []);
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

    let wf_target = SurfaceId::generate();
    let wf_persona = PersonaId::generate();
    let mut surf = sample_surface(wf_target.clone());
    surf.wireframe = Some(WireframeSpec {
        blocks: vec![WireframeBlock {
            block_type: "table".to_owned(),
            label: "Quotes table".to_owned(),
            intent: "Browse quotes".to_owned(),
            priority: ReadingPriority::P1,
            constraint: Some("Max 50 rows".to_owned()),
            placement: Some("main".to_owned()),
            target_surface_id: Some(wf_target),
            graph_refs: vec![EntityId::from(dec.id.clone())],
            hidden_for_personas: vec![wf_persona],
        }],
    });
    surf.validated_refs
        .insert(EntityId::from(dec.id.clone()), dec.rev_hash.clone());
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
fn v06_proposal_patches_roundtrip_toml_without_value_after_table() {
    let surf_id = SurfaceId::generate();
    for (kind, patch) in [
        (
            ProposalKind::PersonaDraft,
            ProposalPatch::CreatePersona {
                name: "Manager".to_owned(),
                role: "manager".to_owned(),
                plan: "pro".to_owned(),
                context: "Detected in SQL".to_owned(),
            },
        ),
        (
            ProposalKind::RuleDraft,
            ProposalPatch::CreateBusinessRule {
                code: "RM-010".to_owned(),
                title: "Positive total".to_owned(),
                statement: "Total must be > 0.".to_owned(),
                severity: RuleSeverity::Must,
                object_id: Some(ObjectId::generate()),
                surface_ids: vec![surf_id.clone()],
            },
        ),
        (
            ProposalKind::ScenarioDraft,
            ProposalPatch::CreateScenario {
                code: "SC-010".to_owned(),
                title: "Create quote".to_owned(),
                goal: "Issue a quote".to_owned(),
                persona_id: Some(PersonaId::generate()),
                steps: vec![ScenarioStep {
                    surface_id: surf_id.clone(),
                    state: SurfaceStateKey::Normal,
                    action: "Open quotes".to_owned(),
                    expected_outcome: "List rendered".to_owned(),
                    friction_note: None,
                }],
            },
        ),
        (
            ProposalKind::WireframeProposal,
            ProposalPatch::UpdateWireframe {
                surface_id: surf_id.clone(),
                archetype: Some(SurfaceArchetype::BulkList),
                blocks: vec![WireframeBlock {
                    block_type: "primary_action".to_owned(),
                    label: "Create quote".to_owned(),
                    intent: "Open quote editor".to_owned(),
                    priority: ReadingPriority::P1,
                    constraint: Some("Single P1 CTA".to_owned()),
                    placement: Some("header_cta".to_owned()),
                    target_surface_id: Some(surf_id),
                    graph_refs: vec![EntityId::from(ObjectId::generate())],
                    hidden_for_personas: vec![PersonaId::generate()],
                }],
            },
        ),
    ] {
        let v06_prop = Proposal {
            id: ProposalId::generate(),
            author: "scanner-sql".to_owned(),
            lens: ProposalLens::Security,
            kind,
            title: "Draft".to_owned(),
            rationale: "Test TOML safety".to_owned(),
            state: ProposalState::Pending,
            rejection_reason: None,
            created_at: Utc.with_ymd_and_hms(2026, 12, 23, 12, 5, 0).unwrap(),
            target_ref: ProposalTargetRef::default(),
            patch,
        };
        let raw = toml::to_string_pretty(&v06_prop).unwrap();
        let parsed: Proposal = toml::from_str(&raw).unwrap();
        assert_eq!(v06_prop, parsed);
    }
}

#[test]
fn generates_all_json_schemas() {
    let schemas = all_json_schemas();
    assert_eq!(schemas.len(), 26);
    for (name, schema) in schemas {
        let json = serde_json::to_string(&schema).unwrap();
        assert!(!json.is_empty(), "empty schema for {name}");
    }
}

#[test]
fn persona_and_scenario_ids_validate_hash_and_toml_roundtrip() {
    let pers_id = PersonaId::generate();
    assert!(pers_id.as_str().starts_with("pers_"));
    let pers_entity = EntityId::from(pers_id.clone());
    assert_eq!(pers_entity.prefix(), "pers");

    let scen_id = ScenarioId::generate();
    assert!(scen_id.as_str().starts_with("scen_"));
    let scen_entity = EntityId::from(scen_id.clone());
    assert_eq!(scen_entity.prefix(), "scen");

    let surf_a = SurfaceId::generate();
    let surf_b = SurfaceId::generate();

    let mut persona = Persona {
        id: pers_id.clone(),
        name: " Invité ".to_owned(),
        role: " guest ".to_owned(),
        plan: " free ".to_owned(),
        context: "Découvre l'outil sans compte".to_owned(),
        frequency: UsageFrequency::Occasional,
        tech_comfort: TechComfort::Low,
        error_cost: ErrorCost::Medium,
        created_at: Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap(),
        updated_at: Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap(),
        rev_hash: RevHash::try_from("00000000".to_owned()).unwrap(),
        surface_access: std::collections::BTreeMap::from([(
            surf_b.clone(),
            PersonaAccessLevel::Blocked,
        )]),
        validated_refs: std::collections::BTreeMap::new(),
    };
    persona.normalize();
    assert_eq!(persona.name, "Invité");
    persona.refresh_rev_hash().unwrap();
    persona.validate().unwrap();
    assert_eq!(persona.access_for(&surf_a), PersonaAccessLevel::Allowed);
    assert_eq!(persona.access_for(&surf_b), PersonaAccessLevel::Blocked);

    let pers_toml = toml::to_string_pretty(&persona).unwrap();
    let pers_parsed: Persona = toml::from_str(&pers_toml).unwrap();
    assert_eq!(persona, pers_parsed);

    let mut empty_name = persona.clone();
    empty_name.name = "   ".to_owned();
    assert!(empty_name.validate().is_err());

    let mut scen = Scenario {
        id: scen_id,
        code: " SC-001 ".to_owned(),
        title: " Créer un devis ".to_owned(),
        goal: "Envoyer un devis rapidement".to_owned(),
        persona_id: Some(pers_id),
        created_at: Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap(),
        updated_at: Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap(),
        rev_hash: RevHash::try_from("00000000".to_owned()).unwrap(),
        steps: vec![
            ScenarioStep {
                surface_id: surf_a.clone(),
                state: SurfaceStateKey::Normal,
                action: "Ouvrir le tableau de bord".to_owned(),
                expected_outcome: "Accéder à la liste des devis".to_owned(),
                friction_note: Some("  ".to_owned()),
            },
            ScenarioStep {
                surface_id: surf_b.clone(),
                state: SurfaceStateKey::Empty,
                action: "Cliquer sur Nouveau devis".to_owned(),
                expected_outcome: "Voir l'état vide guidé".to_owned(),
                friction_note: Some("CTA peu visible".to_owned()),
            },
        ],
        validated_refs: std::collections::BTreeMap::new(),
    };
    scen.normalize();
    assert_eq!(scen.code, "SC-001");
    assert!(scen.steps[0].friction_note.is_none());
    scen.refresh_rev_hash().unwrap();
    scen.validate().unwrap();

    // Reordering steps changes semantic rev_hash.
    let mut reordered = scen.clone();
    reordered.steps.reverse();
    assert_ne!(scen.rev_hash, reordered.compute_semantic_hash().unwrap());

    let scen_toml = toml::to_string_pretty(&scen).unwrap();
    let scen_parsed: Scenario = toml::from_str(&scen_toml).unwrap();
    assert_eq!(scen, scen_parsed);

    let mut empty_code = scen.clone();
    empty_code.code = String::new();
    assert!(empty_code.validate().is_err());
}

#[test]
#[allow(clippy::too_many_lines)]
fn rule_object_tracker_and_bundle_validate_hash_and_roundtrip() {
    let ts = Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap();
    let rule_id = RuleId::generate();
    assert!(rule_id.as_str().starts_with("rm_"));
    assert_eq!(EntityId::from(rule_id.clone()).prefix(), "rm");

    let obj_id = ObjectId::generate();
    assert!(obj_id.as_str().starts_with("obj_"));
    assert_eq!(EntityId::from(obj_id.clone()).prefix(), "obj");

    let pers_id = PersonaId::generate();
    let surf_a = SurfaceId::try_from("surf_01j9srf0000000000000000001".to_owned()).unwrap();
    let surf_b = SurfaceId::try_from("surf_01j9srf0000000000000000002".to_owned()).unwrap();

    let mut rule = BusinessRule {
        id: rule_id.clone(),
        code: " RM-001 ".to_owned(),
        title: " Montant positif ".to_owned(),
        statement: " Le montant d'un devis doit être strictement positif. ".to_owned(),
        severity: RuleSeverity::Must,
        object_id: Some(obj_id.clone()),
        created_at: ts,
        updated_at: ts,
        rev_hash: RevHash::try_from("00000000".to_owned()).unwrap(),
        surface_ids: vec![surf_b.clone(), surf_a.clone(), surf_a.clone()],
        validated_refs: BTreeMap::from([(
            EntityId::from(obj_id.clone()),
            RevHash::try_from("abcdef12".to_owned()).unwrap(),
        )]),
    };
    let hash_before_norm = rule.compute_semantic_hash().unwrap();
    rule.normalize();
    assert_eq!(rule.code, "RM-001");
    assert_eq!(rule.surface_ids, vec![surf_a.clone(), surf_b.clone()]);
    rule.refresh_rev_hash().unwrap();
    rule.validate().unwrap();
    // Order-independent hash on surface_ids (before trim changed title/statement).
    let mut reversed_surfaces = rule.clone();
    reversed_surfaces.surface_ids.reverse();
    assert_eq!(
        rule.rev_hash,
        reversed_surfaces.compute_semantic_hash().unwrap()
    );
    assert_ne!(hash_before_norm, rule.rev_hash);

    let rule_toml = toml::to_string_pretty(&rule).unwrap();
    let rule_parsed: BusinessRule = toml::from_str(&rule_toml).unwrap();
    assert_eq!(rule, rule_parsed);

    let mut invalid_rule = rule.clone();
    invalid_rule.statement = "   ".to_owned();
    assert!(invalid_rule.validate().is_err());

    let mut obj = DomainObject {
        id: obj_id.clone(),
        name: " Quote ".to_owned(),
        description: " Devis client ".to_owned(),
        table_name: Some("quotes".to_owned()),
        rls_enabled: Some(true),
        created_at: ts,
        updated_at: ts,
        rev_hash: RevHash::try_from("00000000".to_owned()).unwrap(),
        endpoints: vec![
            " POST /api/quotes ".to_owned(),
            " GET /api/quotes ".to_owned(),
        ],
        fields: vec![ObjectField {
            name: " amount_cents ".to_owned(),
            field_type: " i64 ".to_owned(),
            required: true,
            notes: " Montant TTC ".to_owned(),
        }],
        raw_policies: vec![SqlPolicySummary {
            name: "quotes_member_read".to_owned(),
            sql_roles: vec!["authenticated".to_owned()],
            app_roles: vec!["member".to_owned()],
            commands: RlsPermissions {
                read: true,
                create: false,
                update: false,
                delete: false,
            },
        }],
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::from([(
            pers_id,
            RlsPermissions {
                read: true,
                create: true,
                update: true,
                delete: false,
            },
        )]),
        validated_refs: BTreeMap::from([(EntityId::from(rule_id.clone()), rule.rev_hash.clone())]),
        lifecycle: None,
    };
    obj.normalize();
    assert_eq!(obj.name, "Quote");
    assert_eq!(
        obj.endpoints,
        vec!["GET /api/quotes".to_owned(), "POST /api/quotes".to_owned()]
    );
    obj.refresh_rev_hash().unwrap();
    obj.validate().unwrap();

    // Non-empty fields, endpoints, rls_matrix, validated_refs MUST serialize cleanly to TOML.
    let obj_toml = toml::to_string_pretty(&obj).unwrap();
    let obj_parsed: DomainObject = toml::from_str(&obj_toml).unwrap();
    assert_eq!(obj, obj_parsed);

    let mut invalid_obj = obj.clone();
    invalid_obj.name = "  ".to_owned();
    assert!(invalid_obj.validate().is_err());
}

#[test]
fn domain_object_with_lifecycle_roundtrips_toml_without_value_after_table() {
    let ts = Utc.with_ymd_and_hms(2026, 12, 24, 10, 0, 0).unwrap();
    let mut obj = DomainObject {
        id: ObjectId::generate(),
        name: "Invoice".to_owned(),
        description: "Customer invoice".to_owned(),
        table_name: Some("invoices".to_owned()),
        rls_enabled: Some(true),
        created_at: ts,
        updated_at: ts,
        rev_hash: RevHash::try_from("00000000".to_owned()).unwrap(),
        endpoints: vec!["POST /api/invoices".to_owned()],
        fields: vec![ObjectField {
            name: "status".to_owned(),
            field_type: "text".to_owned(),
            required: true,
            notes: "Lifecycle state".to_owned(),
        }],
        raw_policies: Vec::new(),
        endpoint_audits: Vec::new(),
        rls_matrix: BTreeMap::from([(
            PersonaId::generate(),
            RlsPermissions {
                read: true,
                create: true,
                update: true,
                delete: false,
            },
        )]),
        validated_refs: BTreeMap::new(),
        lifecycle: Some(ObjectLifecycle {
            initial_state: "draft".to_owned(),
            states: vec!["draft".to_owned(), "sent".to_owned(), "paid".to_owned()],
            terminal_states: vec!["paid".to_owned()],
            transitions: vec![
                LifecycleTransition {
                    from: "draft".to_owned(),
                    to: "sent".to_owned(),
                    trigger: "Send invoice".to_owned(),
                    allowed_roles: vec!["member".to_owned()],
                    rule_codes: vec!["RM-001".to_owned()],
                    side_effects: vec!["email:invoice_sent".to_owned()],
                },
                LifecycleTransition {
                    from: "sent".to_owned(),
                    to: "paid".to_owned(),
                    trigger: "Record payment".to_owned(),
                    allowed_roles: vec!["admin".to_owned()],
                    rule_codes: Vec::new(),
                    side_effects: vec!["audit:payment_recorded".to_owned()],
                },
            ],
        }),
    };
    obj.normalize();
    obj.refresh_rev_hash().unwrap();
    obj.validate().unwrap();

    let serialized = toml::to_string_pretty(&obj).expect("TOML serialize without ValueAfterTable");
    let parsed: DomainObject = toml::from_str(&serialized).expect("TOML parse");
    assert_eq!(obj, parsed);
    assert_eq!(parsed.lifecycle.as_ref().unwrap().transitions.len(), 2);
}

#[test]
fn tracker_links_and_compiled_bundle_roundtrip() {
    let ts = Utc.with_ymd_and_hms(2026, 12, 23, 12, 0, 0).unwrap();
    let rule_id = RuleId::generate();
    let obj_id = ObjectId::generate();

    let links = TrackerLinksFile {
        links: vec![TrackerLink {
            id: "trk_1".to_owned(),
            entity_id: EntityId::from(rule_id.clone()),
            provider: TrackerProvider::Linear,
            ticket_key: "ENG-42".to_owned(),
            title: "Enforce RM-001".to_owned(),
            url: Some("https://linear.app/team/issue/ENG-42".to_owned()),
            layer: "back".to_owned(),
            status: TrackerTicketStatus::InProgress,
            created_at: ts,
            updated_at: ts,
        }],
    };
    let links_toml = toml::to_string_pretty(&links).unwrap();
    let links_parsed: TrackerLinksFile = toml::from_str(&links_toml).unwrap();
    assert_eq!(links, links_parsed);

    let bundle = CompiledBundle {
        project_name: "demo-saas".to_owned(),
        generated_at: ts,
        spec_markdown: "# Spec\n".to_owned(),
        roadmap_markdown: "# Roadmap\n".to_owned(),
        tickets: vec![GeneratedTicket {
            code: "RL-001".to_owned(),
            title: "Implémenter RM-001".to_owned(),
            description: "Vérifier montant > 0".to_owned(),
            layer: "back".to_owned(),
            priority: "urgent".to_owned(),
            entity_ids: vec![EntityId::from(rule_id), EntityId::from(obj_id)],
            labels: vec!["back".to_owned(), "business-rule".to_owned()],
        }],
        diagnostic_summary: DiagnosticReport::default(),
    };
    let bundle_json = serde_json::to_string(&bundle).unwrap();
    let bundle_parsed: CompiledBundle = serde_json::from_str(&bundle_json).unwrap();
    assert_eq!(bundle, bundle_parsed);
}
