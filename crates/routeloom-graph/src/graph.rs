use std::collections::{BTreeMap, BTreeSet, VecDeque};

use petgraph::algo::tarjan_scc;
use petgraph::graph::NodeIndex;
use petgraph::stable_graph::StableDiGraph;
use petgraph::visit::EdgeRef;
use petgraph::Direction;
use routeloom_model::{
    BlastRadiusReport, BusinessRule, CanvasLayout, Decision, DecisionId, DecisionStatus,
    DesignContract, DiagnosticCode, DiagnosticItem, DiagnosticReport, DiagnosticSeverity,
    DomainObject, EdgeKind, EntityId, EntityStatusSummary, ImpactedNode, ObjectId, Persona,
    PersonaAccessLevel, PersonaId, ProposalId, ReadingPriority, RevHash, RuleId, RuleSeverity,
    Scenario, ScenarioId, StaleDetail, StaleReason, StaleStatus, StateCoverage, Surface, SurfaceId,
    SurfaceKind, SurfaceStateKey, SurfaceStatus, TrackerLinksFile, TrackerTicketStatus,
};
use routeloom_store::{CorruptFileError, LoadedProposal, RepoSnapshot};

use crate::error::GraphError;

/// Node kind stored in the in-memory `StableDiGraph`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphNode {
    Decision(DecisionId),
    Surface(SurfaceId),
    Persona(PersonaId),
    Scenario(ScenarioId),
    Rule(RuleId),
    Object(ObjectId),
    MissingRef(EntityId),
}

/// Directed edge kind distinguishing normative dependencies from topological UI links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphEdge {
    /// Normative dependency: source Decision depends on target Decision.
    DecisionDependsOn,
    /// Normative validation link: source entity validated against target entity's `rev_hash`.
    ValidatedRef,
    /// Normative replacement link: source Decision was superseded by target Decision.
    SupersededBy,
    /// Topological link between Surfaces (cycles are valid and never flagged as normative errors).
    SurfaceLink(EdgeKind),
    /// Visibility/access declaration from a Persona to a Surface.
    PersonaAccess,
    /// Usage Scenario references a Persona.
    ScenarioUsesPersona,
    /// Usage Scenario step visits a Surface.
    ScenarioVisitsSurface,
    /// `BusinessRule` enforces constraints on a `DomainObject`.
    RuleAppliesToObject,
    /// `BusinessRule` applies to a Surface.
    RuleAppliesToSurface,
    /// `DomainObject` declares RLS permissions for a Persona.
    ObjectRlsPersona,
}

impl GraphEdge {
    /// Returns `true` when this edge represents a normative constraint.
    #[must_use]
    pub const fn is_normative(self) -> bool {
        matches!(
            self,
            Self::DecisionDependsOn | Self::ValidatedRef | Self::SupersededBy
        )
    }
}

/// Filter scope accepted by `run_diagnostics` (mirrors MCP `read_diagnostics`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DiagnosticScope {
    #[default]
    All,
    Stale,
    MissingRefs,
    Ergonomics,
    Security,
}

/// In-memory semantic product graph built from a [`RepoSnapshot`].
///
/// Computed statuses (`StaleStatus`, `MissingRef`, cycles) never mutate disk files.
#[derive(Debug, Clone)]
pub struct ProductGraph {
    snapshot: RepoSnapshot,
    graph: StableDiGraph<GraphNode, GraphEdge>,
    indices: BTreeMap<EntityId, NodeIndex>,
    missing_refs: BTreeSet<EntityId>,
    stale_statuses: BTreeMap<EntityId, StaleStatus>,
}

impl ProductGraph {
    /// Builds the in-memory graph, materializes virtual `MissingRef` nodes,
    /// and computes every entity's [`StaleStatus`] strictly in RAM.
    #[must_use]
    pub fn from_snapshot(snapshot: RepoSnapshot) -> Self {
        let mut graph = StableDiGraph::new();
        let mut indices = BTreeMap::new();
        let mut missing_refs = BTreeSet::new();

        register_nodes(&snapshot, &mut graph, &mut indices);
        wire_decisions_and_surfaces(&snapshot, &mut graph, &mut indices, &mut missing_refs);
        wire_personas_and_scenarios(&snapshot, &mut graph, &mut indices, &mut missing_refs);
        wire_rules_and_objects(&snapshot, &mut graph, &mut indices, &mut missing_refs);

        let mut this = Self {
            snapshot,
            graph,
            indices,
            missing_refs,
            stale_statuses: BTreeMap::new(),
        };
        this.recompute_stale_statuses();
        this
    }

    fn recompute_stale_statuses(&mut self) {
        let mut statuses = BTreeMap::new();

        for decision in self.snapshot.decisions.values() {
            let entity_id = EntityId::from(decision.id.clone());
            statuses.insert(
                entity_id,
                self.compute_stale_for_refs(&decision.validated_refs),
            );
        }

        for surface in self.snapshot.surfaces.values() {
            let entity_id = EntityId::from(surface.id.clone());
            statuses.insert(
                entity_id,
                self.compute_stale_for_refs(&surface.validated_refs),
            );
        }

        for persona in self.snapshot.personas.values() {
            let entity_id = EntityId::from(persona.id.clone());
            statuses.insert(
                entity_id,
                self.compute_stale_for_refs(&persona.validated_refs),
            );
        }

        for scenario in self.snapshot.scenarios.values() {
            let entity_id = EntityId::from(scenario.id.clone());
            statuses.insert(
                entity_id,
                self.compute_stale_for_refs(&scenario.validated_refs),
            );
        }

        for rule in self.snapshot.rules.values() {
            let entity_id = EntityId::from(rule.id.clone());
            statuses.insert(entity_id, self.compute_stale_for_refs(&rule.validated_refs));
        }

        for object in self.snapshot.objects.values() {
            let entity_id = EntityId::from(object.id.clone());
            statuses.insert(
                entity_id,
                self.compute_stale_for_refs(&object.validated_refs),
            );
        }

        self.stale_statuses = statuses;
    }

    fn compute_stale_for_refs(&self, validated_refs: &BTreeMap<EntityId, RevHash>) -> StaleStatus {
        let reasons: Vec<StaleDetail> = validated_refs
            .iter()
            .filter_map(|(target_id, validated_rev)| {
                self.check_target_staleness(target_id, validated_rev)
            })
            .collect();

        if reasons.is_empty() {
            StaleStatus::Fresh
        } else {
            StaleStatus::Stale { reasons }
        }
    }

