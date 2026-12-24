use std::collections::{BTreeMap, BTreeSet};

use routeloom_model::{
    BusinessRule, ContextItem, ContextPriority, DecisionStatus, DomainObject, EntityId,
    FocusedContextPack, MacroDecisionEntry, MacroIndexPack, MacroObjectEntry, MacroPersonaEntry,
    MacroRuleEntry, MacroScenarioEntry, MacroSurfaceEntry, Persona, PersonaAccessLevel, ProposalId,
    ProposalKind, ProposalState, Scenario, StaleStatus, SurfaceId, SurfaceStatus,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::GraphError;
use crate::graph::{missing_states_for, ProductGraph};

/// Default token budget for compact onboarding/ingestion packs.
pub const DEFAULT_INGESTION_PACK_BUDGET: usize = 3_000;

/// Default token budget for compact intra-page IA packs.
pub const DEFAULT_PAGE_IA_PACK_BUDGET: usize = 2_500;

const MAX_INGESTION_SAMPLE_ROUTES: usize = 5;
const MAX_INGESTION_OBJECTS: usize = 25;
const MAX_INGESTION_SURFACES_WITHOUT_INTENT: usize = 20;
const MAX_PAGE_IA_RANKED_OBJECTS: usize = 15;

/// Default token budget for Level-2 focused context packs (`ADR-0011`).
pub const DEFAULT_FOCUSED_PACK_BUDGET: usize = 3_000;

/// Hard upper bound for Level-2 focused context pack budgets.
pub const MAX_FOCUSED_PACK_BUDGET: usize = 8_000;

/// Level-3 complete unit fiche returned by `build_entity_pack` (`read_entity`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityPack {
    pub id: EntityId,
    pub kind: &'static str,
    pub stale: StaleStatus,
    pub untrusted: bool,
    pub payload: serde_json::Value,
    pub estimated_tokens: usize,
}

/// Deterministic conservative token estimator (`ceil(bytes / 4)`).
#[must_use]
pub const fn estimate_tokens(text: &str) -> usize {
    text.len().div_ceil(4)
}

fn estimate_json_tokens(value: &serde_json::Value) -> Result<usize, GraphError> {
    let serialized =
        serde_json::to_string(value).map_err(|err| GraphError::Serialization(err.to_string()))?;
    Ok(estimate_tokens(&serialized))
}

fn estimate_value_tokens(value: &serde_json::Value) -> usize {
    serde_json::to_string(value).map_or(0, |s| estimate_tokens(&s))
}

fn trim_ingestion_pack_to_budget(
    pack: &mut serde_json::Value,
    zones: &mut Vec<serde_json::Value>,
    objects: &mut Vec<serde_json::Value>,
    surfaces_without_intent: &mut Vec<serde_json::Value>,
) {
    let mut est = estimate_value_tokens(pack);
    while est > DEFAULT_INGESTION_PACK_BUDGET && !surfaces_without_intent.is_empty() {
        surfaces_without_intent.pop();
        pack["surfaces_without_intent"] = json!(*surfaces_without_intent);
        est = estimate_value_tokens(pack);
    }
    while est > DEFAULT_INGESTION_PACK_BUDGET && !objects.is_empty() {
        objects.pop();
        pack["objects"] = json!(*objects);
        est = estimate_value_tokens(pack);
    }
    while est > DEFAULT_INGESTION_PACK_BUDGET && !zones.is_empty() {
        zones.pop();
        pack["zones"] = json!(*zones);
        est = estimate_value_tokens(pack);
    }
    pack["estimated_tokens"] = json!(est);
    let final_est = estimate_value_tokens(pack);
    if final_est != est {
        pack["estimated_tokens"] = json!(final_est);
    }
}

