use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use routeloom_model::{
    BusinessRule, DesignContract, DesignTokenCategory, DomProbeFinding, DomainObject, EdgeKind,
    EntityId, ExpressivenessLevel, ObjectId, PageCognitiveBudget, PageGrillQuestion,
    PageIaBlueprint, PageImplementationContract, PageObjectRanking, PageObjectRole,
    PagePersonaPreview, Persona, PersonaAccessLevel, PersonaId, ReadingPriority, RuleSeverity,
    StateCoverage, Surface, SurfaceArchetype, SurfaceId, SurfaceKind, SurfaceSignal, SurfaceStatus,
    WireframeBlock,
};

use crate::error::GraphError;
use crate::graph::ProductGraph;

const MAX_IO_CONTEXT_ITEMS: usize = 20;
const P1_MAX_BLOCKS: usize = 3;
const MAX_GRILL_QUESTIONS: usize = 5;

const TECHNICAL_TOKENS: &[&str] = &[
    "audit",
    "log",
    "token",
    "jeton",
    "idempotence",
    "idempotency",
    "cache",
    "attempt",
    "limit",
    "counter",
    "memoire",
    "historique",
    "archive",
    "session",
    "webhook",
    "event",
];

const STOP_TOKENS: &[&str] = &[
    "app", "page", "les", "des", "une", "pour", "par", "sur", "the", "and", "for", "new", "edit",
    "detail", "view", "list",
];

impl ProductGraph {
    /// Computes a deterministic intra-page information architecture blueprint (`P1 / P2 / P3`)
    /// for a given [`SurfaceId`], combining linked rules, domain objects, edges, and personas.
    pub fn analyze_page_ia(&self, surface_id: &SurfaceId) -> Result<PageIaBlueprint, GraphError> {
        let surface = self
            .surface(surface_id)
            .ok_or_else(|| GraphError::SurfaceNotFound(surface_id.clone()))?;

        let route_pattern = surface
            .code_binding
            .as_ref()
            .map(|b| b.route_pattern.clone());
        let inferred_archetype = infer_archetype(surface, route_pattern.as_deref());

        let (incoming_context, outgoing_pairs) = self.collect_business_io(surface);
        let outgoing_business_edges = outgoing_pairs.len();
        let outgoing_targets: Vec<String> = outgoing_pairs
            .iter()
            .take(MAX_IO_CONTEXT_ITEMS)
            .map(|(_, label)| label.clone())
            .collect();

        let linked_rules = self.collect_surface_rules_sorted(&surface.id);
        let ranked_objects =
            self.rank_surface_objects(surface, route_pattern.as_deref(), &linked_rules);

        let proposed_blocks = self.compose_proposed_blocks(
            surface,
            route_pattern.as_deref(),
            inferred_archetype,
            &ranked_objects,
            &linked_rules,
            &outgoing_pairs,
        );

        let existing_blocks = surface
            .wireframe
            .as_ref()
            .filter(|wf| !wf.blocks.is_empty())
            .map(|wf| wf.blocks.as_slice());
        let active_blocks = existing_blocks.unwrap_or(proposed_blocks.as_slice());

        let persona_previews = self.simulate_persona_previews(surface, active_blocks);
        let cognitive_budget = compute_cognitive_budget(
            active_blocks,
            ranked_objects.len(),
            outgoing_business_edges,
            &persona_previews,
        );

        let (unrepresented_rules, unrepresented_outgoing) = existing_blocks.map_or_else(
            || (Vec::new(), Vec::new()),
            |blocks| compute_unrepresented(blocks, &linked_rules, &outgoing_pairs),
        );

        let grill_questions = build_grill_questions(
            surface,
            inferred_archetype,
            &cognitive_budget,
            &linked_rules,
        );

        Ok(PageIaBlueprint {
            surface_id: surface.id.clone(),
            surface_title: surface.title.clone(),
            route_pattern,
            inferred_archetype,
            incoming_context,
            outgoing_targets,
            ranked_objects,
            cognitive_budget,
            proposed_blocks,
            persona_previews,
            grill_questions,
            unrepresented_rules,
            unrepresented_outgoing,
        })
    }

    fn collect_business_io(&self, surface: &Surface) -> (Vec<String>, Vec<(SurfaceId, String)>) {
        let mut outgoing_map: BTreeMap<String, SurfaceId> = BTreeMap::new();
        for edge in &surface.edges {
            if edge.kind == EdgeKind::NavigationChrome || edge.target_id == surface.id {
                continue;
            }
            let label = self
                .surface(&edge.target_id)
                .map_or_else(|| edge.target_id.to_string(), format_surface_label);
            outgoing_map
                .entry(label)
                .or_insert_with(|| edge.target_id.clone());
        }
        let outgoing_pairs: Vec<(SurfaceId, String)> = outgoing_map
            .into_iter()
            .map(|(label, id)| (id, label))
            .collect();

        let mut incoming_set: BTreeSet<String> = BTreeSet::new();
        for other in self.surfaces().values() {
            if other.status == SurfaceStatus::Deprecated || other.id == surface.id {
                continue;
            }
            if other
                .edges
                .iter()
                .any(|e| e.kind != EdgeKind::NavigationChrome && e.target_id == surface.id)
            {
                incoming_set.insert(format_surface_label(other));
            }
        }
        let incoming_context: Vec<String> = incoming_set
            .into_iter()
            .take(MAX_IO_CONTEXT_ITEMS)
            .collect();

        (incoming_context, outgoing_pairs)
    }

    fn collect_surface_rules_sorted(&self, surface_id: &SurfaceId) -> Vec<&BusinessRule> {
        let mut rules: Vec<&BusinessRule> = self
            .rules()
            .values()
            .filter(|r| r.surface_ids.contains(surface_id))
            .collect();
        rules.sort_by(|a, b| a.code.cmp(&b.code).then_with(|| a.id.cmp(&b.id)));
        rules
    }