    fn check_target_staleness(
        &self,
        target_id: &EntityId,
        validated_rev: &RevHash,
    ) -> Option<StaleDetail> {
        if let Some(target_dec) = self.find_decision_by_entity(target_id) {
            return match target_dec.status {
                DecisionStatus::Superseded => Some(StaleDetail {
                    target_id: target_id.clone(),
                    reason: StaleReason::TargetSuperseded,
                    validated_rev: validated_rev.clone(),
                    current_rev: Some(target_dec.rev_hash.clone()),
                }),
                DecisionStatus::Deprecated => Some(StaleDetail {
                    target_id: target_id.clone(),
                    reason: StaleReason::TargetDeprecated,
                    validated_rev: validated_rev.clone(),
                    current_rev: Some(target_dec.rev_hash.clone()),
                }),
                DecisionStatus::Active if target_dec.rev_hash != *validated_rev => {
                    Some(StaleDetail {
                        target_id: target_id.clone(),
                        reason: StaleReason::HashMismatch,
                        validated_rev: validated_rev.clone(),
                        current_rev: Some(target_dec.rev_hash.clone()),
                    })
                }
                DecisionStatus::Active => None,
            };
        }

        if let Some(target_surf) = self.find_surface_by_entity(target_id) {
            if target_surf.status == SurfaceStatus::Deprecated {
                return Some(StaleDetail {
                    target_id: target_id.clone(),
                    reason: StaleReason::TargetDeprecated,
                    validated_rev: validated_rev.clone(),
                    current_rev: Some(target_surf.rev_hash.clone()),
                });
            }
            if target_surf.rev_hash != *validated_rev {
                return Some(StaleDetail {
                    target_id: target_id.clone(),
                    reason: StaleReason::HashMismatch,
                    validated_rev: validated_rev.clone(),
                    current_rev: Some(target_surf.rev_hash.clone()),
                });
            }
            return None;
        }

        let current_rev = self
            .find_persona_by_entity(target_id)
            .map(|p| &p.rev_hash)
            .or_else(|| self.find_scenario_by_entity(target_id).map(|s| &s.rev_hash))
            .or_else(|| self.find_rule_by_entity(target_id).map(|r| &r.rev_hash))
            .or_else(|| self.find_object_by_entity(target_id).map(|o| &o.rev_hash))?;

        (*current_rev != *validated_rev).then(|| StaleDetail {
            target_id: target_id.clone(),
            reason: StaleReason::HashMismatch,
            validated_rev: validated_rev.clone(),
            current_rev: Some(current_rev.clone()),
        })
    }

    /// Returns the underlying snapshot reference.
    #[must_use]
    pub const fn snapshot(&self) -> &RepoSnapshot {
        &self.snapshot
    }

    /// Returns a Decision by typed identifier.
    #[must_use]
    pub fn decision(&self, id: &DecisionId) -> Option<&Decision> {
        self.snapshot.decisions.get(id)
    }

    /// Returns a Surface by typed identifier.
    #[must_use]
    pub fn surface(&self, id: &SurfaceId) -> Option<&Surface> {
        self.snapshot.surfaces.get(id)
    }

    /// Returns a Persona by typed identifier.
    #[must_use]
    pub fn persona(&self, id: &PersonaId) -> Option<&Persona> {
        self.snapshot.personas.get(id)
    }

    /// Returns a Scenario by typed identifier.
    #[must_use]
    pub fn scenario(&self, id: &ScenarioId) -> Option<&Scenario> {
        self.snapshot.scenarios.get(id)
    }

    /// Returns a `BusinessRule` by typed identifier.
    #[must_use]
    pub fn rule(&self, id: &RuleId) -> Option<&BusinessRule> {
        self.snapshot.rules.get(id)
    }

    /// Returns a `DomainObject` by typed identifier.
    #[must_use]
    pub fn object(&self, id: &ObjectId) -> Option<&DomainObject> {
        self.snapshot.objects.get(id)
    }

    /// Returns all Decisions sorted deterministically by ID.
    #[must_use]
    pub const fn decisions(&self) -> &BTreeMap<DecisionId, Decision> {
        &self.snapshot.decisions
    }

    /// Returns all Surfaces sorted deterministically by ID.
    #[must_use]
    pub const fn surfaces(&self) -> &BTreeMap<SurfaceId, Surface> {
        &self.snapshot.surfaces
    }

    /// Returns all Personas sorted deterministically by ID.
    #[must_use]
    pub const fn personas(&self) -> &BTreeMap<PersonaId, Persona> {
        &self.snapshot.personas
    }

    /// Returns all Scenarios sorted deterministically by ID.
    #[must_use]
    pub const fn scenarios(&self) -> &BTreeMap<ScenarioId, Scenario> {
        &self.snapshot.scenarios
    }

    /// Returns all `BusinessRule` entries sorted deterministically by ID.
    #[must_use]
    pub const fn rules(&self) -> &BTreeMap<RuleId, BusinessRule> {
        &self.snapshot.rules
    }

    /// Returns all `DomainObject` entries sorted deterministically by ID.
    #[must_use]
    pub const fn objects(&self) -> &BTreeMap<ObjectId, DomainObject> {
        &self.snapshot.objects
    }

    /// Returns the extracted Design System contract, if present.
    #[must_use]
    pub const fn design(&self) -> Option<&DesignContract> {
        self.snapshot.design.as_ref()
    }

    /// Returns persisted external tracker traceability links.
    #[must_use]
    pub const fn tracker_links(&self) -> &TrackerLinksFile {
        &self.snapshot.tracker_links
    }

    /// Returns all loaded Proposals (local and staged).
    #[must_use]
    pub const fn proposals(&self) -> &BTreeMap<ProposalId, LoadedProposal> {
        &self.snapshot.proposals
    }

    /// Returns the persisted visual layout (excluded from `rev_hash`).
    #[must_use]
    pub const fn layout(&self) -> &CanvasLayout {
        &self.snapshot.layout
    }

    /// Returns non-fatal TOML parse errors gathered while loading the snapshot.
    #[must_use]
    pub fn parse_errors(&self) -> &[CorruptFileError] {
        &self.snapshot.parse_errors
    }

    /// Returns the set of dangling referenced IDs materialized as virtual `MissingRef` nodes.
    #[must_use]
    pub const fn missing_refs(&self) -> &BTreeSet<EntityId> {
        &self.missing_refs
    }

    /// Returns the computed in-memory [`StaleStatus`] for an entity.
    #[must_use]
    pub fn stale_status(&self, id: &EntityId) -> StaleStatus {
        self.stale_statuses
            .get(id)
            .cloned()
            .unwrap_or(StaleStatus::Fresh)
    }

    /// Returns `true` when the entity is currently computed as *À réconcilier*.
    #[must_use]
    pub fn is_stale(&self, id: &EntityId) -> bool {
        matches!(self.stale_statuses.get(id), Some(StaleStatus::Stale { .. }))
    }

    /// Returns deterministic status summaries for all loaded Decisions and Surfaces.
    #[must_use]
    pub fn entity_status_summaries(&self) -> Vec<EntityStatusSummary> {
        self.stale_statuses
            .iter()
            .map(|(id, stale)| EntityStatusSummary {
                id: id.clone(),
                stale: stale.clone(),
            })
            .collect()
    }

