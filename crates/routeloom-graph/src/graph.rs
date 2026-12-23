use std::collections::{BTreeMap, BTreeSet, VecDeque};

use petgraph::algo::tarjan_scc;
use petgraph::graph::NodeIndex;
use petgraph::stable_graph::StableDiGraph;
use petgraph::visit::EdgeRef;
use petgraph::Direction;
use routeloom_model::{
    BlastRadiusReport, CanvasLayout, Decision, DecisionId, DecisionStatus, DiagnosticCode,
    DiagnosticItem, DiagnosticReport, DiagnosticSeverity, EdgeKind, EntityId, EntityStatusSummary,
    ImpactedNode, ProposalId, StaleDetail, StaleReason, StaleStatus, StateCoverage, Surface,
    SurfaceId, SurfaceStateKey, SurfaceStatus,
};
use routeloom_store::{CorruptFileError, LoadedProposal, RepoSnapshot};

use crate::error::GraphError;

/// Node kind stored in the in-memory `StableDiGraph`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphNode {
    Decision(DecisionId),
    Surface(SurfaceId),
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
}

impl GraphEdge {
    /// Returns `true` when this edge represents a normative constraint.
    #[must_use]
    pub const fn is_normative(self) -> bool {
        !matches!(self, Self::SurfaceLink(_))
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
        fn ensure_target(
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

        let mut graph = StableDiGraph::new();
        let mut indices = BTreeMap::new();
        let mut missing_refs = BTreeSet::new();

        for id in snapshot.decisions.keys() {
            let entity_id = EntityId::from(id.clone());
            let idx = graph.add_node(GraphNode::Decision(id.clone()));
            indices.insert(entity_id, idx);
        }

        for id in snapshot.surfaces.keys() {
            let entity_id = EntityId::from(id.clone());
            let idx = graph.add_node(GraphNode::Surface(id.clone()));
            indices.insert(entity_id, idx);
        }

        // Wire Decision edges.
        for decision in snapshot.decisions.values() {
            let src_entity = EntityId::from(decision.id.clone());
            let src_idx = indices[&src_entity];

            for dep in &decision.depends_on {
                let target_entity = EntityId::from(dep.clone());
                let dst_idx =
                    ensure_target(&mut graph, &mut indices, &mut missing_refs, &target_entity);
                graph.add_edge(src_idx, dst_idx, GraphEdge::DecisionDependsOn);
            }

            if let Some(superseded_by) = &decision.superseded_by {
                let target_entity = EntityId::from(superseded_by.clone());
                let dst_idx =
                    ensure_target(&mut graph, &mut indices, &mut missing_refs, &target_entity);
                graph.add_edge(src_idx, dst_idx, GraphEdge::SupersededBy);
            }

            for target_entity in decision.validated_refs.keys() {
                let dst_idx =
                    ensure_target(&mut graph, &mut indices, &mut missing_refs, target_entity);
                graph.add_edge(src_idx, dst_idx, GraphEdge::ValidatedRef);
            }
        }

        // Wire Surface edges.
        for surface in snapshot.surfaces.values() {
            let src_entity = EntityId::from(surface.id.clone());
            let src_idx = indices[&src_entity];

            for edge in &surface.edges {
                let target_entity = EntityId::from(edge.target_id.clone());
                let dst_idx =
                    ensure_target(&mut graph, &mut indices, &mut missing_refs, &target_entity);
                graph.add_edge(src_idx, dst_idx, GraphEdge::SurfaceLink(edge.kind));
            }

            for target_entity in surface.validated_refs.keys() {
                let dst_idx =
                    ensure_target(&mut graph, &mut indices, &mut missing_refs, target_entity);
                graph.add_edge(src_idx, dst_idx, GraphEdge::ValidatedRef);
            }
        }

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
            let status = self.compute_stale_for_refs(&decision.validated_refs);
            statuses.insert(entity_id, status);
        }

        for surface in self.snapshot.surfaces.values() {
            let entity_id = EntityId::from(surface.id.clone());
            let status = self.compute_stale_for_refs(&surface.validated_refs);
            statuses.insert(entity_id, status);
        }

        self.stale_statuses = statuses;
    }

    fn compute_stale_for_refs(
        &self,
        validated_refs: &BTreeMap<EntityId, routeloom_model::RevHash>,
    ) -> StaleStatus {
        let mut reasons = Vec::new();

        for (target_id, validated_rev) in validated_refs {
            if let Some(target_dec) = self.find_decision_by_entity(target_id) {
                match target_dec.status {
                    DecisionStatus::Superseded => {
                        reasons.push(StaleDetail {
                            target_id: target_id.clone(),
                            reason: StaleReason::TargetSuperseded,
                            validated_rev: validated_rev.clone(),
                            current_rev: Some(target_dec.rev_hash.clone()),
                        });
                    }
                    DecisionStatus::Deprecated => {
                        reasons.push(StaleDetail {
                            target_id: target_id.clone(),
                            reason: StaleReason::TargetDeprecated,
                            validated_rev: validated_rev.clone(),
                            current_rev: Some(target_dec.rev_hash.clone()),
                        });
                    }
                    DecisionStatus::Active if target_dec.rev_hash != *validated_rev => {
                        reasons.push(StaleDetail {
                            target_id: target_id.clone(),
                            reason: StaleReason::HashMismatch,
                            validated_rev: validated_rev.clone(),
                            current_rev: Some(target_dec.rev_hash.clone()),
                        });
                    }
                    DecisionStatus::Active => {}
                }
            } else if let Some(target_surf) = self.find_surface_by_entity(target_id) {
                if target_surf.status == SurfaceStatus::Deprecated {
                    reasons.push(StaleDetail {
                        target_id: target_id.clone(),
                        reason: StaleReason::TargetDeprecated,
                        validated_rev: validated_rev.clone(),
                        current_rev: Some(target_surf.rev_hash.clone()),
                    });
                } else if target_surf.rev_hash != *validated_rev {
                    reasons.push(StaleDetail {
                        target_id: target_id.clone(),
                        reason: StaleReason::HashMismatch,
                        validated_rev: validated_rev.clone(),
                        current_rev: Some(target_surf.rev_hash.clone()),
                    });
                }
            }
        }

        if reasons.is_empty() {
            StaleStatus::Fresh
        } else {
            StaleStatus::Stale { reasons }
        }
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

            if active_surface_count > 1 {
                if surface.edges.is_empty() && incoming_surfaces.contains(&surface.id) {
                    items.push(DiagnosticItem {
                        code: DiagnosticCode::DeadEndSurface,
                        severity: DiagnosticSeverity::Warning,
                        entity_id: Some(entity_id.clone()),
                        message: format!("Surface `{}` has no outgoing links", surface.title),
                    });
                }
                if surface.edges.is_empty() && !incoming_surfaces.contains(&surface.id) {
                    items.push(DiagnosticItem {
                        code: DiagnosticCode::OrphanSurface,
                        severity: DiagnosticSeverity::Warning,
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
                    entity_id: Some(entity_id),
                    message: format!(
                        "Surface `{}` has {} missing state(s)",
                        surface.title,
                        missing.len()
                    ),
                });
            }
        }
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

    pub(crate) fn entity_title(&self, id: &EntityId) -> String {
        if let Some(dec) = self.find_decision_by_entity(id) {
            return dec.title.clone();
        }
        if let Some(surf) = self.find_surface_by_entity(id) {
            return surf.title.clone();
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

/// Lists every UI state currently marked as [`StateCoverage::Missing`] on `surface`.
#[must_use]
pub fn missing_states_for(surface: &Surface) -> Vec<SurfaceStateKey> {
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