    /// Compiles a self-contained Markdown implementation brief ready to paste into a coding agent.
    #[allow(clippy::too_many_lines)]
    pub fn compile_page_contract(
        &self,
        surface_id: &SurfaceId,
    ) -> Result<PageImplementationContract, GraphError> {
        let surface = self
            .surface(surface_id)
            .ok_or_else(|| GraphError::SurfaceNotFound(surface_id.clone()))?;
        let bp = self.analyze_page_ia(surface_id)?;
        let linked_rules = self.collect_surface_rules_sorted(&surface.id);

        let mut md = String::new();
        let _ = writeln!(md, "# Contrat de Page — {}", surface.title);
        let _ = writeln!(md);
        let _ = writeln!(
            md,
            "- **Route** : `{}`",
            bp.route_pattern.as_deref().unwrap_or("non liée au code")
        );
        if let Some(zone) = surface.zone.as_deref().filter(|z| !z.trim().is_empty()) {
            let _ = writeln!(md, "- **Zone** : `{zone}`");
        }
        let _ = writeln!(md, "- **Archétype** : `{:?}`", bp.inferred_archetype);
        let task_tier = crate::ratchet::classify_page_task_tier(surface, self);
        let _ = writeln!(md, "- **Fidélité** : `{:?}`", surface.fidelity);
        let _ = writeln!(md, "- **Palier de tâche** : `{task_tier:?}`");
        if let Some(target_id) = &surface.replaces_surface_id {
            if let Some(target) = self.surface(target_id) {
                let target_route = target
                    .code_binding
                    .as_ref()
                    .map_or(target.title.as_str(), |b| b.route_pattern.as_str());
                let _ = writeln!(md, "- **Refonte de** : `{target_route}` ({})", target.title);
            }
        }
        let _ = writeln!(
            md,
            "- **Budget cognitif** : `{}` ({}/100, P1 {}/{})",
            bp.cognitive_budget.level,
            bp.cognitive_budget.score,
            bp.cognitive_budget.p1_blocks,
            bp.cognitive_budget.p1_max
        );

        let active_blocks = surface
            .wireframe
            .as_ref()
            .filter(|w| !w.blocks.is_empty())
            .map_or(bp.proposed_blocks.as_slice(), |w| w.blocks.as_slice());

        let _ = writeln!(md, "\n## 1. Architecture de la page (P1 / P2 / P3)");
        for prio in [
            ReadingPriority::P1,
            ReadingPriority::P2,
            ReadingPriority::P3,
        ] {
            let group: Vec<&WireframeBlock> = active_blocks
                .iter()
                .filter(|b| b.priority == prio)
                .collect();
            if group.is_empty() {
                continue;
            }
            let _ = writeln!(md, "\n### {prio:?}");
            for b in group {
                let _ = writeln!(md, "- **{}** (`{}`) — {}", b.label, b.block_type, b.intent);
            }
        }

        let direct_objects: Vec<&PageObjectRanking> = bp
            .ranked_objects
            .iter()
            .filter(|o| o.is_direct && o.role != PageObjectRole::Technical)
            .collect();
        let inherited_count = bp.ranked_objects.iter().filter(|o| !o.is_direct).count();

        let _ = writeln!(md, "\n## 2. Objets métier directs");
        if direct_objects.is_empty() {
            let _ = writeln!(md, "_Aucun objet métier direct identifié._");
        } else {
            for ranked in direct_objects.iter().take(12) {
                let table_str = ranked
                    .table_name
                    .as_deref()
                    .map_or(String::new(), |t| format!(" (`{t}`)"));
                let _ = writeln!(
                    md,
                    "- **{}**{table_str} — `{:?}` · {} champs · score {}",
                    ranked.name, ranked.role, ranked.field_count, ranked.score
                );
            }
        }
        if inherited_count > 0 {
            let _ = writeln!(
                md,
                "\n> {inherited_count} objet(s) hérité(s) via helpers partagés (hop 2) masqués pour réduire le bruit."
            );
        }

        if !self.personas().is_empty() && !direct_objects.is_empty() {
            let _ = writeln!(md, "\n## 3. Matrice RLS par rôle (objets directs)");
            let _ = writeln!(md, "| Objet | Rôle | C | R | U | D |");
            let _ = writeln!(md, "| --- | --- | :-: | :-: | :-: | :-: |");
            for ranked in direct_objects.iter().take(8) {
                let Some(obj) = self.object(&ranked.object_id) else {
                    continue;
                };
                if obj.rls_matrix.is_empty() {
                    continue;
                }
                for persona in self.personas().values() {
                    if let Some(perms) = obj.rls_matrix.get(&persona.id) {
                        let flag = |v: bool| if v { "✓" } else { "—" };
                        let _ = writeln!(
                            md,
                            "| {} | {} | {} | {} | {} | {} |",
                            obj.name,
                            persona.role,
                            flag(perms.create),
                            flag(perms.read),
                            flag(perms.update),
                            flag(perms.delete)
                        );
                    }
                }
            }
        }

        let _ = writeln!(md, "\n## 4. Règles métier (`RM-XXX`)");
        if linked_rules.is_empty() {
            let _ = writeln!(md, "_Aucune règle métier directement rattachée._");
        } else {
            for rule in &linked_rules {
                let _ = writeln!(
                    md,
                    "- **{}** (`{:?}`) — {} : {}",
                    rule.code, rule.severity, rule.title, rule.statement
                );
            }
        }

        let missing_states = crate::graph::missing_states_for(surface);
        let _ = writeln!(md, "\n## 5. États UI à implémenter / vérifier");
        if missing_states.is_empty() {
            let _ = writeln!(md, "_Tous les états canoniques sont couverts ou N/A._");
        } else {
            for st in &missing_states {
                let _ = writeln!(md, "- `{st:?}` — manquant");
            }
        }

        let _ = writeln!(md, "\n## 6. Navigation métier");
        let in_line = if bp.incoming_context.is_empty() {
            "aucune".to_owned()
        } else {
            bp.incoming_context
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        let out_line = if bp.outgoing_targets.is_empty() {
            "aucune".to_owned()
        } else {
            bp.outgoing_targets
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        let _ = writeln!(md, "- **Entrées** : {in_line}");
        let _ = writeln!(md, "- **Sorties** : {out_line}");

        let direct_objs: Vec<_> = surface
            .direct_object_refs
            .iter()
            .filter_map(|id| self.object(id))
            .collect();
        let _ = writeln!(
            md,
            "\n## 6 bis. Invariants opérationnels & Profils de stress"
        );
        for obj in &direct_objs {
            if let Some(lc) = &obj.lifecycle {
                let _ = writeln!(
                    md,
                    "- **Cycle de vie `{}`** : initial `{}` · états `[{}]` · terminaux `[{}]` ({} transition(s))",
                    obj.name,
                    lc.initial_state,
                    lc.states.join(", "),
                    lc.terminal_states.join(", "),
                    lc.transitions.len()
                );
            }
        }
        for line in crate::invariants::build_operational_invariants_markdown(&direct_objs) {
            let _ = writeln!(md, "- {line}");
        }

        let accessible_personas: Vec<&Persona> = self
            .personas()
            .values()
            .filter(|p| p.access_for(&surface.id) != PersonaAccessLevel::Blocked)
            .collect();
        write_field_constraints_section(
            &mut md,
            "## 6 ter. Contraintes terrain (Personas)",
            &accessible_personas,
        );

        write_surface_signals_and_probes(
            &mut md,
            "## 6 quater. Signaux terrain & Sondes DOM",
            &surface.signals,
            &surface.dom_probe_findings,
        );

        if let Some(design) = self.design() {
            write_design_contract_section(
                &mut md,
                "## 7. Tokens Design System, Primitives & Direction Artistique",
                design,
                surface.zone.as_deref(),
            );
        }

        let estimated_tokens = crate::packs::estimate_tokens(&md);
        let contract_hash = crate::ratchet::compute_contract_hash(&md);
        Ok(PageImplementationContract {
            surface_id: surface.id.clone(),
            surface_title: surface.title.clone(),
            route_pattern: bp.route_pattern,
            markdown: md,
            estimated_tokens,
            contract_hash,
            task_tier,
        })
    }

    fn rank_surface_objects(
        &self,
        surface: &Surface,
        route_pattern: Option<&str>,
        linked_rules: &[&BusinessRule],
    ) -> Vec<PageObjectRanking> {
        let mut object_ids: BTreeSet<ObjectId> = surface.object_refs.iter().cloned().collect();
        let direct_ids: BTreeSet<ObjectId> = surface.direct_object_refs.iter().cloned().collect();
        let has_direct_distinction = !direct_ids.is_empty();
        let rule_object_ids: BTreeSet<ObjectId> = linked_rules
            .iter()
            .filter_map(|r| r.object_id.clone())
            .collect();
        object_ids.extend(direct_ids.iter().cloned());
        object_ids.extend(rule_object_ids.iter().cloned());

        let route_tokens = extract_significant_tokens(route_pattern.unwrap_or(""), &surface.title);
        let in_scenario = self
            .scenarios()
            .values()
            .any(|sc| sc.steps.iter().any(|st| st.surface_id == surface.id));

        let mut rankings = Vec::new();
        for object_id in object_ids {
            let Some(object) = self.object(&object_id) else {
                continue;
            };
            let is_rule_obj = rule_object_ids.contains(&object_id);
            let is_direct =
                !has_direct_distinction || direct_ids.contains(&object_id) || is_rule_obj;
            rankings.push(score_object(
                object,
                is_rule_obj,
                is_direct,
                has_direct_distinction,
                &route_tokens,
                in_scenario,
            ));
        }

        rankings.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.object_id.cmp(&b.object_id))
        });
        rankings
    }

    fn compose_proposed_blocks(
        &self,
        surface: &Surface,
        route_pattern: Option<&str>,
        archetype: SurfaceArchetype,
        ranked_objects: &[PageObjectRanking],
        linked_rules: &[&BusinessRule],
        outgoing_pairs: &[(SurfaceId, String)],
    ) -> Vec<WireframeBlock> {
        let pivots: Vec<&PageObjectRanking> = ranked_objects
            .iter()
            .filter(|o| o.role == PageObjectRole::Pivot)
            .collect();
        let satellites: Vec<&PageObjectRanking> = ranked_objects
            .iter()
            .filter(|o| o.role == PageObjectRole::Satellite)
            .collect();
        let technicals: Vec<&PageObjectRanking> = ranked_objects
            .iter()
            .filter(|o| o.role == PageObjectRole::Technical)
            .collect();
        let primary_obj = pivots.first().copied().or_else(|| ranked_objects.first());
        let must_rules: Vec<&&BusinessRule> = linked_rules
            .iter()
            .filter(|r| r.severity == RuleSeverity::Must)
            .collect();

        let mut blocks = Vec::new();
        push_p1_blocks(
            &mut blocks,
            surface,
            route_pattern,
            archetype,
            primary_obj,
            &must_rules,
            outgoing_pairs.first(),
        );
        let used_satellites =
            push_p2_blocks(&mut blocks, surface, archetype, primary_obj, &satellites);
        push_p3_blocks(
            &mut blocks,
            &pivots,
            &satellites,
            &technicals,
            used_satellites,
            outgoing_pairs,
        );

        for block in &mut blocks {
            block.hidden_for_personas = self.compute_hidden_personas_for_block(block);
        }

        blocks
    }

    fn compute_hidden_personas_for_block(&self, block: &WireframeBlock) -> Vec<PersonaId> {
        let linked_objects = self.resolve_block_objects(block);
        if linked_objects.is_empty() {
            return Vec::new();
        }
        let mut hidden = Vec::new();
        for persona_id in self.personas().keys() {
            let denied = linked_objects.iter().any(|obj| {
                !obj.rls_matrix.is_empty()
                    && !obj
                        .rls_matrix
                        .get(persona_id)
                        .copied()
                        .unwrap_or_default()
                        .has_any()
            });
            if denied {
                hidden.push(persona_id.clone());
            }
        }
        hidden
    }

    fn simulate_persona_previews(
        &self,
        surface: &Surface,
        blocks: &[WireframeBlock],
    ) -> Vec<PagePersonaPreview> {
        let mut previews = Vec::new();
        for persona in self.personas().values() {
            let ui_access = persona.access_for(&surface.id);
            if ui_access == PersonaAccessLevel::Blocked {
                previews.push(PagePersonaPreview {
                    persona_id: persona.id.clone(),
                    persona_name: persona.name.clone(),
                    role: persona.role.clone(),
                    ui_access,
                    visible_blocks: 0,
                    read_only_blocks: 0,
                    hidden_blocks: blocks.len(),
                    hidden_reasons: vec!["Surface bloquée dans la matrice d'accès UI".to_owned()],
                });
                continue;
            }

            let mut visible_blocks = 0_usize;
            let mut read_only_blocks = 0_usize;
            let mut hidden_blocks = 0_usize;
            let mut reasons_set: BTreeSet<String> = BTreeSet::new();

            for block in blocks {
                let objs = self.resolve_block_objects(block);
                let denied_obj = objs.iter().find(|obj| {
                    !obj.rls_matrix.is_empty()
                        && !obj
                            .rls_matrix
                            .get(&persona.id)
                            .copied()
                            .unwrap_or_default()
                            .has_any()
                });
                let explicitly_hidden = block.hidden_for_personas.contains(&persona.id);

                if explicitly_hidden || denied_obj.is_some() {
                    hidden_blocks += 1;
                    if let Some(obj) = denied_obj {
                        reasons_set.insert(format!("Aucun droit RLS sur `{}`", obj.name));
                    } else {
                        reasons_set.insert(format!("Bloc `{}` masqué pour ce rôle", block.label));
                    }
                } else {
                    visible_blocks += 1;
                    let read_only = objs.iter().any(|obj| {
                        if obj.rls_matrix.is_empty() {
                            return false;
                        }
                        let perms = obj.rls_matrix.get(&persona.id).copied().unwrap_or_default();
                        perms.read && !perms.create && !perms.update && !perms.delete
                    });
                    if read_only {
                        read_only_blocks += 1;
                    }
                }
            }

            previews.push(PagePersonaPreview {
                persona_id: persona.id.clone(),
                persona_name: persona.name.clone(),
                role: persona.role.clone(),
                ui_access,
                visible_blocks,
                read_only_blocks,
                hidden_blocks,
                hidden_reasons: reasons_set.into_iter().collect(),
            });
        }
        previews
    }

    fn resolve_block_objects(&self, block: &WireframeBlock) -> Vec<&DomainObject> {
        block
            .graph_refs
            .iter()
            .filter_map(|ref_id| self.find_object_by_entity(ref_id))
            .collect()
    }
}