    /// Returns all normative cycles among Decisions (including self-loops).
    ///
    /// Topological cycles between Surfaces are explicitly excluded.
    #[must_use]
    pub fn find_decision_cycles(&self) -> Vec<Vec<DecisionId>> {
        let mut dec_graph: StableDiGraph<DecisionId, ()> = StableDiGraph::new();
        let mut dec_indices = BTreeMap::new();

        for id in self.snapshot.decisions.keys() {
            let idx = dec_graph.add_node(id.clone());
            dec_indices.insert(id.clone(), idx);
        }

        for decision in self.snapshot.decisions.values() {
            let src = dec_indices[&decision.id];
            for dep in &decision.depends_on {
                if let Some(&dst) = dec_indices.get(dep) {
                    dec_graph.add_edge(src, dst, ());
                }
            }
            if let Some(sup) = &decision.superseded_by {
                if let Some(&dst) = dec_indices.get(sup) {
                    dec_graph.add_edge(src, dst, ());
                }
            }
        }

        let mut cycles = Vec::new();
        for scc in tarjan_scc(&dec_graph) {
            if scc.len() > 1 {
                let mut cycle: Vec<DecisionId> =
                    scc.into_iter().map(|idx| dec_graph[idx].clone()).collect();
                cycle.sort();
                cycles.push(cycle);
            } else if let Some(&only) = scc.first() {
                if dec_graph.find_edge(only, only).is_some() {
                    cycles.push(vec![dec_graph[only].clone()]);
                }
            }
        }
        cycles.sort();
        cycles
    }

    /// Returns `true` if adding a normative dependency `from -> depends_on` would create a cycle.
    #[must_use]
    pub fn would_create_decision_cycle(&self, from: &DecisionId, depends_on: &DecisionId) -> bool {
        if from == depends_on {
            return true;
        }
        // A cycle exists iff `from` is already reachable from `depends_on` via normative edges.
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(depends_on.clone());
        visited.insert(depends_on.clone());

        while let Some(current) = queue.pop_front() {
            if &current == from {
                return true;
            }
            if let Some(dec) = self.snapshot.decisions.get(&current) {
                for next in &dec.depends_on {
                    if visited.insert(next.clone()) {
                        queue.push_back(next.clone());
                    }
                }
                if let Some(sup) = &dec.superseded_by {
                    if visited.insert(sup.clone()) {
                        queue.push_back(sup.clone());
                    }
                }
            }
        }
        false
    }

    /// Dry-run BFS over incoming normative edges (`DecisionDependsOn`, `ValidatedRef`)
    /// computing every entity impacted if `decision_id` is modified or superseded.
    pub fn simulate_blast_radius(
        &self,
        decision_id: &DecisionId,
    ) -> Result<BlastRadiusReport, GraphError> {
        let root_entity = EntityId::from(decision_id.clone());
        let Some(&root_idx) = self.indices.get(&root_entity) else {
            return Err(GraphError::DecisionNotFound(decision_id.clone()));
        };
        if !self.snapshot.decisions.contains_key(decision_id) {
            return Err(GraphError::DecisionNotFound(decision_id.clone()));
        }

        let mut depths: BTreeMap<EntityId, usize> = BTreeMap::new();
        let mut queue: VecDeque<(NodeIndex, usize)> = VecDeque::new();
        queue.push_back((root_idx, 0));

        while let Some((current_idx, depth)) = queue.pop_front() {
            for edge_ref in self.graph.edges_directed(current_idx, Direction::Incoming) {
                if !matches!(
                    edge_ref.weight(),
                    GraphEdge::DecisionDependsOn | GraphEdge::ValidatedRef
                ) {
                    continue;
                }
                let src_idx = edge_ref.source();
                let next_depth = depth + 1;
                let entity_id = match &self.graph[src_idx] {
                    GraphNode::Decision(id) => EntityId::from(id.clone()),
                    GraphNode::Surface(id) => EntityId::from(id.clone()),
                    GraphNode::Persona(id) => EntityId::from(id.clone()),
                    GraphNode::Scenario(id) => EntityId::from(id.clone()),
                    GraphNode::Rule(id) => EntityId::from(id.clone()),
                    GraphNode::Object(id) => EntityId::from(id.clone()),
                    GraphNode::MissingRef(_) => continue,
                };
                if entity_id == root_entity {
                    continue;
                }
                let should_visit = match depths.get(&entity_id) {
                    Some(&existing) => next_depth < existing,
                    None => true,
                };
                if should_visit {
                    depths.insert(entity_id, next_depth);
                    queue.push_back((src_idx, next_depth));
                }
            }
        }

        let mut impacted: Vec<ImpactedNode> = depths
            .into_iter()
            .map(|(id, depth)| {
                let title = self.entity_title(&id);
                ImpactedNode { id, title, depth }
            })
            .collect();
        impacted.sort_by(|a, b| a.depth.cmp(&b.depth).then_with(|| a.id.cmp(&b.id)));
        let total = impacted.len();

        Ok(BlastRadiusReport {
            decision_id: decision_id.clone(),
            impacted,
            total,
        })
    }

