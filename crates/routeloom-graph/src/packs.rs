use std::collections::BTreeSet;

use routeloom_model::{
    ContextItem, ContextPriority, DecisionStatus, EntityId, FocusedContextPack, MacroDecisionEntry,
    MacroIndexPack, MacroPersonaEntry, MacroScenarioEntry, MacroSurfaceEntry, Persona, ProposalId,
    ProposalState, Scenario, StaleStatus, SurfaceStatus,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::GraphError;
use crate::graph::{missing_states_for, ProductGraph};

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

impl ProductGraph {
    /// Builds the Level-1 ultra-light macro index pack (`ADR-0011`).
    ///
    /// Strictly excludes `superseded` and `deprecated` Decisions as well as `deprecated` Surfaces.
    #[must_use]
    pub fn build_macro_index_pack(&self) -> MacroIndexPack {
        let mut surfaces = Vec::new();
        for surface in self.surfaces().values() {
            if surface.status == SurfaceStatus::Deprecated {
                continue;
            }
            let entity_id = EntityId::from(surface.id.clone());
            surfaces.push(MacroSurfaceEntry {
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
            });
        }

        let mut active_decisions = Vec::new();
        for decision in self.decisions().values() {
            if decision.status != DecisionStatus::Active {
                continue;
            }
            let entity_id = EntityId::from(decision.id.clone());
            active_decisions.push(MacroDecisionEntry {
                id: decision.id.clone(),
                code: decision.code.clone(),
                title: decision.title.clone(),
                status: decision.status,
                stale: self.is_stale(&entity_id),
            });
        }

        let mut personas = Vec::new();
        for persona in self.personas().values() {
            personas.push(MacroPersonaEntry {
                id: persona.id.clone(),
                name: persona.name.clone(),
                role: persona.role.clone(),
                plan: persona.plan.clone(),
            });
        }

        let mut scenarios = Vec::new();
        for scenario in self.scenarios().values() {
            let entity_id = EntityId::from(scenario.id.clone());
            scenarios.push(MacroScenarioEntry {
                id: scenario.id.clone(),
                code: scenario.code.clone(),
                title: scenario.title.clone(),
                persona_id: scenario.persona_id.clone(),
                step_count: scenario.steps.len(),
                stale: self.is_stale(&entity_id),
            });
        }

        let stale_count = surfaces.iter().filter(|s| s.stale).count()
            + active_decisions.iter().filter(|d| d.stale).count()
            + personas
                .iter()
                .filter(|p| self.is_stale(&EntityId::from(p.id.clone())))
                .count()
            + scenarios.iter().filter(|s| s.stale).count();
        let missing_ref_count = self.missing_refs().len();

        let mut pack = MacroIndexPack {
            surfaces,
            active_decisions,
            personas,
            scenarios,
            stale_count,
            missing_ref_count,
            estimated_tokens: 0,
        };
        pack.estimated_tokens = serde_json::to_string(&pack).map_or(0, |s| estimate_tokens(&s));
        pack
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
            let payload = serde_json::to_value(scenario)
                .map_err(|err| GraphError::Serialization(err.to_string()))?;
            let estimated_tokens = estimate_json_tokens(&payload)?;
            return Ok(EntityPack {
                id: id.clone(),
                kind: "scenario",
                stale: self.stale_status(id),
                untrusted: false,
                payload,
                estimated_tokens,
            });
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

        for scenario in self.scenarios().values() {
            if !scenario.steps.iter().any(|s| s.surface_id == surface.id) {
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