fn primary_obj_refs(primary_obj: Option<&PageObjectRanking>) -> Vec<EntityId> {
    primary_obj.map_or_default(|o| vec![EntityId::from(o.object_id.clone())])
}

fn push_p1_blocks(
    blocks: &mut Vec<WireframeBlock>,
    surface: &Surface,
    route_pattern: Option<&str>,
    archetype: SurfaceArchetype,
    primary_obj: Option<&PageObjectRanking>,
    must_rules: &[&&BusinessRule],
    first_outgoing: Option<&(SurfaceId, String)>,
) {
    let header_intent = match (primary_obj, route_pattern) {
        (Some(obj), Some(route)) => format!("Objet pivot : {} · route {route}", obj.name),
        (Some(obj), None) => format!("Objet pivot : {}", obj.name),
        (None, Some(route)) => format!("Route {route}"),
        (None, None) => "En-tête contextuel de la surface".to_owned(),
    };
    blocks.push(WireframeBlock {
        block_type: "header".to_owned(),
        label: surface.title.clone(),
        intent: header_intent,
        priority: ReadingPriority::P1,
        constraint: None,
        placement: Some("top".to_owned()),
        target_surface_id: None,
        graph_refs: primary_obj_refs(primary_obj),
        hidden_for_personas: Vec::new(),
    });

    if !must_rules.is_empty() || surface.states.error == StateCoverage::Missing {
        let (label, intent, constraint, refs) = if must_rules.is_empty() {
            (
                "Gestion d'erreur requise".to_owned(),
                "Prévoir un message clair et une action de reprise en cas d'échec".to_owned(),
                None,
                Vec::new(),
            )
        } else {
            let codes: Vec<&str> = must_rules.iter().map(|r| r.code.as_str()).collect();
            (
                format!("Garde-fous ({})", must_rules.len()),
                format!(
                    "Règles critiques visibles avant action : {}",
                    codes.join(", ")
                ),
                Some(must_rules[0].title.clone()),
                must_rules
                    .iter()
                    .map(|r| EntityId::from(r.id.clone()))
                    .collect(),
            )
        };
        blocks.push(WireframeBlock {
            block_type: "alert_banner".to_owned(),
            label,
            intent,
            priority: ReadingPriority::P1,
            constraint,
            placement: Some("top".to_owned()),
            target_surface_id: None,
            graph_refs: refs,
            hidden_for_personas: Vec::new(),
        });
    }

    let (cta_intent, cta_target) = first_outgoing.map_or_else(
        || ("Action métier principale de la surface".to_owned(), None),
        |(target_id, target_label)| {
            (
                format!("Action principale vers {target_label}"),
                Some(target_id.clone()),
            )
        },
    );
    blocks.push(WireframeBlock {
        block_type: "primary_action".to_owned(),
        label: archetype_primary_cta(archetype).to_owned(),
        intent: cta_intent,
        priority: ReadingPriority::P1,
        constraint: None,
        placement: Some("header_cta".to_owned()),
        target_surface_id: cta_target,
        graph_refs: primary_obj_refs(primary_obj),
        hidden_for_personas: Vec::new(),
    });
}