    /// Executes deterministic product diagnostics matching `routeloom check`.
    #[must_use]
    pub fn run_diagnostics(&self, scope: DiagnosticScope) -> DiagnosticReport {
        let mut items = Vec::new();
        let include_missing = matches!(scope, DiagnosticScope::All | DiagnosticScope::MissingRefs);
        let include_stale = matches!(scope, DiagnosticScope::All | DiagnosticScope::Stale);
        let include_ergonomics =
            matches!(scope, DiagnosticScope::All | DiagnosticScope::Ergonomics);
        let include_security = matches!(scope, DiagnosticScope::All | DiagnosticScope::Security);
        let include_structural = matches!(scope, DiagnosticScope::All);

        if include_missing {
            for missing_id in &self.missing_refs {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::MissingRef,
                    severity: DiagnosticSeverity::Error,
                    entity_id: Some(missing_id.clone()),
                    message: format!("Referenced entity `{missing_id}` does not exist"),
                });
            }
        }

        if include_structural {
            self.collect_structural_diagnostics(&mut items);
        }

        if include_stale {
            for (entity_id, status) in &self.stale_statuses {
                if let StaleStatus::Stale { reasons } = status {
                    items.push(DiagnosticItem {
                        code: DiagnosticCode::StaleElement,
                        severity: DiagnosticSeverity::Warning,
                        entity_id: Some(entity_id.clone()),
                        message: format!(
                            "Entity `{entity_id}` needs reconciliation ({} stale reference(s))",
                            reasons.len()
                        ),
                    });
                }
            }
        }

        if include_ergonomics {
            self.collect_ergonomics_diagnostics(&mut items);
        }

        if include_security {
            self.collect_security_diagnostics(&mut items);
        }

        let error_count = items
            .iter()
            .filter(|i| i.severity == DiagnosticSeverity::Error)
            .count();
        let warning_count = items
            .iter()
            .filter(|i| i.severity == DiagnosticSeverity::Warning)
            .count();

        DiagnosticReport {
            items,
            error_count,
            warning_count,
        }
    }

    fn collect_structural_diagnostics(&self, items: &mut Vec<DiagnosticItem>) {
        for cycle in self.find_decision_cycles() {
            let joined = cycle
                .iter()
                .map(DecisionId::as_str)
                .collect::<Vec<_>>()
                .join(" -> ");
            items.push(DiagnosticItem {
                code: DiagnosticCode::DecisionCycle,
                severity: DiagnosticSeverity::Error,
                entity_id: cycle.first().cloned().map(EntityId::from),
                message: format!("Normative decision cycle detected: {joined}"),
            });
        }

        let mut by_code: BTreeMap<&str, Vec<&DecisionId>> = BTreeMap::new();
        for dec in self.snapshot.decisions.values() {
            if dec.status == DecisionStatus::Active {
                by_code.entry(dec.code.as_str()).or_default().push(&dec.id);
            }
        }
        for (code, ids) in by_code {
            if ids.len() > 1 {
                let first = EntityId::from(ids[0].clone());
                items.push(DiagnosticItem {
                    code: DiagnosticCode::DuplicateCode,
                    severity: DiagnosticSeverity::Error,
                    entity_id: Some(first),
                    message: format!(
                        "Active decision code `{code}` is duplicated across {} decisions",
                        ids.len()
                    ),
                });
            }
        }

        let mut scen_by_code: BTreeMap<&str, Vec<&ScenarioId>> = BTreeMap::new();
        for scen in self.snapshot.scenarios.values() {
            scen_by_code
                .entry(scen.code.as_str())
                .or_default()
                .push(&scen.id);
        }
        for (code, ids) in scen_by_code {
            if ids.len() > 1 {
                let first = EntityId::from(ids[0].clone());
                items.push(DiagnosticItem {
                    code: DiagnosticCode::DuplicateCode,
                    severity: DiagnosticSeverity::Error,
                    entity_id: Some(first),
                    message: format!(
                        "Scenario code `{code}` is duplicated across {} scenarios",
                        ids.len()
                    ),
                });
            }
        }

        let mut rule_by_code: BTreeMap<&str, Vec<&RuleId>> = BTreeMap::new();
        for rule in self.snapshot.rules.values() {
            rule_by_code
                .entry(rule.code.as_str())
                .or_default()
                .push(&rule.id);
        }
        for (code, ids) in rule_by_code {
            if ids.len() > 1 {
                let first = EntityId::from(ids[0].clone());
                items.push(DiagnosticItem {
                    code: DiagnosticCode::DuplicateCode,
                    severity: DiagnosticSeverity::Error,
                    entity_id: Some(first),
                    message: format!(
                        "Business rule code `{code}` is duplicated across {} rules",
                        ids.len()
                    ),
                });
            }
        }
    }

    fn collect_security_diagnostics(&self, items: &mut Vec<DiagnosticItem>) {
        self.collect_rls_ui_asymmetries(items);

        for object in self.snapshot.objects.values() {
            if object.rls_enabled == Some(false) {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::ObjectMissingRls,
                    severity: DiagnosticSeverity::Warning,
                    entity_id: Some(EntityId::from(object.id.clone())),
                    message: format!(
                        "Domain object `{}` has SQL Row-Level Security explicitly disabled",
                        object.name
                    ),
                });
            } else if !self.snapshot.personas.is_empty() && object.rls_matrix.is_empty() {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::ObjectMissingRls,
                    severity: DiagnosticSeverity::Warning,
                    entity_id: Some(EntityId::from(object.id.clone())),
                    message: format!(
                        "Domain object `{}` defines no RLS permissions while {} persona(s) exist",
                        object.name,
                        self.snapshot.personas.len()
                    ),
                });
            }

            for ep in &object.endpoint_audits {
                if ep.auth_guard.is_some()
                    || ep.is_public_webhook
                    || is_public_convention_api_path(&ep.path)
                {
                    continue;
                }
                let is_mutating = matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE");
                let severity = if ep.uses_admin_client || is_mutating {
                    DiagnosticSeverity::Warning
                } else {
                    DiagnosticSeverity::Info
                };
                let admin_note = if ep.uses_admin_client {
                    " (uses privileged service_role/admin client)"
                } else {
                    ""
                };
                items.push(DiagnosticItem {
                    code: DiagnosticCode::ApiEndpointUnauthenticated,
                    severity,
                    entity_id: Some(EntityId::from(object.id.clone())),
                    message: format!(
                        "API endpoint `{} {}` on `{}` has no detected auth guard{admin_note}",
                        ep.method, ep.path, object.name
                    ),
                });
            }
        }

        for rule in self.snapshot.rules.values() {
            if rule.object_id.is_none() && rule.surface_ids.is_empty() {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::RuleUnbound,
                    severity: DiagnosticSeverity::Info,
                    entity_id: Some(EntityId::from(rule.id.clone())),
                    message: format!(
                        "Business rule `{}` ({}) is unbound (no DomainObject and no Surface)",
                        rule.code, rule.title
                    ),
                });
            }
        }

        for link in &self.snapshot.tracker_links.links {
            if matches!(
                link.status,
                TrackerTicketStatus::InProgress | TrackerTicketStatus::Done
            ) && self.is_stale(&link.entity_id)
            {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::StaleTrackerTicket,
                    severity: DiagnosticSeverity::Warning,
                    entity_id: Some(link.entity_id.clone()),
                    message: format!(
                        "Tracker ticket `{}` ({}) points to stale entity `{}`",
                        link.ticket_key, link.title, link.entity_id
                    ),
                });
            }
        }
    }

    fn collect_rls_ui_asymmetries(&self, items: &mut Vec<DiagnosticItem>) {
        let mut seen_pairs: BTreeSet<(SurfaceId, ObjectId, PersonaId)> = BTreeSet::new();

        for rule in self.snapshot.rules.values() {
            let Some(object_id) = &rule.object_id else {
                continue;
            };
            let Some(object) = self.object(object_id) else {
                continue;
            };
            if object.rls_matrix.is_empty() {
                continue;
            }

            let context_label = format!("via {}", rule.code);
            for surface_id in &rule.surface_ids {
                let Some(surface) = self.surface(surface_id) else {
                    continue;
                };
                if surface.status == SurfaceStatus::Deprecated {
                    continue;
                }
                self.push_rls_ui_asymmetries_for(
                    surface,
                    object,
                    &context_label,
                    &mut seen_pairs,
                    items,
                );
            }
        }

        for surface in self.snapshot.surfaces.values() {
            if surface.status == SurfaceStatus::Deprecated {
                continue;
            }
            for object_id in &surface.object_refs {
                let Some(object) = self.object(object_id) else {
                    continue;
                };
                if object.rls_matrix.is_empty() {
                    continue;
                }
                self.push_rls_ui_asymmetries_for(
                    surface,
                    object,
                    "via direct object_refs",
                    &mut seen_pairs,
                    items,
                );
            }
        }
    }

    fn push_rls_ui_asymmetries_for(
        &self,
        surface: &Surface,
        object: &DomainObject,
        context_label: &str,
        seen_pairs: &mut BTreeSet<(SurfaceId, ObjectId, PersonaId)>,
        items: &mut Vec<DiagnosticItem>,
    ) {
        for persona in self.snapshot.personas.values() {
            if !seen_pairs.insert((surface.id.clone(), object.id.clone(), persona.id.clone())) {
                continue;
            }
            let explicit_ui = persona.surface_access.get(&surface.id);
            let rls = object
                .rls_matrix
                .get(&persona.id)
                .copied()
                .unwrap_or_default();

            let (allowed_no_rls, blocked_with_mutate) = match explicit_ui {
                Some(&PersonaAccessLevel::Allowed) => (!rls.has_any(), false),
                Some(&PersonaAccessLevel::Blocked) => (false, rls.can_mutate_existing()),
                Some(_) => (false, false),
                None if context_label == "via direct object_refs" => (
                    object.rls_matrix.contains_key(&persona.id) && !rls.has_any(),
                    false,
                ),
                None => (
                    persona.access_for(&surface.id) == PersonaAccessLevel::Allowed
                        && !rls.has_any(),
                    false,
                ),
            };

            if allowed_no_rls {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::RlsUiAsymmetry,
                    severity: DiagnosticSeverity::Warning,
                    entity_id: Some(EntityId::from(surface.id.clone())),
                    message: format!(
                        "RLS/UI asymmetry on `{}` {context_label}: persona `{}` is allowed in UI but has no RLS rights on `{}`",
                        surface.title, persona.name, object.name
                    ),
                });
            } else if blocked_with_mutate {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::RlsUiAsymmetry,
                    severity: DiagnosticSeverity::Warning,
                    entity_id: Some(EntityId::from(surface.id.clone())),
                    message: format!(
                        "RLS/UI asymmetry on `{}` {context_label}: persona `{}` is blocked in UI but holds update/delete RLS rights on `{}`",
                        surface.title, persona.name, object.name
                    ),
                });
            }
        }
    }

    fn collect_ergonomics_diagnostics(&self, items: &mut Vec<DiagnosticItem>) {
        let mut incoming_surfaces: BTreeSet<&SurfaceId> = BTreeSet::new();
        for surface in self.snapshot.surfaces.values() {
            if surface.status == SurfaceStatus::Deprecated {
                continue;
            }
            for edge in &surface.edges {
                incoming_surfaces.insert(&edge.target_id);
            }
        }

        let active_surface_count = self
            .snapshot
            .surfaces
            .values()
            .filter(|s| s.status != SurfaceStatus::Deprecated)
            .count();

        for surface in self.snapshot.surfaces.values() {
            if surface.status == SurfaceStatus::Deprecated {
                continue;
            }
            let entity_id = EntityId::from(surface.id.clone());
            let is_sandbox = surface.status == SurfaceStatus::Sandbox;
            let non_blocking_sev = if is_sandbox {
                DiagnosticSeverity::Info
            } else {
                DiagnosticSeverity::Warning
            };

            if active_surface_count > 1 {
                if surface.edges.is_empty()
                    && incoming_surfaces.contains(&surface.id)
                    && surface.kind != SurfaceKind::OffApp
                {
                    items.push(DiagnosticItem {
                        code: DiagnosticCode::DeadEndSurface,
                        severity: non_blocking_sev,
                        entity_id: Some(entity_id.clone()),
                        message: format!("Surface `{}` has no outgoing links", surface.title),
                    });
                }
                if surface.edges.is_empty()
                    && !incoming_surfaces.contains(&surface.id)
                    && !surface.external_entry
                    && surface.kind != SurfaceKind::OffApp
                {
                    items.push(DiagnosticItem {
                        code: DiagnosticCode::OrphanSurface,
                        severity: non_blocking_sev,
                        entity_id: Some(entity_id.clone()),
                        message: format!(
                            "Surface `{}` is isolated (no incoming or outgoing links)",
                            surface.title
                        ),
                    });
                }
            }

            let missing = missing_states_for(surface);
            if !missing.is_empty() {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::MissingState,
                    severity: DiagnosticSeverity::Info,
                    entity_id: Some(entity_id.clone()),
                    message: format!(
                        "Surface `{}` has {} missing state(s)",
                        surface.title,
                        missing.len()
                    ),
                });
            }

            self.collect_surface_wireframe_diagnostics(surface, &entity_id, items);
        }

        for object in self.snapshot.objects.values() {
            self.collect_lifecycle_diagnostics(object, items);
        }

        self.collect_scenario_ergonomics_diagnostics(items);

        if !self.snapshot.scenarios.is_empty() {
            let covered_surfaces = self.e2e_covered_surface_ids();
            for surface in self.snapshot.surfaces.values() {
                if !is_e2e_target_surface(surface) || covered_surfaces.contains(&surface.id) {
                    continue;
                }
                items.push(DiagnosticItem {
                    code: DiagnosticCode::SurfaceWithoutE2e,
                    severity: DiagnosticSeverity::Info,
                    entity_id: Some(EntityId::from(surface.id.clone())),
                    message: format!(
                        "Interactive surface `{}` is not covered by any E2E scenario",
                        surface.title
                    ),
                });
            }
        }
    }

    fn collect_surface_wireframe_diagnostics(
        &self,
        surface: &Surface,
        entity_id: &EntityId,
        items: &mut Vec<DiagnosticItem>,
    ) {
        let active_blocks = surface
            .wireframe
            .as_ref()
            .filter(|wf| !wf.blocks.is_empty())
            .map(|wf| wf.blocks.as_slice());

        let Some(blocks) = active_blocks else {
            if surface.object_refs.len() > 20 {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::SurfaceCognitiveOverload,
                    severity: DiagnosticSeverity::Info,
                    entity_id: Some(entity_id.clone()),
                    message: format!(
                        "Surface `{}` links {} objects without a structured wireframe",
                        surface.title,
                        surface.object_refs.len()
                    ),
                });
            }
            return;
        };

        let p1_blocks = blocks
            .iter()
            .filter(|b| b.priority == ReadingPriority::P1)
            .count();
        let primary_ctas = blocks
            .iter()
            .filter(|b| b.block_type == "primary_action")
            .count();
        if p1_blocks > 3 || primary_ctas > 1 {
            items.push(DiagnosticItem {
                code: DiagnosticCode::SurfaceCognitiveOverload,
                severity: DiagnosticSeverity::Warning,
                entity_id: Some(entity_id.clone()),
                message: format!(
                    "Surface `{}` wireframe exceeds P1 budget ({p1_blocks} P1 block(s), {primary_ctas} primary CTA(s))",
                    surface.title
                ),
            });
        }

        let represented_refs: BTreeSet<&EntityId> =
            blocks.iter().flat_map(|b| b.graph_refs.iter()).collect();
        let linked_rules: Vec<&BusinessRule> = self
            .snapshot
            .rules
            .values()
            .filter(|r| r.surface_ids.contains(&surface.id))
            .collect();

        for rule in &linked_rules {
            if rule.severity == RuleSeverity::Must
                && !represented_refs.contains(&EntityId::from(rule.id.clone()))
            {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::WireframeUnrepresentedRule,
                    severity: DiagnosticSeverity::Warning,
                    entity_id: Some(entity_id.clone()),
                    message: format!(
                        "MUST rule `{}` ({}) is not represented in `{}` wireframe blocks",
                        rule.code, rule.title, surface.title
                    ),
                });
            }
        }

        let has_domain_links = !surface.object_refs.is_empty() || !linked_rules.is_empty();
        if has_domain_links {
            for block in blocks {
                if block.graph_refs.is_empty() && block.target_surface_id.is_none() {
                    items.push(DiagnosticItem {
                        code: DiagnosticCode::WireframeOrphanBlock,
                        severity: DiagnosticSeverity::Info,
                        entity_id: Some(entity_id.clone()),
                        message: format!(
                            "Wireframe block `{}` on `{}` has no graph_refs or target_surface_id",
                            block.label, surface.title
                        ),
                    });
                }
            }
        }
    }

    pub(crate) fn collect_scenario_ergonomics_diagnostics(&self, items: &mut Vec<DiagnosticItem>) {
        for scenario in self.snapshot.scenarios.values() {
            items.extend(self.diagnostics_for_scenario(scenario));
        }
    }

    /// Runs the `petgraph` ergonomics linter rules for a single usage Scenario.
    #[must_use]
    pub fn diagnostics_for_scenario(&self, scenario: &Scenario) -> Vec<DiagnosticItem> {
        let mut items = Vec::new();
        let scen_entity = EntityId::from(scenario.id.clone());

        if scenario.steps.is_empty() {
            items.push(DiagnosticItem {
                code: DiagnosticCode::ScenarioEmpty,
                severity: DiagnosticSeverity::Info,
                entity_id: Some(scen_entity),
                message: format!(
                    "Scenario `{}` ({}) has no steps yet",
                    scenario.code, scenario.title
                ),
            });
            return items;
        }

        let persona = scenario.persona_id.as_ref().and_then(|id| self.persona(id));

        for (idx, step) in scenario.steps.iter().enumerate() {
            let step_num = idx + 1;
            let surface = self.surface(&step.surface_id);

            if let Some(p) = persona {
                if p.access_for(&step.surface_id) == PersonaAccessLevel::Blocked
                    && step.state != SurfaceStateKey::Unauthorized
                {
                    let surf_label = surface.map_or(step.surface_id.as_str(), |s| s.title.as_str());
                    items.push(DiagnosticItem {
                        code: DiagnosticCode::ScenarioBlockedStep,
                        severity: DiagnosticSeverity::Warning,
                        entity_id: Some(scen_entity.clone()),
                        message: format!(
                            "{} étape {step_num}: Surface `{surf_label}` bloquée pour le persona `{}` (état `{}` au lieu de `unauthorized`)",
                            scenario.code,
                            p.name,
                            state_key_label(step.state)
                        ),
                    });
                }
            }

            if let Some(surf) = surface {
                if state_coverage(surf, step.state) == StateCoverage::Missing {
                    items.push(DiagnosticItem {
                        code: DiagnosticCode::ScenarioMissingStepState,
                        severity: DiagnosticSeverity::Warning,
                        entity_id: Some(scen_entity.clone()),
                        message: format!(
                            "{} étape {step_num}: état `{}` manquant sur la Surface `{}`",
                            scenario.code,
                            state_key_label(step.state),
                            surf.title
                        ),
                    });
                }
            }

            if idx > 0 {
                let prev = &scenario.steps[idx - 1];
                if prev.surface_id != step.surface_id {
                    if let (Some(prev_surf), Some(next_surf)) =
                        (self.surface(&prev.surface_id), surface)
                    {
                        if !self.has_surface_link(&prev.surface_id, &step.surface_id) {
                            let is_auth_redirect = is_auth_surface(prev_surf);
                            let is_auto_e2e = scenario.code.starts_with("E2E-");
                            let (severity, suffix) = if is_auth_redirect {
                                (
                                    DiagnosticSeverity::Info,
                                    " (probable redirection serveur post-auth)",
                                )
                            } else if is_auto_e2e {
                                (DiagnosticSeverity::Info, " (navigation directe E2E)")
                            } else {
                                (DiagnosticSeverity::Warning, "")
                            };
                            items.push(DiagnosticItem {
                                code: DiagnosticCode::ScenarioBrokenTransition,
                                severity,
                                entity_id: Some(scen_entity.clone()),
                                message: format!(
                                    "{} étapes {idx}→{step_num}: aucun lien déclaré de `{}` vers `{}`{suffix}",
                                    scenario.code, prev_surf.title, next_surf.title
                                ),
                            });
                        }
                    }
                }
            }
        }

        items
    }

    /// Returns `true` when `self.graph` contains a directed `SurfaceLink` from `from` to `to`.
    #[must_use]
    pub fn has_surface_link(&self, from: &SurfaceId, to: &SurfaceId) -> bool {
        let from_entity = EntityId::from(from.clone());
        let to_entity = EntityId::from(to.clone());
        let (Some(&from_idx), Some(&to_idx)) =
            (self.indices.get(&from_entity), self.indices.get(&to_entity))
        else {
            return false;
        };
        self.graph
            .edges_directed(from_idx, Direction::Outgoing)
            .any(|edge_ref| {
                edge_ref.target() == to_idx
                    && matches!(edge_ref.weight(), GraphEdge::SurfaceLink(_))
            })
    }

    pub(crate) fn find_persona_by_entity(&self, id: &EntityId) -> Option<&Persona> {
        id.as_str()
            .parse::<PersonaId>()
            .ok()
            .and_then(|pers_id| self.snapshot.personas.get(&pers_id))
    }

    pub(crate) fn find_scenario_by_entity(&self, id: &EntityId) -> Option<&Scenario> {
        id.as_str()
            .parse::<ScenarioId>()
            .ok()
            .and_then(|scen_id| self.snapshot.scenarios.get(&scen_id))
    }

    pub(crate) fn find_decision_by_entity(&self, id: &EntityId) -> Option<&Decision> {
        id.as_str()
            .parse::<DecisionId>()
            .ok()
            .and_then(|dec_id| self.snapshot.decisions.get(&dec_id))
    }

    pub(crate) fn find_surface_by_entity(&self, id: &EntityId) -> Option<&Surface> {
        id.as_str()
            .parse::<SurfaceId>()
            .ok()
            .and_then(|surf_id| self.snapshot.surfaces.get(&surf_id))
    }

    /// Resolves a [`BusinessRule`] from a generic [`EntityId`] if the prefix matches `rm_`.
    #[must_use]
    pub fn find_rule_by_entity(&self, id: &EntityId) -> Option<&BusinessRule> {
        id.as_str()
            .parse::<RuleId>()
            .ok()
            .and_then(|rule_id| self.snapshot.rules.get(&rule_id))
    }

    /// Resolves a [`DomainObject`] from a generic [`EntityId`] if the prefix matches `obj_`.
    #[must_use]
    pub fn find_object_by_entity(&self, id: &EntityId) -> Option<&DomainObject> {
        id.as_str()
            .parse::<ObjectId>()
            .ok()
            .and_then(|obj_id| self.snapshot.objects.get(&obj_id))
    }

    pub(crate) fn entity_title(&self, id: &EntityId) -> String {
        if let Some(dec) = self.find_decision_by_entity(id) {
            return dec.title.clone();
        }
        if let Some(surf) = self.find_surface_by_entity(id) {
            return surf.title.clone();
        }
        if let Some(pers) = self.find_persona_by_entity(id) {
            return pers.name.clone();
        }
        if let Some(scen) = self.find_scenario_by_entity(id) {
            return format!("{} — {}", scen.code, scen.title);
        }
        if let Some(rule) = self.find_rule_by_entity(id) {
            return format!("{} — {}", rule.code, rule.title);
        }
        if let Some(obj) = self.find_object_by_entity(id) {
            return obj.name.clone();
        }
        id.to_string()
    }

    pub(crate) fn neighboring_surfaces(&self, surf_id: &SurfaceId) -> BTreeSet<SurfaceId> {
        let entity_id = EntityId::from(surf_id.clone());
        let mut neighbors = BTreeSet::new();
        let Some(&idx) = self.indices.get(&entity_id) else {
            return neighbors;
        };

        for edge_ref in self.graph.edges_directed(idx, Direction::Outgoing) {
            if matches!(edge_ref.weight(), GraphEdge::SurfaceLink(_)) {
                if let GraphNode::Surface(id) = &self.graph[edge_ref.target()] {
                    if id != surf_id {
                        neighbors.insert(id.clone());
                    }
                }
            }
        }
        for edge_ref in self.graph.edges_directed(idx, Direction::Incoming) {
            if matches!(edge_ref.weight(), GraphEdge::SurfaceLink(_)) {
                if let GraphNode::Surface(id) = &self.graph[edge_ref.source()] {
                    if id != surf_id {
                        neighbors.insert(id.clone());
                    }
                }
            }
        }
        neighbors
    }
}