impl ProductGraph {
    /// Builds the Level-1 ultra-light macro index pack (`ADR-0011`).
    ///
    /// Strictly excludes `superseded` and `deprecated` Decisions as well as `deprecated` Surfaces.
    #[must_use]
    pub fn build_macro_index_pack(&self) -> MacroIndexPack {
        let surfaces: Vec<MacroSurfaceEntry> = self
            .surfaces()
            .values()
            .filter(|s| s.status != SurfaceStatus::Deprecated)
            .map(|surface| {
                let entity_id = EntityId::from(surface.id.clone());
                MacroSurfaceEntry {
                    id: surface.id.clone(),
                    title: surface.title.clone(),
                    route_pattern: surface
                        .code_binding
                        .as_ref()
                        .map(|b| b.route_pattern.clone()),
                    fidelity: surface.fidelity,
                    status: surface.status,
                    missing_states: missing_states_for(surface),
                    stale: self.is_stale(&entity_id),
                }
            })
            .collect();

        let active_decisions: Vec<MacroDecisionEntry> = self
            .decisions()
            .values()
            .filter(|d| d.status == DecisionStatus::Active)
            .map(|decision| {
                let entity_id = EntityId::from(decision.id.clone());
                MacroDecisionEntry {
                    id: decision.id.clone(),
                    code: decision.code.clone(),
                    title: decision.title.clone(),
                    status: decision.status,
                    stale: self.is_stale(&entity_id),
                }
            })
            .collect();

        let personas: Vec<MacroPersonaEntry> = self
            .personas()
            .values()
            .map(|p| MacroPersonaEntry {
                id: p.id.clone(),
                name: p.name.clone(),
                role: p.role.clone(),
                plan: p.plan.clone(),
            })
            .collect();

        let scenarios: Vec<MacroScenarioEntry> = self
            .scenarios()
            .values()
            .map(|s| MacroScenarioEntry {
                id: s.id.clone(),
                code: s.code.clone(),
                title: s.title.clone(),
                persona_id: s.persona_id.clone(),
                step_count: s.steps.len(),
                stale: self.is_stale(&EntityId::from(s.id.clone())),
            })
            .collect();

        let rules: Vec<MacroRuleEntry> = self
            .rules()
            .values()
            .map(|r| MacroRuleEntry {
                id: r.id.clone(),
                code: r.code.clone(),
                title: r.title.clone(),
                severity: r.severity,
                stale: self.is_stale(&EntityId::from(r.id.clone())),
            })
            .collect();

        let objects: Vec<MacroObjectEntry> = self
            .objects()
            .values()
            .map(|o| MacroObjectEntry {
                id: o.id.clone(),
                name: o.name.clone(),
                rls_persona_count: o.rls_matrix.len(),
                stale: self.is_stale(&EntityId::from(o.id.clone())),
            })
            .collect();

        let stale_count = surfaces.iter().filter(|s| s.stale).count()
            + active_decisions.iter().filter(|d| d.stale).count()
            + personas
                .iter()
                .filter(|p| self.is_stale(&EntityId::from(p.id.clone())))
                .count()
            + scenarios.iter().filter(|s| s.stale).count()
            + rules.iter().filter(|r| r.stale).count()
            + objects.iter().filter(|o| o.stale).count();

        let mut pack = MacroIndexPack {
            surfaces,
            active_decisions,
            personas,
            scenarios,
            rules,
            objects,
            stale_count,
            missing_ref_count: self.missing_refs().len(),
            estimated_tokens: 0,
        };
        pack.estimated_tokens = serde_json::to_string(&pack).map_or(0, |s| estimate_tokens(&s));
        pack
    }

    /// Builds a compact onboarding/ingestion pack targeting `<= 3 000` tokens.
    #[must_use]
    pub fn build_ingestion_pack(&self) -> serde_json::Value {
        let (mut zones, mut surfaces_without_intent) = self.collect_ingestion_zones_and_intent();
        let (mut objects, total_objects, objects_missing_rls_count) =
            self.collect_ingestion_objects();

        let personas: Vec<serde_json::Value> = self
            .personas()
            .values()
            .map(|p| json!({ "id": p.id, "name": p.name, "role": p.role }))
            .collect();

        let pending_persona_drafts = self
            .proposals()
            .values()
            .filter(|loaded| {
                loaded.proposal.state == ProposalState::Pending
                    && loaded.proposal.kind == ProposalKind::PersonaDraft
            })
            .count();

        let instructions = "Use `propose_change` to enrich this graph without modifying official files: \
            `persona_draft` with `op: create_persona` (`CreatePersona`), \
            `rule_draft` with `op: create_business_rule` (`CreateBusinessRule`), \
            `scenario_draft` with `op: create_scenario` (`CreateScenario`), \
            or `op: update_surface` (`UpdateSurface`) to replace auto-discovered route summaries with product intent.";

        let mut pack = json!({
            "zones": zones,
            "objects": objects,
            "total_objects": total_objects,
            "objects_missing_rls_count": objects_missing_rls_count,
            "personas": personas,
            "pending_persona_drafts": pending_persona_drafts,
            "surfaces_without_intent": surfaces_without_intent,
            "instructions": instructions,
            "estimated_tokens": 0,
        });

        trim_ingestion_pack_to_budget(
            &mut pack,
            &mut zones,
            &mut objects,
            &mut surfaces_without_intent,
        );
        pack
    }