fn push_p2_blocks(
    blocks: &mut Vec<WireframeBlock>,
    surface: &Surface,
    archetype: SurfaceArchetype,
    primary_obj: Option<&PageObjectRanking>,
    satellites: &[&PageObjectRanking],
) -> bool {
    let body_type = match archetype {
        SurfaceArchetype::Dashboard => "kpi_strip",
        SurfaceArchetype::Editor | SurfaceArchetype::Settings => "form_section",
        SurfaceArchetype::ConfirmModal => "confirmation_body",
        SurfaceArchetype::BulkList => "data_table",
    };
    let body_label = primary_obj.map_or_else(
        || "Contenu principal".to_owned(),
        |o| format!("Vue principale — {}", o.name),
    );
    blocks.push(WireframeBlock {
        block_type: body_type.to_owned(),
        label: body_label,
        intent: format!("Contenu cœur pour l'archétype {archetype:?}"),
        priority: ReadingPriority::P2,
        constraint: None,
        placement: Some("main".to_owned()),
        target_surface_id: None,
        graph_refs: primary_obj_refs(primary_obj),
        hidden_for_personas: Vec::new(),
    });

    let used_satellites = if satellites.len() >= 2 {
        blocks.push(WireframeBlock {
            block_type: "detail_panel".to_owned(),
            label: format!("Données associées ({})", satellites.len()),
            intent: "Regrouper les objets satellites en onglets sans surcharger le P1".to_owned(),
            priority: ReadingPriority::P2,
            constraint: None,
            placement: Some("tabs".to_owned()),
            target_surface_id: None,
            graph_refs: satellites
                .iter()
                .map(|o| EntityId::from(o.object_id.clone()))
                .collect(),
            hidden_for_personas: Vec::new(),
        });
        true
    } else {
        false
    };

    if matches!(
        surface.states.empty,
        StateCoverage::Missing | StateCoverage::Draft
    ) {
        blocks.push(WireframeBlock {
            block_type: "empty_state".to_owned(),
            label: "État vide guidé".to_owned(),
            intent: "Expliquer l'absence de données et proposer le premier geste utile".to_owned(),
            priority: ReadingPriority::P2,
            constraint: None,
            placement: Some("main".to_owned()),
            target_surface_id: None,
            graph_refs: primary_obj_refs(primary_obj),
            hidden_for_personas: Vec::new(),
        });
    }

    used_satellites
}