fn register_nodes(
    snapshot: &RepoSnapshot,
    graph: &mut StableDiGraph<GraphNode, GraphEdge>,
    indices: &mut BTreeMap<EntityId, NodeIndex>,
) {
    for id in snapshot.decisions.keys() {
        let idx = graph.add_node(GraphNode::Decision(id.clone()));
        indices.insert(EntityId::from(id.clone()), idx);
    }
    for id in snapshot.surfaces.keys() {
        let idx = graph.add_node(GraphNode::Surface(id.clone()));
        indices.insert(EntityId::from(id.clone()), idx);
    }
    for id in snapshot.personas.keys() {
        let idx = graph.add_node(GraphNode::Persona(id.clone()));
        indices.insert(EntityId::from(id.clone()), idx);
    }
    for id in snapshot.scenarios.keys() {
        let idx = graph.add_node(GraphNode::Scenario(id.clone()));
        indices.insert(EntityId::from(id.clone()), idx);
    }
    for id in snapshot.rules.keys() {
        let idx = graph.add_node(GraphNode::Rule(id.clone()));
        indices.insert(EntityId::from(id.clone()), idx);
    }
    for id in snapshot.objects.keys() {
        let idx = graph.add_node(GraphNode::Object(id.clone()));
        indices.insert(EntityId::from(id.clone()), idx);
    }
}