    /// Builds a compact intra-page IA pack targeting `<= 2 500` tokens.
    pub fn build_page_ia_pack(
        &self,
        surface_id: &SurfaceId,
    ) -> Result<serde_json::Value, GraphError> {
        let blueprint = self.analyze_page_ia(surface_id)?;
        let total_ranked_objects = blueprint.ranked_objects.len();
        let mut ranked_objects: Vec<serde_json::Value> = blueprint
            .ranked_objects
            .iter()
            .take(MAX_PAGE_IA_RANKED_OBJECTS)
            .map(|o| {
                json!({
                    "object_id": o.object_id,
                    "name": o.name,
                    "role": o.role,
                    "is_direct": o.is_direct,
                    "score": o.score,
                    "field_count": o.field_count,
                    "reason": o.reason,
                })
            })
            .collect();
        let mut unrepresented_rules = blueprint.unrepresented_rules.clone();
        let mut unrepresented_outgoing = blueprint.unrepresented_outgoing.clone();
        let mut persona_divergences: Vec<serde_json::Value> = blueprint
            .persona_previews
            .iter()
            .filter(|p| {
                p.hidden_blocks > 0
                    || p.ui_access == PersonaAccessLevel::Blocked
                    || p.read_only_blocks > 0
            })
            .map(|p| {
                json!({
                    "persona_id": p.persona_id,
                    "persona_name": p.persona_name,
                    "role": p.role,
                    "ui_access": p.ui_access,
                    "visible_blocks": p.visible_blocks,
                    "read_only_blocks": p.read_only_blocks,
                    "hidden_blocks": p.hidden_blocks,
                    "hidden_reasons": p.hidden_reasons,
                })
            })
            .collect();

        let instructions = "Use `propose_change` with `kind: \"wireframe_proposal\"` and \
            `patch: { op: \"update_wireframe\", surface_id, archetype, blocks }` to propose a \
            P1/P2/P3 wireframe without mutating official files. Keep P1 <= 3 blocks and max 1 `primary_action`.";

        let design_tokens_summary: Vec<String> = self.design().map_or_default(|d| {
            d.tokens
                .iter()
                .take(15)
                .map(|t| format!("{}={}", t.name, t.value))
                .collect()
        });

        let mut pack = json!({
            "surface_id": blueprint.surface_id,
            "surface_title": blueprint.surface_title,
            "route_pattern": blueprint.route_pattern,
            "inferred_archetype": blueprint.inferred_archetype,
            "cognitive_budget": blueprint.cognitive_budget,
            "total_ranked_objects": total_ranked_objects,
            "ranked_objects": ranked_objects,
            "unrepresented_rules": unrepresented_rules,
            "unrepresented_outgoing": unrepresented_outgoing,
            "grill_questions": blueprint.grill_questions,
            "persona_divergences": persona_divergences,
            "proposed_block_count": blueprint.proposed_blocks.len(),
            "design_tokens_summary": design_tokens_summary,
            "instructions": instructions,
            "estimated_tokens": 0,
        });

        let mut est = estimate_value_tokens(&pack);
        while est > DEFAULT_PAGE_IA_PACK_BUDGET && !unrepresented_outgoing.is_empty() {
            unrepresented_outgoing.pop();
            pack["unrepresented_outgoing"] = json!(unrepresented_outgoing);
            est = estimate_value_tokens(&pack);
        }
        while est > DEFAULT_PAGE_IA_PACK_BUDGET && !unrepresented_rules.is_empty() {
            unrepresented_rules.pop();
            pack["unrepresented_rules"] = json!(unrepresented_rules);
            est = estimate_value_tokens(&pack);
        }
        while est > DEFAULT_PAGE_IA_PACK_BUDGET && !persona_divergences.is_empty() {
            persona_divergences.pop();
            pack["persona_divergences"] = json!(persona_divergences);
            est = estimate_value_tokens(&pack);
        }
        while est > DEFAULT_PAGE_IA_PACK_BUDGET && !ranked_objects.is_empty() {
            ranked_objects.pop();
            pack["ranked_objects"] = json!(ranked_objects);
            est = estimate_value_tokens(&pack);
        }
        pack["estimated_tokens"] = json!(est);
        let final_est = estimate_value_tokens(&pack);
        if final_est != est {
            pack["estimated_tokens"] = json!(final_est);
        }
        Ok(pack)
    }

    fn collect_ingestion_zones_and_intent(
        &self,
    ) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
        let mut zones_map: BTreeMap<&str, (usize, usize, Vec<String>)> = BTreeMap::new();
        let mut surfaces_without_intent: Vec<serde_json::Value> = Vec::new();