fn push_p3_blocks(
    blocks: &mut Vec<WireframeBlock>,
    pivots: &[&PageObjectRanking],
    satellites: &[&PageObjectRanking],
    technicals: &[&PageObjectRanking],
    used_satellites: bool,
    outgoing_pairs: &[(SurfaceId, String)],
) {
    let mut drawer_objs: Vec<&PageObjectRanking> = Vec::new();
    if pivots.len() > 1 {
        drawer_objs.extend(pivots.iter().skip(1).copied());
    }
    if !used_satellites {
        drawer_objs.extend(satellites.iter().copied());
    }
    drawer_objs.extend(technicals.iter().copied());

    if !drawer_objs.is_empty() {
        let names: Vec<&str> = drawer_objs
            .iter()
            .take(4)
            .map(|o| o.name.as_str())
            .collect();
        blocks.push(WireframeBlock {
            block_type: "drawer".to_owned(),
            label: format!("Détails techniques & annexes ({})", drawer_objs.len()),
            intent: format!("Objets secondaires déportés : {}", names.join(", ")),
            priority: ReadingPriority::P3,
            constraint: None,
            placement: Some("drawer".to_owned()),
            target_surface_id: None,
            graph_refs: drawer_objs
                .iter()
                .map(|o| EntityId::from(o.object_id.clone()))
                .collect(),
            hidden_for_personas: Vec::new(),
        });
    }

    if outgoing_pairs.len() > 1 {
        let extra = &outgoing_pairs[1..];
        let labels: Vec<&str> = extra.iter().take(4).map(|(_, l)| l.as_str()).collect();
        blocks.push(WireframeBlock {
            block_type: "detail_panel".to_owned(),
            label: format!("Navigation secondaire ({})", extra.len()),
            intent: format!("Accès secondaires : {}", labels.join(", ")),
            priority: ReadingPriority::P3,
            constraint: None,
            placement: Some("drawer".to_owned()),
            target_surface_id: Some(extra[0].0.clone()),
            graph_refs: Vec::new(),
            hidden_for_personas: Vec::new(),
        });
    }
}

const fn expressiveness_label(level: ExpressivenessLevel) -> &'static str {
    match level {
        ExpressivenessLevel::Expressive => "expressive",
        ExpressivenessLevel::TactileFast => "tactile_fast",
        ExpressivenessLevel::Surgical => "surgical",
    }
}