fn wire_decisions_and_surfaces(
    snapshot: &RepoSnapshot,
    graph: &mut StableDiGraph<GraphNode, GraphEdge>,
    indices: &mut BTreeMap<EntityId, NodeIndex>,
    missing_refs: &mut BTreeSet<EntityId>,
) {
    for decision in snapshot.decisions.values() {
        let src_idx = indices[&EntityId::from(decision.id.clone())];

        for dep in &decision.depends_on {
            let target_entity = EntityId::from(dep.clone());
            let dst_idx = ensure_node_target(graph, indices, missing_refs, &target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::DecisionDependsOn);
        }
        if let Some(superseded_by) = &decision.superseded_by {
            let target_entity = EntityId::from(superseded_by.clone());
            let dst_idx = ensure_node_target(graph, indices, missing_refs, &target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::SupersededBy);
        }
        for target_entity in decision.validated_refs.keys() {
            let dst_idx = ensure_node_target(graph, indices, missing_refs, target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::ValidatedRef);
        }
    }

    for surface in snapshot.surfaces.values() {
        let src_idx = indices[&EntityId::from(surface.id.clone())];

        for edge in &surface.edges {
            let target_entity = EntityId::from(edge.target_id.clone());
            let dst_idx = ensure_node_target(graph, indices, missing_refs, &target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::SurfaceLink(edge.kind));
        }
        for target_entity in surface.validated_refs.keys() {
            let dst_idx = ensure_node_target(graph, indices, missing_refs, target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::ValidatedRef);
        }
    }
}