        for surface in self
            .surfaces()
            .values()
            .filter(|s| s.status != SurfaceStatus::Deprecated)
        {
            let zone_key = surface
                .zone
                .as_deref()
                .map(str::trim)
                .filter(|z| !z.is_empty())
                .unwrap_or("Non classé");
            let entry = zones_map
                .entry(zone_key)
                .or_insert_with(|| (0, 0, Vec::new()));
            entry.0 += 1;
            entry.1 += missing_states_for(surface).len();
            let route = surface
                .code_binding
                .as_ref()
                .map(|b| b.route_pattern.as_str());
            if let Some(route_pat) = route {
                if entry.2.len() < MAX_INGESTION_SAMPLE_ROUTES
                    && !entry.2.iter().any(|r| r == route_pat)
                {
                    entry.2.push(route_pat.to_owned());
                }
            }

            if surface.summary.starts_with("Discovered route")
                && surfaces_without_intent.len() < MAX_INGESTION_SURFACES_WITHOUT_INTENT
            {
                surfaces_without_intent.push(json!({
                    "id": surface.id,
                    "title": surface.title,
                    "route_pattern": route,
                    "zone": surface.zone,
                }));
            }
        }

        let zones = zones_map
            .into_iter()
            .map(
                |(zone, (surface_count, missing_state_count, sample_routes))| {
                    json!({
                        "zone": zone,
                        "surface_count": surface_count,
                        "missing_state_count": missing_state_count,
                        "sample_routes": sample_routes,
                    })
                },
            )
            .collect();
        (zones, surfaces_without_intent)
    }

    fn collect_ingestion_objects(&self) -> (Vec<serde_json::Value>, usize, usize) {
        let total_objects = self.objects().len();
        let mut sorted_objects: Vec<&DomainObject> = self.objects().values().collect();
        let objects_missing_rls_count = sorted_objects
            .iter()
            .filter(|o| o.rls_enabled == Some(false) || o.rls_matrix.is_empty())
            .count();
        sorted_objects.sort_by(|a, b| {
            let a_priority =
                u8::from(a.rls_enabled != Some(false)) + u8::from(!a.rls_matrix.is_empty());
            let b_priority =
                u8::from(b.rls_enabled != Some(false)) + u8::from(!b.rls_matrix.is_empty());
            a_priority
                .cmp(&b_priority)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        });

        let objects = sorted_objects
            .into_iter()
            .take(MAX_INGESTION_OBJECTS)
            .map(|obj| {
                json!({
                    "id": obj.id,
                    "name": obj.name,
                    "table_name": obj.table_name,
                    "rls_enabled": obj.rls_enabled,
                    "field_count": obj.fields.len(),
                    "policy_count": obj.raw_policies.len(),
                    "has_rls_matrix": !obj.rls_matrix.is_empty(),
                })
            })
            .collect();
        (objects, total_objects, objects_missing_rls_count)
    }

    /// Builds a Level-2 focused context pack scoped around `target_id`.
    ///
    /// - Strictly excludes `superseded` and `deprecated` Decisions from linked context.
    /// - Priority order: **P1** (target + active linked Decisions + stale status),
    ///   **P2** (1-hop neighboring Surfaces + their active linked Decisions),
    ///   **P3** (pending Proposals targeting `target_id`, flagged `untrusted: true`).
    /// - Enforces `max_tokens` (clamped to `1..=8000`) and reports omitted IDs in `truncated_ids`.
    pub fn build_focused_context_pack(
        &self,
        target_id: &EntityId,
        max_tokens: usize,
    ) -> Result<FocusedContextPack, GraphError> {
        let budget = max_tokens.clamp(1, MAX_FOCUSED_PACK_BUDGET);
        let mut candidates: Vec<ContextItem> = Vec::new();
        let mut seen_ids: BTreeSet<EntityId> = BTreeSet::new();

        if let Some(surface) = self.find_surface_by_entity(target_id) {
            self.collect_surface_context(surface, target_id, &mut seen_ids, &mut candidates);
        } else if let Some(decision) = self.find_decision_by_entity(target_id) {
            if decision.status != DecisionStatus::Active {
                return Err(GraphError::EntityNotFound(target_id.clone()));
            }
            self.collect_decision_context(decision, target_id, &mut seen_ids, &mut candidates);
        } else if let Some(scenario) = self.find_scenario_by_entity(target_id) {
            self.collect_scenario_context(scenario, target_id, &mut seen_ids, &mut candidates);
        } else if let Some(persona) = self.find_persona_by_entity(target_id) {
            self.collect_persona_context(persona, target_id, &mut seen_ids, &mut candidates);
        } else if let Some(rule) = self.find_rule_by_entity(target_id) {
            self.collect_rule_context(rule, target_id, &mut seen_ids, &mut candidates);
        } else if let Some(object) = self.find_object_by_entity(target_id) {
            self.collect_object_context(object, target_id, &mut seen_ids, &mut candidates);
        } else {
            return Err(GraphError::EntityNotFound(target_id.clone()));
        }

        self.push_pending_proposals(target_id, &mut seen_ids, &mut candidates)?;

        candidates.sort_by(|a, b| a.priority.cmp(&b.priority).then_with(|| a.id.cmp(&b.id)));

        let mut items = Vec::new();
        let mut truncated_ids = Vec::new();
        let mut used_tokens = 0_usize;

        for item in candidates {
            let item_tokens = estimate_json_tokens(
                &serde_json::to_value(&item)
                    .map_err(|e| GraphError::Serialization(e.to_string()))?,
            )?;
            if used_tokens + item_tokens <= budget {
                used_tokens += item_tokens;
                items.push(item);
            } else {
                truncated_ids.push(item.id);
            }
        }

        Ok(FocusedContextPack {
            target_id: target_id.clone(),
            items,
            truncated_ids,
            estimated_tokens: used_tokens,
        })
    }

    /// Builds a Level-3 complete normalized unit fiche (`read_entity`).
    pub fn build_entity_pack(&self, id: &EntityId) -> Result<EntityPack, GraphError> {
        if let Some(decision) = self.find_decision_by_entity(id) {
            let payload = serde_json::to_value(decision)
                .map_err(|err| GraphError::Serialization(err.to_string()))?;
            let estimated_tokens = estimate_json_tokens(&payload)?;
            return Ok(EntityPack {
                id: id.clone(),
                kind: "decision",
                stale: self.stale_status(id),
                untrusted: false,
                payload,
                estimated_tokens,
            });
        }

        if let Some(surface) = self.find_surface_by_entity(id) {
            let payload = serde_json::to_value(surface)
                .map_err(|err| GraphError::Serialization(err.to_string()))?;
            let estimated_tokens = estimate_json_tokens(&payload)?;
            return Ok(EntityPack {
                id: id.clone(),
                kind: "surface",
                stale: self.stale_status(id),
                untrusted: false,
                payload,
                estimated_tokens,
            });
        }

        if let Some(persona) = self.find_persona_by_entity(id) {
            let payload = serde_json::to_value(persona)
                .map_err(|err| GraphError::Serialization(err.to_string()))?;
            let estimated_tokens = estimate_json_tokens(&payload)?;
            return Ok(EntityPack {
                id: id.clone(),
                kind: "persona",
                stale: self.stale_status(id),
                untrusted: false,
                payload,
                estimated_tokens,
            });
        }

        if let Some(scenario) = self.find_scenario_by_entity(id) {
            return self.make_entity_pack(id, "scenario", false, scenario);
        }

        if let Some(rule) = self.find_rule_by_entity(id) {
            return self.make_entity_pack(id, "rule", false, rule);
        }

        if let Some(object) = self.find_object_by_entity(id) {
            return self.make_entity_pack(id, "object", false, object);
        }

        if let Ok(prop_id) = id.as_str().parse::<ProposalId>() {
            if let Some(loaded) = self.proposals().get(&prop_id) {
                let payload = serde_json::to_value(&loaded.proposal)
                    .map_err(|err| GraphError::Serialization(err.to_string()))?;
                let estimated_tokens = estimate_json_tokens(&payload)?;
                return Ok(EntityPack {
                    id: id.clone(),
                    kind: "proposal",
                    stale: StaleStatus::Fresh,
                    untrusted: true,
                    payload,
                    estimated_tokens,
                });
            }
        }

        Err(GraphError::EntityNotFound(id.clone()))
    }

    fn make_entity_pack<T: Serialize>(
        &self,
        id: &EntityId,
        kind: &'static str,
        untrusted: bool,
        entity: &T,
    ) -> Result<EntityPack, GraphError> {
        let payload = serde_json::to_value(entity)
            .map_err(|err| GraphError::Serialization(err.to_string()))?;
        let estimated_tokens = estimate_json_tokens(&payload)?;
        Ok(EntityPack {
            id: id.clone(),
            kind,
            stale: self.stale_status(id),
            untrusted,
            payload,
            estimated_tokens,
        })
    }

    fn collect_surface_context(
        &self,
        surface: &routeloom_model::Surface,
        target_id: &EntityId,
        seen_ids: &mut BTreeSet<EntityId>,
        candidates: &mut Vec<ContextItem>,
    ) {
        let stale = self.stale_status(target_id);
        candidates.push(ContextItem {
            id: target_id.clone(),
            priority: ContextPriority::P1,
            provenance: "store:surface".to_owned(),
            untrusted: false,
            payload: json!({
                "surface": surface,
                "stale": stale,
            }),
        });
        seen_ids.insert(target_id.clone());

        self.push_active_linked_decisions(
            surface.validated_refs.keys(),
            ContextPriority::P1,
            seen_ids,
            candidates,
        );

        for neighbor_id in self.neighboring_surfaces(&surface.id) {
            let neighbor_entity = EntityId::from(neighbor_id.clone());
            let Some(neighbor) = self.surface(&neighbor_id) else {
                continue;
            };
            if neighbor.status == SurfaceStatus::Deprecated {
                continue;
            }
            if seen_ids.insert(neighbor_entity.clone()) {
                candidates.push(ContextItem {
                    id: neighbor_entity.clone(),
                    priority: ContextPriority::P2,
                    provenance: "store:surface".to_owned(),
                    untrusted: false,
                    payload: json!({
                        "id": neighbor.id,
                        "title": neighbor.title,
                        "kind": neighbor.kind,
                        "fidelity": neighbor.fidelity,
                        "status": neighbor.status,
                        "missing_states": missing_states_for(neighbor),
                        "stale": self.is_stale(&neighbor_entity),
                    }),
                });
            }
            self.push_active_linked_decisions(
                neighbor.validated_refs.keys(),
                ContextPriority::P2,
                seen_ids,
                candidates,
            );
        }

        self.push_surface_linked_scenarios_and_rules(&surface.id, seen_ids, candidates);
    }

    fn push_surface_linked_scenarios_and_rules(
        &self,
        surface_id: &routeloom_model::SurfaceId,
        seen_ids: &mut BTreeSet<EntityId>,
        candidates: &mut Vec<ContextItem>,
    ) {
        for scenario in self.scenarios().values() {
            if !scenario.steps.iter().any(|s| s.surface_id == *surface_id) {
                continue;
            }
            let scen_entity = EntityId::from(scenario.id.clone());
            if seen_ids.insert(scen_entity.clone()) {
                candidates.push(ContextItem {
                    id: scen_entity,
                    priority: ContextPriority::P2,
                    provenance: "store:scenario".to_owned(),
                    untrusted: false,
                    payload: json!({
                        "id": scenario.id,
                        "code": scenario.code,
                        "title": scenario.title,
                        "persona_id": scenario.persona_id,
                        "step_count": scenario.steps.len(),
                    }),
                });
            }
        }

        for rule in self.rules().values() {
            if !rule.surface_ids.contains(surface_id) {
                continue;
            }
            let rule_entity = EntityId::from(rule.id.clone());
            if seen_ids.insert(rule_entity.clone()) {
                candidates.push(ContextItem {
                    id: rule_entity.clone(),
                    priority: ContextPriority::P2,
                    provenance: "store:rule".to_owned(),
                    untrusted: false,
                    payload: json!({
                        "id": rule.id,
                        "code": rule.code,
                        "title": rule.title,
                        "statement": rule.statement,
                        "severity": rule.severity,
                        "object_id": rule.object_id,
                        "stale": self.is_stale(&rule_entity),
                    }),
                });
            }
        }
    }

    fn collect_rule_context(
        &self,
        rule: &BusinessRule,
        target_id: &EntityId,
        seen_ids: &mut BTreeSet<EntityId>,
        candidates: &mut Vec<ContextItem>,
    ) {
        candidates.push(ContextItem {
            id: target_id.clone(),
            priority: ContextPriority::P1,
            provenance: "store:rule".to_owned(),
            untrusted: false,
            payload: json!({
                "rule": rule,
                "stale": self.stale_status(target_id),
            }),
        });
        seen_ids.insert(target_id.clone());

        self.push_active_linked_decisions(
            rule.validated_refs.keys(),
            ContextPriority::P1,
            seen_ids,
            candidates,
        );

        if let Some(obj_id) = &rule.object_id {
            if let Some(object) = self.object(obj_id) {
                let obj_entity = EntityId::from(object.id.clone());
                if seen_ids.insert(obj_entity.clone()) {
                    candidates.push(ContextItem {
                        id: obj_entity.clone(),
                        priority: ContextPriority::P1,
                        provenance: "store:object".to_owned(),
                        untrusted: false,
                        payload: json!({
                            "object": object,
                            "stale": self.stale_status(&obj_entity),
                        }),
                    });
                }
            }
        }

        for surf_id in &rule.surface_ids {
            let Some(surf) = self.surface(surf_id) else {
                continue;
            };
            let surf_entity = EntityId::from(surf.id.clone());
            if seen_ids.insert(surf_entity.clone()) {
                candidates.push(ContextItem {
                    id: surf_entity.clone(),
                    priority: ContextPriority::P2,
                    provenance: "store:surface".to_owned(),
                    untrusted: false,
                    payload: json!({
                        "id": surf.id,
                        "title": surf.title,
                        "kind": surf.kind,
                        "status": surf.status,
                        "stale": self.is_stale(&surf_entity),
                    }),
                });
            }
        }
    }

    fn collect_object_context(
        &self,
        object: &DomainObject,
        target_id: &EntityId,
        seen_ids: &mut BTreeSet<EntityId>,
        candidates: &mut Vec<ContextItem>,
    ) {
        candidates.push(ContextItem {
            id: target_id.clone(),
            priority: ContextPriority::P1,
            provenance: "store:object".to_owned(),
            untrusted: false,
            payload: json!({
                "object": object,
                "stale": self.stale_status(target_id),
            }),
        });
        seen_ids.insert(target_id.clone());

        self.push_active_linked_decisions(
            object.validated_refs.keys(),
            ContextPriority::P1,
            seen_ids,
            candidates,
        );

        for rule in self.rules().values() {
            if rule.object_id.as_ref() != Some(&object.id) {
                continue;
            }
            let rule_entity = EntityId::from(rule.id.clone());
            if seen_ids.insert(rule_entity.clone()) {
                candidates.push(ContextItem {
                    id: rule_entity.clone(),
                    priority: ContextPriority::P2,
                    provenance: "store:rule".to_owned(),
                    untrusted: false,
                    payload: json!({
                        "id": rule.id,
                        "code": rule.code,
                        "title": rule.title,
                        "severity": rule.severity,
                        "stale": self.is_stale(&rule_entity),
                    }),
                });
            }
        }

        for (pers_id, perms) in &object.rls_matrix {
            let Some(persona) = self.persona(pers_id) else {
                continue;
            };
            let pers_entity = EntityId::from(persona.id.clone());
            if seen_ids.insert(pers_entity.clone()) {
                candidates.push(ContextItem {
                    id: pers_entity,
                    priority: ContextPriority::P2,
                    provenance: "store:persona".to_owned(),
                    untrusted: false,
                    payload: json!({
                        "id": persona.id,
                        "name": persona.name,
                        "role": persona.role,
                        "rls": perms,
                    }),
                });
            }
        }
    }

    fn collect_scenario_context(
        &self,
        scenario: &Scenario,
        target_id: &EntityId,
        seen_ids: &mut BTreeSet<EntityId>,
        candidates: &mut Vec<ContextItem>,
    ) {
        let stale = self.stale_status(target_id);
        let diagnostics = self.diagnostics_for_scenario(scenario);
        let persona = scenario.persona_id.as_ref().and_then(|id| self.persona(id));

        candidates.push(ContextItem {
            id: target_id.clone(),
            priority: ContextPriority::P1,
            provenance: "store:scenario".to_owned(),
            untrusted: false,
            payload: json!({
                "scenario": scenario,
                "stale": stale,
                "diagnostics": diagnostics,
            }),
        });
        seen_ids.insert(target_id.clone());

        if let Some(p) = persona {
            let pers_entity = EntityId::from(p.id.clone());
            if seen_ids.insert(pers_entity.clone()) {
                candidates.push(ContextItem {
                    id: pers_entity,
                    priority: ContextPriority::P1,
                    provenance: "store:persona".to_owned(),
                    untrusted: false,
                    payload: json!({
                        "persona": p,
                        "stale": self.stale_status(&EntityId::from(p.id.clone())),
                    }),
                });
            }
        }

        self.push_active_linked_decisions(
            scenario.validated_refs.keys(),
            ContextPriority::P1,
            seen_ids,
            candidates,
        );

        for step in &scenario.steps {
            let surf_entity = EntityId::from(step.surface_id.clone());
            let Some(surf) = self.surface(&step.surface_id) else {
                continue;
            };
            if seen_ids.insert(surf_entity.clone()) {
                let access = persona.map(|p| p.access_for(&surf.id));
                candidates.push(ContextItem {
                    id: surf_entity.clone(),
                    priority: ContextPriority::P2,
                    provenance: "store:surface".to_owned(),
                    untrusted: false,
                    payload: json!({
                        "id": surf.id,
                        "title": surf.title,
                        "route_pattern": surf.code_binding.as_ref().map(|b| &b.route_pattern),
                        "access_level": access,
                        "missing_states": missing_states_for(surf),
                        "stale": self.is_stale(&surf_entity),
                    }),
                });
            }
            self.push_active_linked_decisions(
                surf.validated_refs.keys(),
                ContextPriority::P2,
                seen_ids,
                candidates,
            );
        }
    }

    fn collect_persona_context(
        &self,
        persona: &Persona,
        target_id: &EntityId,
        seen_ids: &mut BTreeSet<EntityId>,
        candidates: &mut Vec<ContextItem>,
    ) {
        candidates.push(ContextItem {
            id: target_id.clone(),
            priority: ContextPriority::P1,
            provenance: "store:persona".to_owned(),
            untrusted: false,
            payload: json!({
                "persona": persona,
                "stale": self.stale_status(target_id),
            }),
        });
        seen_ids.insert(target_id.clone());

        self.push_active_linked_decisions(
            persona.validated_refs.keys(),
            ContextPriority::P1,
            seen_ids,
            candidates,
        );

        for scenario in self.scenarios().values() {
            if scenario.persona_id.as_ref() != Some(&persona.id) {
                continue;
            }
            let scen_entity = EntityId::from(scenario.id.clone());
            if seen_ids.insert(scen_entity.clone()) {
                candidates.push(ContextItem {
                    id: scen_entity,
                    priority: ContextPriority::P2,
                    provenance: "store:scenario".to_owned(),
                    untrusted: false,
                    payload: json!({
                        "id": scenario.id,
                        "code": scenario.code,
                        "title": scenario.title,
                        "step_count": scenario.steps.len(),
                    }),
                });
            }
        }

        for (surf_id, access) in &persona.surface_access {
            let Some(surf) = self.surface(surf_id) else {
                continue;
            };
            let surf_entity = EntityId::from(surf.id.clone());
            if seen_ids.insert(surf_entity.clone()) {
                candidates.push(ContextItem {
                    id: surf_entity,
                    priority: ContextPriority::P2,
                    provenance: "store:surface".to_owned(),
                    untrusted: false,
                    payload: json!({
                        "id": surf.id,
                        "title": surf.title,
                        "access_level": access,
                    }),
                });
            }
        }
    }

    fn collect_decision_context(
        &self,
        decision: &routeloom_model::Decision,
        target_id: &EntityId,
        seen_ids: &mut BTreeSet<EntityId>,
        candidates: &mut Vec<ContextItem>,
    ) {
        let stale = self.stale_status(target_id);
        candidates.push(ContextItem {
            id: target_id.clone(),
            priority: ContextPriority::P1,
            provenance: "store:decision".to_owned(),
            untrusted: false,
            payload: json!({
                "decision": decision,
                "stale": stale,
            }),
        });
        seen_ids.insert(target_id.clone());

        let dep_entities: Vec<EntityId> = decision
            .depends_on
            .iter()
            .cloned()
            .map(EntityId::from)
            .collect();
        self.push_active_linked_decisions(
            dep_entities.iter(),
            ContextPriority::P1,
            seen_ids,
            candidates,
        );
        self.push_active_linked_decisions(
            decision.validated_refs.keys(),
            ContextPriority::P2,
            seen_ids,
            candidates,
        );
    }

    fn push_pending_proposals(
        &self,
        target_id: &EntityId,
        seen_ids: &mut BTreeSet<EntityId>,
        candidates: &mut Vec<ContextItem>,
    ) -> Result<(), GraphError> {
        for loaded in self.proposals().values() {
            let proposal = &loaded.proposal;
            if proposal.state != ProposalState::Pending {
                continue;
            }
            let matches_surface = proposal
                .target_ref
                .surface_id
                .as_ref()
                .is_some_and(|s| s.as_str() == target_id.as_str());
            let matches_decision = proposal
                .target_ref
                .decision_id
                .as_ref()
                .is_some_and(|d| d.as_str() == target_id.as_str());
            if !matches_surface && !matches_decision {
                continue;
            }
            let prop_entity = EntityId::from(proposal.id.clone());
            if seen_ids.insert(prop_entity.clone()) {
                candidates.push(ContextItem {
                    id: prop_entity,
                    priority: ContextPriority::P3,
                    provenance: format!("proposal:{}", proposal.author),
                    untrusted: true,
                    payload: serde_json::to_value(proposal)
                        .map_err(|err| GraphError::Serialization(err.to_string()))?,
                });
            }
        }
        Ok(())
    }

    fn push_active_linked_decisions<'a>(
        &self,
        refs: impl Iterator<Item = &'a EntityId>,
        priority: ContextPriority,
        seen_ids: &mut BTreeSet<EntityId>,
        candidates: &mut Vec<ContextItem>,
    ) {
        for ref_id in refs {
            let Some(dec) = self.find_decision_by_entity(ref_id) else {
                continue;
            };
            if dec.status != DecisionStatus::Active {
                continue;
            }
            if seen_ids.insert(ref_id.clone()) {
                let payload = json!({
                    "decision": dec,
                    "stale": self.stale_status(ref_id),
                });
                candidates.push(ContextItem {
                    id: ref_id.clone(),
                    priority,
                    provenance: "store:decision".to_owned(),
                    untrusted: false,
                    payload,
                });
            }
        }
    }
}