fn needs_offline_or_3g_resilience(network: &str, offline_retry_required: bool) -> bool {
    if offline_retry_required {
        return true;
    }
    let lower = network.to_ascii_lowercase();
    [
        "offline",
        "hors-ligne",
        "hors ligne",
        "3g",
        "2g",
        "edge",
        "slow",
        "lent",
        "instable",
        "flaky",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn has_time_pressure(time_pressure: &str) -> bool {
    let trimmed = time_pressure.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    !matches!(
        lower.as_str(),
        "none" | "low" | "calm" | "faible" | "calme" | "aucune" | "aucun"
    )
}

/// Renders derived field-constraint rules for personas having access to a surface or zone.
pub(crate) fn write_field_constraints_section(
    md: &mut String,
    heading: &str,
    personas: &[&Persona],
) {
    let constrained: Vec<(&Persona, &routeloom_model::FieldConstraints)> = personas
        .iter()
        .filter_map(|p| p.field_constraints.as_ref().map(|fc| (*p, fc)))
        .collect();
    if constrained.is_empty() {
        return;
    }

    let _ = writeln!(md, "\n{heading}");

    let max_touch = constrained
        .iter()
        .map(|(_, fc)| fc.min_touch_target_px)
        .max()
        .unwrap_or(0);
    let any_aaa = constrained.iter().any(|(_, fc)| fc.require_aaa_contrast);
    let any_offline = constrained
        .iter()
        .any(|(_, fc)| needs_offline_or_3g_resilience(&fc.network, fc.offline_retry_required));
    let pressure_labels: Vec<&str> = constrained
        .iter()
        .filter(|(_, fc)| has_time_pressure(&fc.time_pressure))
        .map(|(_, fc)| fc.time_pressure.trim())
        .collect();

    if max_touch > 0 {
        let _ = writeln!(
            md,
            "- **Règle dérivée — Cible tactile** : `>= {max_touch} px` sur tout contrôle interactif."
        );
    }
    if any_aaa {
        let _ = writeln!(
            md,
            "- **Règle dérivée — Contraste AAA** : `>= 7:1` (texte normal) et `>= 4.5:1` (grand texte) requis en environnement terrain."
        );
    }
    if any_offline {
        let _ = writeln!(
            md,
            "- **Règle dérivée — Résilience offline / 3G** : prévoir file de reprise (retry explicite), feedback réseau et persistance locale des brouillons."
        );
    }
    if !pressure_labels.is_empty() {
        let mut unique = pressure_labels;
        unique.sort_unstable();
        unique.dedup();
        let _ = writeln!(
            md,
            "- **Règle dérivée — Plafond P1 sous pression temporelle** (`{}`) : limiter à `<= 2` blocs P1 et 1 action primaire immédiate sans sous-menu.",
            unique.join(", ")
        );
    }

    for (persona, fc) in &constrained {
        let _ = writeln!(
            md,
            "- **{}** (`{}`) — appareil `{}` · env `{}` · réseau `{}` · pression `{}` · tactile `>= {} px` · AAA `{}` · retry offline `{}`",
            persona.name,
            persona.role,
            fc.device,
            fc.environment,
            fc.network,
            fc.time_pressure,
            fc.min_touch_target_px,
            if fc.require_aaa_contrast { "oui" } else { "non" },
            if fc.offline_retry_required { "oui" } else { "non" }
        );
    }
}

/// Renders attached real-world signals and DOM/viewport probe findings for a single surface.
pub(crate) fn write_surface_signals_and_probes(
    md: &mut String,
    heading: &str,
    signals: &[SurfaceSignal],
    dom_probe_findings: &[DomProbeFinding],
) {
    if signals.is_empty() && dom_probe_findings.is_empty() {
        return;
    }

    let _ = writeln!(md, "\n{heading}");
    if !signals.is_empty() {
        let _ = writeln!(md, "\n### Signaux terrain ({})", signals.len());
        for sig in signals {
            let _ = writeln!(
                md,
                "- **[{}]** `{}` (source `{}` · {}×) — {}",
                sig.severity, sig.id, sig.source, sig.count, sig.summary
            );
        }
    }
    if !dom_probe_findings.is_empty() {
        let _ = writeln!(md, "\n### Sondes DOM ({})", dom_probe_findings.len());
        for finding in dom_probe_findings {
            let _ = writeln!(
                md,
                "- **[{}]** `{}` @ `{}` (`{}`) — {}",
                finding.severity, finding.kind, finding.viewport, finding.selector, finding.message
            );
        }
    }
}

/// Renders Design System tokens, primitives, and v0.6 Living Art Direction fields.
pub(crate) fn write_design_contract_section(
    md: &mut String,
    heading: &str,
    design: &DesignContract,
    zone: Option<&str>,
) {
    let _ = writeln!(md, "\n{heading}");

    let colors: Vec<String> = design
        .tokens
        .iter()
        .filter(|t| t.category == DesignTokenCategory::Color)
        .take(10)
        .map(|t| format!("`{}`: `{}`", t.name, t.value))
        .collect();
    let fonts_radii: Vec<String> = design
        .tokens
        .iter()
        .filter(|t| {
            matches!(
                t.category,
                DesignTokenCategory::Font | DesignTokenCategory::Radius
            )
        })
        .take(8)
        .map(|t| format!("`{}`: `{}`", t.name, t.value))
        .collect();
    if !colors.is_empty() {
        let _ = writeln!(md, "- **Couleurs** : {}", colors.join(" · "));
    }
    if !fonts_radii.is_empty() {
        let _ = writeln!(md, "- **Typo & Rayons** : {}", fonts_radii.join(" · "));
    }
    if !design.components.is_empty() {
        let comps: Vec<&str> = design
            .components
            .iter()
            .take(15)
            .map(|c| c.name.as_str())
            .collect();
        let _ = writeln!(md, "- **Primitives UI** : {}", comps.join(", "));
    }

    let zone_key = zone
        .map(str::trim)
        .filter(|z| !z.is_empty())
        .unwrap_or(crate::feature_contract::UNCLASSIFIED_ZONE);
    if !design.expressiveness_by_zone.is_empty() {
        if let Some(level) = design.expressiveness_by_zone.get(zone_key) {
            let _ = writeln!(
                md,
                "- **Expressivité (zone `{zone_key}`)** : `{}`",
                expressiveness_label(*level)
            );
        } else {
            let _ = writeln!(
                md,
                "- **Expressivité (zone `{zone_key}`)** : `{}` (défaut)",
                expressiveness_label(ExpressivenessLevel::default())
            );
        }
    }

    write_art_direction_and_registries(md, design);
}

fn write_art_direction_and_registries(md: &mut String, design: &DesignContract) {
    if let Some(motion) = &design.motion_profile {
        let _ = writeln!(
            md,
            "- **Profil de mouvement** : `{}` · durée `{}-{} ms` · `prefers-reduced-motion` fallback: `{}` · profondeur 3D: `{}`",
            motion.style,
            motion.duration_ms_min,
            motion.duration_ms_max,
            if motion.prefers_reduced_motion_fallback {
                "oui"
            } else {
                "non"
            },
            if motion.allow_3d_depth { "oui" } else { "non" }
        );
    }

    if let Some(ad) = &design.art_direction {
        let _ = writeln!(
            md,
            "- **Direction Artistique** (`{}`) : **{}** · axes calme→spectaculaire `{}/10`, chaleureux→chirurgical `{}/10`, éditorial→app `{}/10`",
            ad.door,
            ad.selected_direction,
            ad.calm_to_spectacular,
            ad.warm_to_surgical,
            ad.editorial_to_app
        );
        let _ = writeln!(
            md,
            "  - Couches : layout `{}` · palette `{}` · motion `{}`",
            ad.layer_layout, ad.layer_palette, ad.layer_motion
        );
        if !ad.rejected_directions.is_empty() {
            let _ = writeln!(
                md,
                "  - Directions rejetées : {}",
                ad.rejected_directions.join(", ")
            );
        }
        if !ad.reference_urls.is_empty() {
            let _ = writeln!(md, "  - Références : {}", ad.reference_urls.join(", "));
        }
    }

    if !design.canonical_glossary.is_empty() {
        let _ = writeln!(
            md,
            "- **Glossaire canonique** : {}",
            design.canonical_glossary.join(", ")
        );
    }

    if !design.anti_patterns.is_empty() {
        let _ = writeln!(
            md,
            "- **Anti-patterns interdits** : {}",
            design.anti_patterns.join(" · ")
        );
    }

    if !design.approved_registries.is_empty() {
        let _ = writeln!(md, "- **Registres approuvés** :");
        for reg in &design.approved_registries {
            let _ = writeln!(
                md,
                "  - **{}** (`{}`) — `{}` · poids : {}",
                reg.name, reg.category, reg.install_cmd, reg.js_weight_note
            );
        }
    }
}

fn format_surface_label(surface: &Surface) -> String {
    surface.code_binding.as_ref().map_or_else(
        || surface.title.clone(),
        |binding| format!("{} ({})", surface.title, binding.route_pattern),
    )
}

fn normalize_text(input: &str) -> String {
    input
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

fn infer_archetype(surface: &Surface, route_pattern: Option<&str>) -> SurfaceArchetype {
    if let Some(explicit) = surface.archetype {
        return explicit;
    }
    let haystack = normalize_text(&format!(
        "{} {}",
        route_pattern.unwrap_or(""),
        surface.title
    ));

    if ["settings", "reglages", "config", "oauth", "consent"]
        .iter()
        .any(|kw| haystack.contains(kw))
    {
        return SurfaceArchetype::Settings;
    }
    if surface.kind == SurfaceKind::Modal
        || ["confirm", "modal", "delete", "invitation"]
            .iter()
            .any(|kw| haystack.contains(kw))
    {
        return SurfaceArchetype::ConfirmModal;
    }
    if ["cockpit", "dashboard", "accueil", "home", "ma-journee"]
        .iter()
        .any(|kw| haystack.contains(kw))
    {
        return SurfaceArchetype::Dashboard;
    }
    if ["[id]", "preparer", "edit", "new", "detail"]
        .iter()
        .any(|kw| haystack.contains(kw))
    {
        return SurfaceArchetype::Editor;
    }
    SurfaceArchetype::BulkList
}

const fn archetype_primary_cta(archetype: SurfaceArchetype) -> &'static str {
    match archetype {
        SurfaceArchetype::Dashboard => "Ouvrir le flux prioritaire",
        SurfaceArchetype::Editor => "Enregistrer",
        SurfaceArchetype::ConfirmModal => "Confirmer l'action",
        SurfaceArchetype::Settings => "Enregistrer les réglages",
        SurfaceArchetype::BulkList => "Créer",
    }
}

fn split_identifier_tokens(input: &str) -> Vec<String> {
    let normalized = normalize_text(input);
    let mut tokens = Vec::new();
    let mut current = String::new();

    for ch in input.chars() {
        if ch.is_alphanumeric() {
            if ch.is_uppercase()
                && !current.is_empty()
                && current.chars().last().is_some_and(char::is_lowercase)
            {
                tokens.push(normalize_text(&current));
                current.clear();
            }
            current.push(ch);
        } else if !current.is_empty() {
            tokens.push(normalize_text(&current));
            current.clear();
        }
    }
    if !current.is_empty() {
        tokens.push(normalize_text(&current));
    }

    if tokens.is_empty() {
        normalized
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect()
    } else {
        tokens
    }
}

fn canonical_token(token: &str) -> &str {
    if token.len() >= 4 {
        token.strip_suffix('s').unwrap_or(token)
    } else {
        token
    }
}

fn extract_significant_tokens(route: &str, title: &str) -> BTreeSet<String> {
    let combined = format!("{route} {title}");
    split_identifier_tokens(&combined)
        .into_iter()
        .filter(|t| t.len() >= 3 && !STOP_TOKENS.contains(&t.as_str()))
        .map(|t| canonical_token(&t).to_owned())
        .collect()
}

fn has_technical_token(object: &DomainObject) -> bool {
    let mut words = split_identifier_tokens(&object.name);
    if let Some(table) = &object.table_name {
        words.extend(split_identifier_tokens(table));
    }
    words.iter().any(|word| {
        let stem = canonical_token(word);
        TECHNICAL_TOKENS
            .iter()
            .any(|tech| *tech == word.as_str() || *tech == stem)
    })
}

fn shares_significant_token(object: &DomainObject, route_tokens: &BTreeSet<String>) -> bool {
    if route_tokens.is_empty() {
        return false;
    }
    let mut words = split_identifier_tokens(&object.name);
    if let Some(table) = &object.table_name {
        words.extend(split_identifier_tokens(table));
    }
    words
        .iter()
        .any(|w| w.len() >= 3 && route_tokens.contains(canonical_token(w)))
}

#[allow(clippy::fn_params_excessive_bools)]
fn score_object(
    object: &DomainObject,
    referenced_by_rule: bool,
    is_direct: bool,
    has_direct_distinction: bool,
    route_tokens: &BTreeSet<String>,
    in_scenario: bool,
) -> PageObjectRanking {
    let mut score = 0_i32;
    let mut reasons = Vec::new();

    if referenced_by_rule {
        score += 100;
        reasons.push("règle métier liée".to_owned());
    }
    if has_direct_distinction {
        if is_direct {
            score += 55;
            reasons.push("direct (hop 0/1)".to_owned());
        } else {
            score -= 35;
            reasons.push("hérité via helper partagé (hop 2)".to_owned());
        }
    }
    let route_match = shares_significant_token(object, route_tokens);
    if route_match {
        score += 80;
        reasons.push("aligné avec la route/titre".to_owned());
    }
    if in_scenario && is_direct {
        score += 40;
        reasons.push("parcours utilisateur actif".to_owned());
    }
    if object.fields.len() >= 5 && is_direct {
        score += 20;
        reasons.push(format!("{} champs", object.fields.len()));
    }
    if has_technical_token(object) {
        score -= 50;
        reasons.push("table technique".to_owned());
    }

    let role = if !is_direct && !route_match && !referenced_by_rule {
        PageObjectRole::Technical
    } else if score >= 60 {
        PageObjectRole::Pivot
    } else if score >= 0 {
        PageObjectRole::Satellite
    } else {
        PageObjectRole::Technical
    };

    let reason = if reasons.is_empty() {
        "lié directement à la surface".to_owned()
    } else {
        reasons.join(" · ")
    };

    PageObjectRanking {
        object_id: object.id.clone(),
        name: object.name.clone(),
        table_name: object.table_name.clone(),
        role,
        field_count: object.fields.len(),
        rls_enabled: object.rls_enabled,
        is_direct,
        score,
        reason,
    }
}

fn compute_cognitive_budget(
    active_blocks: &[WireframeBlock],
    object_count: usize,
    outgoing_business_edges: usize,
    persona_previews: &[PagePersonaPreview],
) -> PageCognitiveBudget {
    let p1_blocks = active_blocks
        .iter()
        .filter(|b| b.priority == ReadingPriority::P1)
        .count();
    let primary_ctas = active_blocks
        .iter()
        .filter(|b| b.block_type == "primary_action")
        .count();
    let divergent_personas = persona_previews
        .iter()
        .filter(|p| p.hidden_blocks > 0 || p.ui_access == PersonaAccessLevel::Blocked)
        .count();

    let mut score = p1_blocks * 6
        + object_count.min(25) * 2
        + outgoing_business_edges.min(10) * 2
        + divergent_personas.min(4) * 5;
    if p1_blocks > P1_MAX_BLOCKS {
        score += (p1_blocks - P1_MAX_BLOCKS) * 15;
    }
    if primary_ctas > 1 {
        score += (primary_ctas - 1) * 20;
    }
    let score = score.min(100);

    let level = if score >= 70 || p1_blocks > P1_MAX_BLOCKS || primary_ctas > 1 {
        "overloaded"
    } else if score >= 40 {
        "dense"
    } else {
        "calm"
    }
    .to_owned();

    let mut warnings = Vec::new();
    if p1_blocks > P1_MAX_BLOCKS {
        warnings.push(format!(
            "Zone P1 surchargée ({p1_blocks} blocs, maximum recommandé : {P1_MAX_BLOCKS})."
        ));
    }
    if primary_ctas > 1 {
        warnings.push(format!(
            "{primary_ctas} actions principales concurrentes en P1 (max recommandé : 1)."
        ));
    }
    if object_count > 15 {
        warnings.push(format!(
            "{object_count} objets liés : déporter les données annexes dans des onglets ou un tiroir."
        ));
    }
    if outgoing_business_edges > 6 {
        warnings.push(format!(
            "{outgoing_business_edges} sorties métier : hiérarchiser le parcours principal."
        ));
    }
    if divergent_personas > 0 {
        warnings.push(format!(
            "{divergent_personas} persona(s) voient une version restreinte ou bloquée de la page."
        ));
    }

    PageCognitiveBudget {
        score,
        level,
        p1_blocks,
        p1_max: P1_MAX_BLOCKS,
        primary_ctas,
        object_count,
        outgoing_business_edges,
        divergent_personas,
        warnings,
    }
}

fn compute_unrepresented(
    existing_blocks: &[WireframeBlock],
    linked_rules: &[&BusinessRule],
    outgoing_pairs: &[(SurfaceId, String)],
) -> (Vec<String>, Vec<String>) {
    let represented_refs: BTreeSet<&EntityId> = existing_blocks
        .iter()
        .flat_map(|b| b.graph_refs.iter())
        .collect();
    let represented_targets: BTreeSet<&SurfaceId> = existing_blocks
        .iter()
        .filter_map(|b| b.target_surface_id.as_ref())
        .collect();

    let unrepresented_rules = linked_rules
        .iter()
        .filter(|rule| !represented_refs.contains(&EntityId::from(rule.id.clone())))
        .map(|rule| format!("{} — {}", rule.code, rule.title))
        .collect();

    let unrepresented_outgoing = outgoing_pairs
        .iter()
        .filter(|(target_id, _)| !represented_targets.contains(target_id))
        .take(MAX_IO_CONTEXT_ITEMS)
        .map(|(_, label)| label.clone())
        .collect();

    (unrepresented_rules, unrepresented_outgoing)
}

fn build_grill_questions(
    surface: &Surface,
    archetype: SurfaceArchetype,
    budget: &PageCognitiveBudget,
    linked_rules: &[&BusinessRule],
) -> Vec<PageGrillQuestion> {
    let mut questions = Vec::new();
    let must_count = linked_rules
        .iter()
        .filter(|r| r.severity == RuleSeverity::Must)
        .count();

    if budget.object_count > 15 {
        questions.push(PageGrillQuestion {
            id: "ia-density".to_owned(),
            category: "density".to_owned(),
            question: "Quels sont les 3 champs ou indicateurs absolument nécessaires au-dessus de la ligne de flottaison (P1) ?".to_owned(),
            context: format!("{} objets métier sont liés à `{}`.", budget.object_count, surface.title),
        });
    }

    if surface.states.empty == StateCoverage::Missing
        || surface.states.loading == StateCoverage::Missing
    {
        questions.push(PageGrillQuestion {
            id: "ia-states".to_owned(),
            category: "states".to_owned(),
            question: "Que doit voir l'utilisateur en cas de liste vide ou de chargement lent (4G / mobile) ?".to_owned(),
            context: "Les états `empty` et/ou `loading` ne sont pas encore couverts.".to_owned(),
        });
    }

    if budget.outgoing_business_edges == 0 {
        questions.push(PageGrillQuestion {
            id: "ia-flow".to_owned(),
            category: "flow".to_owned(),
            question: "Quelle est la prochaine action naturelle de l'utilisateur après cette page (rebond métier) ?".to_owned(),
            context: "Aucune arête métier sortante n'est déclarée.".to_owned(),
        });
    }

    if budget.divergent_personas > 0 {
        questions.push(PageGrillQuestion {
            id: "ia-personas".to_owned(),
            category: "personas".to_owned(),
            question: "Les rôles restreints ont-ils besoin d'une vue dédiée simplifiée ou d'un bandeau lecture seule explicite ?".to_owned(),
            context: format!("{} persona(s) présentent un écart de visibilité.", budget.divergent_personas),
        });
    }

    if must_count > 0 {
        questions.push(PageGrillQuestion {
            id: "ia-rules".to_owned(),
            category: "rules".to_owned(),
            question: "À quel moment exact les garde-fous critiques doivent-ils apparaître avant validation ?".to_owned(),
            context: format!("{must_count} règle(s) MUST s'appliquent à cette surface."),
        });
    }

    if questions.len() < 3 {
        let (id, question) = archetype_grill_fallback(archetype);
        questions.push(PageGrillQuestion {
            id: id.to_owned(),
            category: "archetype".to_owned(),
            question: question.to_owned(),
            context: format!("Archétype inféré : {archetype:?}."),
        });
    }
    if questions.len() < 3 {
        questions.push(PageGrillQuestion {
            id: "ia-cta".to_owned(),
            category: "hierarchy".to_owned(),
            question: "Si un seul bouton devait rester visible en P1, lequel garder ?".to_owned(),
            context: format!(
                "{} action(s) principale(s) détectée(s).",
                budget.primary_ctas
            ),
        });
    }
    if questions.len() < 3 {
        questions.push(PageGrillQuestion {
            id: "ia-progressive".to_owned(),
            category: "disclosure".to_owned(),
            question:
                "Quels détails peuvent être déplacés dans un tiroir P3 ou un onglet secondaire ?"
                    .to_owned(),
            context: format!(
                "Budget cognitif actuel : {} ({}/100).",
                budget.level, budget.score
            ),
        });
    }

    questions.truncate(MAX_GRILL_QUESTIONS);
    questions
}

const fn archetype_grill_fallback(archetype: SurfaceArchetype) -> (&'static str, &'static str) {
    match archetype {
        SurfaceArchetype::Dashboard => (
            "ia-arch-dashboard",
            "Quel KPI unique décide si la journée ou la file est sous contrôle ?",
        ),
        SurfaceArchetype::Editor => (
            "ia-arch-editor",
            "Comment l'utilisateur récupère-t-il son brouillon s'il quitte l'écran avant de sauvegarder ?",
        ),
        SurfaceArchetype::ConfirmModal => (
            "ia-arch-modal",
            "L'impact irréversible de la confirmation est-il chiffré et lisible en moins de 3 secondes ?",
        ),
        SurfaceArchetype::Settings => (
            "ia-arch-settings",
            "Quels réglages nécessitent une confirmation ou un redémarrage explicite ?",
        ),
        SurfaceArchetype::BulkList => (
            "ia-arch-list",
            "Quel filtre par défaut évite à l'utilisateur de parcourir des lignes déjà traitées ?",
        ),
    }
}