fn wire_rules_and_objects(
    snapshot: &RepoSnapshot,
    graph: &mut StableDiGraph<GraphNode, GraphEdge>,
    indices: &mut BTreeMap<EntityId, NodeIndex>,
    missing_refs: &mut BTreeSet<EntityId>,
) {
    for rule in snapshot.rules.values() {
        let src_idx = indices[&EntityId::from(rule.id.clone())];

        if let Some(object_id) = &rule.object_id {
            let target_entity = EntityId::from(object_id.clone());
            let dst_idx = ensure_node_target(graph, indices, missing_refs, &target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::RuleAppliesToObject);
        }
        for surface_id in &rule.surface_ids {
            let target_entity = EntityId::from(surface_id.clone());
            let dst_idx = ensure_node_target(graph, indices, missing_refs, &target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::RuleAppliesToSurface);
        }
        for target_entity in rule.validated_refs.keys() {
            let dst_idx = ensure_node_target(graph, indices, missing_refs, target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::ValidatedRef);
        }
    }

    for object in snapshot.objects.values() {
        let src_idx = indices[&EntityId::from(object.id.clone())];

        for persona_id in object.rls_matrix.keys() {
            let target_entity = EntityId::from(persona_id.clone());
            let dst_idx = ensure_node_target(graph, indices, missing_refs, &target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::ObjectRlsPersona);
        }
        for target_entity in object.validated_refs.keys() {
            let dst_idx = ensure_node_target(graph, indices, missing_refs, target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::ValidatedRef);
        }
    }
}

fn ensure_node_target(
    graph: &mut StableDiGraph<GraphNode, GraphEdge>,
    indices: &mut BTreeMap<EntityId, NodeIndex>,
    missing_refs: &mut BTreeSet<EntityId>,
    target: &EntityId,
) -> NodeIndex {
    if let Some(&idx) = indices.get(target) {
        idx
    } else {
        missing_refs.insert(target.clone());
        let idx = graph.add_node(GraphNode::MissingRef(target.clone()));
        indices.insert(target.clone(), idx);
        idx
    }
}

fn wire_personas_and_scenarios(
    snapshot: &RepoSnapshot,
    graph: &mut StableDiGraph<GraphNode, GraphEdge>,
    indices: &mut BTreeMap<EntityId, NodeIndex>,
    missing_refs: &mut BTreeSet<EntityId>,
) {
    for persona in snapshot.personas.values() {
        let src_entity = EntityId::from(persona.id.clone());
        let src_idx = indices[&src_entity];

        for surf_id in persona.surface_access.keys() {
            let target_entity = EntityId::from(surf_id.clone());
            let dst_idx = ensure_node_target(graph, indices, missing_refs, &target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::PersonaAccess);
        }

        for target_entity in persona.validated_refs.keys() {
            let dst_idx = ensure_node_target(graph, indices, missing_refs, target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::ValidatedRef);
        }
    }

    for scenario in snapshot.scenarios.values() {
        let src_entity = EntityId::from(scenario.id.clone());
        let src_idx = indices[&src_entity];

        if let Some(persona_id) = &scenario.persona_id {
            let target_entity = EntityId::from(persona_id.clone());
            let dst_idx = ensure_node_target(graph, indices, missing_refs, &target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::ScenarioUsesPersona);
        }

        for step in &scenario.steps {
            let target_entity = EntityId::from(step.surface_id.clone());
            let dst_idx = ensure_node_target(graph, indices, missing_refs, &target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::ScenarioVisitsSurface);
        }

        for target_entity in scenario.validated_refs.keys() {
            let dst_idx = ensure_node_target(graph, indices, missing_refs, target_entity);
            graph.add_edge(src_idx, dst_idx, GraphEdge::ValidatedRef);
        }
    }
}

/// Returns the coverage level for a specific [`SurfaceStateKey`] on `surface`.
#[must_use]
pub const fn state_coverage(surface: &Surface, key: SurfaceStateKey) -> StateCoverage {
    match key {
        SurfaceStateKey::Normal => surface.states.normal,
        SurfaceStateKey::Empty => surface.states.empty,
        SurfaceStateKey::Loading => surface.states.loading,
        SurfaceStateKey::Error => surface.states.error,
        SurfaceStateKey::Unauthorized => surface.states.unauthorized,
    }
}

const fn state_key_label(key: SurfaceStateKey) -> &'static str {
    match key {
        SurfaceStateKey::Normal => "normal",
        SurfaceStateKey::Empty => "empty",
        SurfaceStateKey::Loading => "loading",
        SurfaceStateKey::Error => "error",
        SurfaceStateKey::Unauthorized => "unauthorized",
    }
}

/// Lists every UI state currently marked as [`StateCoverage::Missing`] on `surface`.
#[must_use]
pub fn missing_states_for(surface: &Surface) -> Vec<SurfaceStateKey> {
    if surface.kind == SurfaceKind::OffApp {
        return Vec::new();
    }
    let mut missing = Vec::new();
    for (key, cov) in [
        (SurfaceStateKey::Normal, surface.states.normal),
        (SurfaceStateKey::Empty, surface.states.empty),
        (SurfaceStateKey::Loading, surface.states.loading),
        (SurfaceStateKey::Error, surface.states.error),
        (SurfaceStateKey::Unauthorized, surface.states.unauthorized),
    ] {
        if cov == StateCoverage::Missing {
            missing.push(key);
        }
    }
    missing
}

const PUBLIC_API_PREFIXES: &[&str] = &[
    "/api/health",
    "/api/status",
    "/api/auth",
    "/api/login",
    "/api/logout",
    "/api/public",
    "/api/webhook",
    "/api/og",
];

/// Returns `true` when an API route path is intentionally public by convention.
#[must_use]
pub fn is_public_convention_api_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    PUBLIC_API_PREFIXES
        .iter()
        .any(|prefix| lower == *prefix || lower.starts_with(&format!("{prefix}/")))
}

/// Returns `true` when a surface represents an authentication entry/callback screen.
#[must_use]
pub fn is_auth_surface(surface: &Surface) -> bool {
    if surface
        .zone
        .as_deref()
        .is_some_and(|z| z.eq_ignore_ascii_case("auth"))
    {
        return true;
    }
    let Some(route) = surface
        .code_binding
        .as_ref()
        .map(|b| b.route_pattern.to_ascii_lowercase())
    else {
        return false;
    };
    ["/login", "/signin", "/signup", "/register", "/callback"]
        .iter()
        .any(|suffix| route.ends_with(suffix))
}

/// Returns `true` when a surface is an interactive app page that should be covered by E2E tests.
#[must_use]
pub fn is_e2e_target_surface(surface: &Surface) -> bool {
    if matches!(
        surface.status,
        SurfaceStatus::Deprecated | SurfaceStatus::Ghost | SurfaceStatus::Sandbox
    ) || surface.kind != SurfaceKind::Page
    {
        return false;
    }
    let zone = surface.zone.as_deref().unwrap_or("").to_ascii_lowercase();
    !(zone == "site"
        || zone == "public"
        || zone.starts_with("public/")
        || zone == "auth"
        || zone == "accueil"
        || zone.starts_with("off-app/"))
}

impl ProductGraph {
    fn collect_lifecycle_diagnostics(
        &self,
        object: &DomainObject,
        items: &mut Vec<DiagnosticItem>,
    ) {
        let _ = self;
        let Some(lifecycle) = &object.lifecycle else {
            return;
        };
        let entity_id = EntityId::from(object.id.clone());
        let state_set: BTreeSet<&str> = lifecycle
            .states
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if lifecycle.initial_state.trim().is_empty()
            || !state_set.contains(lifecycle.initial_state.trim())
        {
            items.push(DiagnosticItem {
                code: DiagnosticCode::LifecycleInvalidTransition,
                severity: DiagnosticSeverity::Warning,
                entity_id: Some(entity_id.clone()),
                message: format!(
                    "Object `{}` lifecycle initial state `{}` is missing from declared states",
                    object.name, lifecycle.initial_state
                ),
            });
        }
        let terminal_set: BTreeSet<&str> = lifecycle
            .terminal_states
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        let mut with_outgoing: BTreeSet<&str> = BTreeSet::new();
        for tr in &lifecycle.transitions {
            let from = tr.from.trim();
            let to = tr.to.trim();
            if !state_set.contains(from) || !state_set.contains(to) {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::LifecycleInvalidTransition,
                    severity: DiagnosticSeverity::Warning,
                    entity_id: Some(entity_id.clone()),
                    message: format!(
                        "Object `{}` transition `{from} -> {to}` references an undeclared state",
                        object.name
                    ),
                });
            }
            with_outgoing.insert(from);
        }
        for state in &state_set {
            if !terminal_set.contains(state) && !with_outgoing.contains(state) {
                items.push(DiagnosticItem {
                    code: DiagnosticCode::LifecycleInvalidTransition,
                    severity: DiagnosticSeverity::Warning,
                    entity_id: Some(entity_id.clone()),
                    message: format!(
                        "Object `{}` non-terminal state `{state}` has no outgoing transition",
                        object.name
                    ),
                });
            }
        }
    }

    /// Returns the set of [`SurfaceId`]s visited by at least one scenario step.
    #[must_use]
    pub fn e2e_covered_surface_ids(&self) -> BTreeSet<SurfaceId> {
        let mut covered = BTreeSet::new();
        for scenario in self.snapshot.scenarios.values() {
            for step in &scenario.steps {
                covered.insert(step.surface_id.clone());
            }
        }
        covered
    }
}
