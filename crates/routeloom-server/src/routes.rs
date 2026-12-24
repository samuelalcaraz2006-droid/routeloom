use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::fmt::Write as _;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use chrono::{DateTime, Utc};
use rand::RngCore;
use routeloom_graph::{
    append_external_findings_to_markdown, compute_graph_diff, correlate_external_findings,
    ratchet::{evaluate_ratchet_with_external, verify_contract},
    CompileOptions, DiagnosticScope, ProductGraph, DEFAULT_FOCUSED_PACK_BUDGET,
};
use routeloom_model::{
    AgentOpsMetrics, AgentOpsRun, AuditReport, BusinessRule, CanvasLayout, CompiledBundle,
    ContractVerifyReport, DaemonEvent, Decision, DecisionId, DecisionStatus, DesignContract,
    DomProbeFinding, DomainObject, EntityId, ErrorCost, FeatureImplementationContract,
    FeatureReadinessSummary, FeatureSlicePlan, Fidelity, GraphDiffReport, ObjectId,
    PageIaBlueprint, PageImplementationContract, Persona, PersonaId, Proposal, ProposalDuelRequest,
    ProposalId, ProposalKind, ProposalLens, ProposalPatch, ProposalState, ProposalTargetRef,
    RatchetReport, RedesignParityReport, RevHash, RuleId, Scenario, ScenarioId, Surface, SurfaceId,
    SurfaceKind, SurfaceSignal, SurfaceStatus, TaskTier, TechComfort, TrackerLink, TrackerProvider,
    TrackerTicketStatus, UsageFrequency, UserPreferences, WaveDigestItem, WireframeSpec,
    SCHEMA_VERSION,
};
use routeloom_ports::{DefaultTrackerExporter, SqlScanOptions, TrackerPort};
use routeloom_store::{load_snapshot_from_git_ref, ProposalOrigin};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{self, StreamExt};

use crate::error::ServerError;
use crate::state::{event_name, event_seq, AppState};

#[derive(Debug, Default, Deserialize)]
pub struct ScanQuery {
    #[serde(default)]
    pub apply: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct CompileQuery {
    #[serde(default)]
    pub only_gaps: bool,
}

#[derive(Debug, Deserialize)]
pub struct CheckQuery {
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FocusedPackQuery {
    pub target: String,
    #[serde(default)]
    pub budget: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct SupersedeRequest {
    pub code: String,
    pub title: String,
    pub statement: String,
    #[serde(default)]
    pub rationale: String,
    #[serde(default)]
    pub alternatives_rejected: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<DecisionId>,
}

#[derive(Debug, Deserialize)]
pub struct CreateProposalRequest {
    #[serde(default = "default_proposal_author")]
    pub author: String,
    pub lens: ProposalLens,
    pub kind: ProposalKind,
    #[serde(default)]
    pub target_ref: ProposalTargetRef,
    pub title: String,
    pub rationale: String,
    pub patch: ProposalPatch,
}

fn default_proposal_author() -> String {
    "mcp:agent-client".to_owned()
}

#[derive(Debug, Default, Deserialize)]
pub struct RejectProposalRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct LinearExportRequest {
    #[serde(default = "default_true")]
    pub dry_run: bool,
}

impl Default for LinearExportRequest {
    fn default() -> Self {
        Self { dry_run: true }
    }
}

#[derive(Debug, Deserialize)]
pub struct UpsertTrackerLinkRequest {
    #[serde(default)]
    pub id: Option<String>,
    pub entity_id: EntityId,
    #[serde(default)]
    pub provider: TrackerProvider,
    pub ticket_key: String,
    pub title: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub status: TrackerTicketStatus,
    #[serde(default)]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct ProposalEntry {
    #[serde(flatten)]
    pub proposal: Proposal,
    pub origin: &'static str,
    pub relative_path: String,
}

pub async fn health(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({
        "status": "ok",
        "schema_version": SCHEMA_VERSION,
        "offline": state.offline,
        "no_ai": state.no_ai,
    }))
}

pub async fn get_graph(State(state): State<Arc<AppState>>) -> Result<Json<Value>, ServerError> {
    let guard = read_graph(&state)?;
    let decisions: Vec<&Decision> = guard.decisions().values().collect();
    let surfaces: Vec<&Surface> = guard.surfaces().values().collect();
    let personas: Vec<&Persona> = guard.personas().values().collect();
    let scenarios: Vec<&Scenario> = guard.scenarios().values().collect();
    let rules: Vec<&BusinessRule> = guard.rules().values().collect();
    let objects: Vec<&DomainObject> = guard.objects().values().collect();
    let statuses = guard.entity_status_summaries();
    let missing_refs: Vec<&EntityId> = guard.missing_refs().iter().collect();

    Ok(Json(json!({
        "decisions": decisions,
        "surfaces": surfaces,
        "personas": personas,
        "scenarios": scenarios,
        "rules": rules,
        "objects": objects,
        "design": guard.design(),
        "tracker_links": &guard.tracker_links().links,
        "statuses": statuses,
        "missing_refs": missing_refs,
        "layout": guard.layout(),
        "parse_errors_count": guard.parse_errors().len(),
    })))
}

pub async fn post_scan(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ScanQuery>,
) -> Result<Json<Value>, ServerError> {
    let snapshot = {
        let guard = read_graph(&state)?;
        guard.snapshot().clone()
    };
    let (scan, diff, sql_scan, apply_summary) =
        crate::ingest::run_full_ingestion(&state.store, &snapshot, query.apply)?;
    let discovered_count = scan.surfaces.len();
    state.emit_event(|seq| DaemonEvent::ScanCompleted {
        seq,
        discovered_count,
    });

    if query.apply {
        state.reload_graph()?;
        if apply_summary
            .as_ref()
            .is_some_and(|summary| summary.layout_placed > 0)
        {
            state.emit_event(|seq| DaemonEvent::LayoutUpdated { seq });
        }
        state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
        return Ok(Json(json!({
            "scan": scan,
            "diff": diff,
            "applied": true,
            "sql_scan": sql_scan,
            "apply_summary": apply_summary,
        })));
    }

    Ok(Json(json!({
        "scan": scan,
        "diff": diff,
        "applied": false,
        "sql_scan": sql_scan,
    })))
}

pub async fn get_check(
    State(state): State<Arc<AppState>>,
    Query(query): Query<CheckQuery>,
) -> Result<Json<Value>, ServerError> {
    let scope = match query.scope.as_deref() {
        None | Some("all") => DiagnosticScope::All,
        Some("stale") => DiagnosticScope::Stale,
        Some("missing_refs" | "missing-refs") => DiagnosticScope::MissingRefs,
        Some("ergonomics") => DiagnosticScope::Ergonomics,
        Some("security") => DiagnosticScope::Security,
        Some(other) => {
            return Err(ServerError::BadRequest(format!(
                "invalid diagnostic scope `{other}`"
            )));
        }
    };

    let guard = read_graph(&state)?;
    Ok(Json(serde_json::to_value(guard.run_diagnostics(scope))?))
}

pub async fn list_decisions(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<Decision>>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.decisions().values().cloned().collect()))
}

pub async fn create_decision(
    State(state): State<Arc<AppState>>,
    Json(mut decision): Json<Decision>,
) -> Result<Json<Decision>, ServerError> {
    ensure_no_decision_cycle(&state, &decision.id, &decision.depends_on)?;
    state.store.save_decision(&mut decision)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(decision))
}

pub async fn update_decision(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Json(mut decision): Json<Decision>,
) -> Result<Json<Decision>, ServerError> {
    let id: DecisionId = id_raw.parse()?;
    if decision.id != id {
        return Err(ServerError::BadRequest(format!(
            "body decision id `{}` does not match path id `{id}`",
            decision.id
        )));
    }
    ensure_no_decision_cycle(&state, &id, &decision.depends_on)?;
    decision.updated_at = Utc::now();
    state.store.save_decision(&mut decision)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(decision))
}

pub async fn post_blast_radius(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let id: DecisionId = id_raw.parse()?;
    let guard = read_graph(&state)?;
    let report = guard.simulate_blast_radius(&id)?;
    Ok(Json(serde_json::to_value(report)?))
}

pub async fn post_supersede_decision(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Json(req): Json<SupersedeRequest>,
) -> Result<Json<Value>, ServerError> {
    let old_id: DecisionId = id_raw.parse()?;
    let mut old_decision = {
        let guard = read_graph(&state)?;
        guard
            .decision(&old_id)
            .cloned()
            .ok_or_else(|| ServerError::NotFound(format!("decision `{old_id}` not found")))?
    };

    let now = Utc::now();
    let new_id = DecisionId::generate();
    ensure_no_decision_cycle(&state, &new_id, &req.depends_on)?;

    let mut new_decision = Decision {
        id: new_id.clone(),
        code: req.code,
        title: req.title,
        status: DecisionStatus::Active,
        statement: req.statement,
        rationale: req.rationale,
        alternatives_rejected: req.alternatives_rejected,
        superseded_by: None,
        depends_on: req.depends_on,
        origin: "human".to_owned(),
        reviewed_by: Some("human".to_owned()),
        created_at: now,
        updated_at: now,
        rev_hash: "00000000".parse()?,
        validated_refs: BTreeMap::new(),
    };

    old_decision.status = DecisionStatus::Superseded;
    old_decision.superseded_by = Some(new_id);
    old_decision.updated_at = now;

    state.store.save_decision(&mut new_decision)?;
    state.store.save_decision(&mut old_decision)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });

    Ok(Json(json!({
        "superseded": old_decision,
        "replacement": new_decision,
    })))
}

pub async fn list_surfaces(State(state): State<Arc<AppState>>) -> Result<Json<Value>, ServerError> {
    let guard = read_graph(&state)?;
    let items: Vec<Value> = guard
        .surfaces()
        .values()
        .map(|s| {
            let stale_status = guard.stale_status(&EntityId::from(s.id.clone()));
            json!({
                "surface": s,
                "stale": stale_status,
            })
        })
        .collect();
    Ok(Json(Value::Array(items)))
}

pub async fn create_surface(
    State(state): State<Arc<AppState>>,
    Json(mut surface): Json<Surface>,
) -> Result<Json<Surface>, ServerError> {
    state.store.save_surface(&mut surface)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(surface))
}

pub async fn update_surface(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Json(mut surface): Json<Surface>,
) -> Result<Json<Surface>, ServerError> {
    let id: SurfaceId = id_raw.parse()?;
    if surface.id != id {
        return Err(ServerError::BadRequest(format!(
            "body surface id `{}` does not match path id `{id}`",
            surface.id
        )));
    }
    surface.updated_at = Utc::now();
    state.store.save_surface(&mut surface)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(surface))
}

pub async fn delete_surface(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let id: SurfaceId = id_raw.parse()?;
    if !state.store.delete_surface(&id)? {
        return Err(ServerError::NotFound(format!("surface `{id}` not found")));
    }
    let mut layout = {
        let guard = read_graph(&state)?;
        guard.layout().clone()
    };
    let key = EntityId::from(id.clone());
    if layout.nodes.remove(&key).is_some() {
        state.store.save_layout(&layout)?;
        state.emit_event(|seq| DaemonEvent::LayoutUpdated { seq });
    }
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(json!({ "deleted": id })))
}

pub async fn delete_decision(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let id: DecisionId = id_raw.parse()?;
    if !state.store.delete_decision(&id)? {
        return Err(ServerError::NotFound(format!("decision `{id}` not found")));
    }
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(json!({ "deleted": id })))
}

pub async fn post_reconcile_surface(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Surface>, ServerError> {
    let id: SurfaceId = id_raw.parse()?;
    let mut surface = {
        let guard = read_graph(&state)?;
        let mut s = guard
            .surface(&id)
            .cloned()
            .ok_or_else(|| ServerError::NotFound(format!("surface `{id}` not found")))?;
        let mut refreshed = BTreeMap::new();
        for (target_id, old_hash) in &s.validated_refs {
            if let Ok(dec_id) = target_id.as_str().parse::<DecisionId>() {
                if let Some(dec) = guard.decision(&dec_id) {
                    if dec.status == DecisionStatus::Active {
                        refreshed.insert(target_id.clone(), dec.rev_hash.clone());
                    } else if dec.status == DecisionStatus::Superseded {
                        // Follow `superseded_by` chain safely (cycle-guarded) to the active replacement.
                        let mut visited = BTreeSet::new();
                        let mut cursor = dec;
                        visited.insert(cursor.id.clone());
                        while cursor.status == DecisionStatus::Superseded {
                            let Some(next_id) = &cursor.superseded_by else {
                                break;
                            };
                            if !visited.insert(next_id.clone()) {
                                break;
                            }
                            let Some(next_dec) = guard.decision(next_id) else {
                                break;
                            };
                            cursor = next_dec;
                        }
                        if cursor.status == DecisionStatus::Active {
                            refreshed
                                .insert(EntityId::from(cursor.id.clone()), cursor.rev_hash.clone());
                        }
                    }
                    continue;
                }
            }
            if let Ok(surf_id) = target_id.as_str().parse::<SurfaceId>() {
                if let Some(target_surf) = guard.surface(&surf_id) {
                    if target_surf.status != SurfaceStatus::Deprecated {
                        refreshed.insert(target_id.clone(), target_surf.rev_hash.clone());
                    }
                    continue;
                }
            }
            refreshed.insert(target_id.clone(), old_hash.clone());
        }
        s.validated_refs = refreshed;
        s.updated_at = Utc::now();
        s
    };

    state.store.save_surface(&mut surface)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(surface))
}

pub async fn list_personas(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<Persona>>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.personas().values().cloned().collect()))
}

pub async fn create_persona(
    State(state): State<Arc<AppState>>,
    Json(mut persona): Json<Persona>,
) -> Result<Json<Persona>, ServerError> {
    state.store.save_persona(&mut persona)?;
    crate::ingest::hydrate_objects_for_persona(&state.store, &persona)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(persona))
}

pub async fn update_persona(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Json(mut persona): Json<Persona>,
) -> Result<Json<Persona>, ServerError> {
    let id: PersonaId = id_raw.parse()?;
    if persona.id != id {
        return Err(ServerError::BadRequest(format!(
            "body persona id `{}` does not match path id `{id}`",
            persona.id
        )));
    }
    persona.updated_at = Utc::now();
    state.store.save_persona(&mut persona)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(persona))
}

pub async fn delete_persona(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let id: PersonaId = id_raw.parse()?;
    let deleted = state.store.delete_persona(&id)?;
    if !deleted {
        return Err(ServerError::NotFound(format!("persona `{id}` not found")));
    }
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(json!({ "deleted": id })))
}

pub async fn list_scenarios(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<Scenario>>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.scenarios().values().cloned().collect()))
}

pub async fn create_scenario(
    State(state): State<Arc<AppState>>,
    Json(mut scenario): Json<Scenario>,
) -> Result<Json<Scenario>, ServerError> {
    state.store.save_scenario(&mut scenario)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(scenario))
}

pub async fn update_scenario(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Json(mut scenario): Json<Scenario>,
) -> Result<Json<Scenario>, ServerError> {
    let id: ScenarioId = id_raw.parse()?;
    if scenario.id != id {
        return Err(ServerError::BadRequest(format!(
            "body scenario id `{}` does not match path id `{id}`",
            scenario.id
        )));
    }
    scenario.updated_at = Utc::now();
    state.store.save_scenario(&mut scenario)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(scenario))
}

pub async fn delete_scenario(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let id: ScenarioId = id_raw.parse()?;
    let deleted = state.store.delete_scenario(&id)?;
    if !deleted {
        return Err(ServerError::NotFound(format!("scenario `{id}` not found")));
    }
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(json!({ "deleted": id })))
}

pub async fn list_rules(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<BusinessRule>>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.rules().values().cloned().collect()))
}

pub async fn create_rule(
    State(state): State<Arc<AppState>>,
    Json(mut rule): Json<BusinessRule>,
) -> Result<Json<BusinessRule>, ServerError> {
    state.store.save_rule(&mut rule)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(rule))
}

pub async fn update_rule(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Json(mut rule): Json<BusinessRule>,
) -> Result<Json<BusinessRule>, ServerError> {
    let id: RuleId = id_raw.parse()?;
    if rule.id != id {
        return Err(ServerError::BadRequest(format!(
            "body rule id `{}` does not match path id `{id}`",
            rule.id
        )));
    }
    rule.updated_at = Utc::now();
    state.store.save_rule(&mut rule)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(rule))
}

pub async fn delete_rule(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let id: RuleId = id_raw.parse()?;
    let deleted = state.store.delete_rule(&id)?;
    if !deleted {
        return Err(ServerError::NotFound(format!("rule `{id}` not found")));
    }
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(json!({ "deleted": id })))
}

pub async fn list_objects(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<DomainObject>>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.objects().values().cloned().collect()))
}

pub async fn create_object(
    State(state): State<Arc<AppState>>,
    Json(mut object): Json<DomainObject>,
) -> Result<Json<DomainObject>, ServerError> {
    state.store.save_object(&mut object)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(object))
}

pub async fn update_object(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Json(mut object): Json<DomainObject>,
) -> Result<Json<DomainObject>, ServerError> {
    let id: ObjectId = id_raw.parse()?;
    if object.id != id {
        return Err(ServerError::BadRequest(format!(
            "body object id `{}` does not match path id `{id}`",
            object.id
        )));
    }
    if let Some(existing) = read_graph(&state)?.objects().get(&id).cloned() {
        if object.table_name.is_none() {
            object.table_name = existing.table_name;
        }
        if object.rls_enabled.is_none() {
            object.rls_enabled = existing.rls_enabled;
        }
        if object.raw_policies.is_empty() && !existing.raw_policies.is_empty() {
            object.raw_policies = existing.raw_policies;
        }
    }
    object.updated_at = Utc::now();
    state.store.save_object(&mut object)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(object))
}

pub async fn delete_object(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let id: ObjectId = id_raw.parse()?;
    let deleted = state.store.delete_object(&id)?;
    if !deleted {
        return Err(ServerError::NotFound(format!("object `{id}` not found")));
    }
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(json!({ "deleted": id })))
}

pub async fn list_tracker_links(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<TrackerLink>>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.tracker_links().links.clone()))
}

pub async fn create_tracker_link(
    State(state): State<Arc<AppState>>,
    Json(req): Json<UpsertTrackerLinkRequest>,
) -> Result<Json<TrackerLink>, ServerError> {
    let (ticket_key, title, url, layer) = normalize_and_validate_tracker_fields(
        &req.ticket_key,
        &req.title,
        req.url.as_deref(),
        &req.layer,
    )?;

    let id = match req.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(explicit) => explicit.to_owned(),
        None => generate_tracker_link_id(),
    };
    let now = Utc::now();
    let created_at = req.created_at.unwrap_or(now);
    let updated_at = req.updated_at.unwrap_or(created_at);

    let link = TrackerLink {
        id: id.clone(),
        entity_id: req.entity_id,
        provider: req.provider,
        ticket_key,
        title,
        url,
        layer,
        status: req.status,
        created_at,
        updated_at,
    };

    let mut file = {
        let guard = read_graph(&state)?;
        guard.tracker_links().clone()
    };
    if file.links.iter().any(|existing| existing.id == id) {
        return Err(ServerError::Conflict(format!(
            "tracker link `{id}` already exists"
        )));
    }
    file.links.push(link.clone());
    state.store.save_tracker_links(&file)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(link))
}

pub async fn update_tracker_link(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Json(req): Json<UpsertTrackerLinkRequest>,
) -> Result<Json<TrackerLink>, ServerError> {
    let id = id_raw.trim();
    if id.is_empty() {
        return Err(ServerError::BadRequest(
            "tracker link id cannot be empty".to_owned(),
        ));
    }
    if let Some(body_id) = req.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if body_id != id {
            return Err(ServerError::BadRequest(format!(
                "body tracker link id `{body_id}` does not match path id `{id}`"
            )));
        }
    }
    let (ticket_key, title, url, layer) = normalize_and_validate_tracker_fields(
        &req.ticket_key,
        &req.title,
        req.url.as_deref(),
        &req.layer,
    )?;

    let mut file = {
        let guard = read_graph(&state)?;
        guard.tracker_links().clone()
    };
    let Some(existing) = file.links.iter_mut().find(|l| l.id == id) else {
        return Err(ServerError::NotFound(format!(
            "tracker link `{id}` not found"
        )));
    };
    existing.entity_id = req.entity_id;
    existing.provider = req.provider;
    existing.ticket_key = ticket_key;
    existing.title = title;
    existing.url = url;
    existing.layer = layer;
    existing.status = req.status;
    existing.updated_at = req.updated_at.unwrap_or_else(Utc::now);
    let updated = existing.clone();

    state.store.save_tracker_links(&file)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(updated))
}

pub async fn delete_tracker_link(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let mut file = {
        let guard = read_graph(&state)?;
        guard.tracker_links().clone()
    };
    let before = file.links.len();
    file.links.retain(|l| l.id != id_raw);
    if file.links.len() == before {
        return Err(ServerError::NotFound(format!(
            "tracker link `{id_raw}` not found"
        )));
    }
    state.store.save_tracker_links(&file)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(json!({ "deleted": id_raw })))
}

pub async fn get_compile(
    State(state): State<Arc<AppState>>,
    Query(query): Query<CompileQuery>,
) -> Result<Json<CompiledBundle>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.compile_product_spec_with_options(
        CompileOptions {
            only_gaps: query.only_gaps,
        },
    )))
}

pub async fn post_export_linear(
    State(state): State<Arc<AppState>>,
    body: Option<Json<LinearExportRequest>>,
) -> Result<Json<Value>, ServerError> {
    let req = body.map_or_default(|Json(r)| r);
    if !req.dry_run {
        if state.offline {
            return Err(ServerError::BadRequest(
                "live Linear export is unavailable while daemon is offline; use dry_run: true"
                    .to_owned(),
            ));
        }
        let has_key = std::env::var("LINEAR_API_KEY").is_ok_and(|k| !k.trim().is_empty());
        if !has_key {
            return Err(ServerError::BadRequest(
                "LINEAR_API_KEY environment variable is not set; use dry_run: true for offline export"
                    .to_owned(),
            ));
        }
        return Err(ServerError::BadRequest(
            "live Linear API sync is not enabled in this offline MVP build; use dry_run: true to export the Linear JSON backlog"
                .to_owned(),
        ));
    }

    let bundle = {
        let guard = read_graph(&state)?;
        guard.compile_product_spec()
    };
    let raw_json = DefaultTrackerExporter.export_linear_json(&bundle)?;
    let linear_json: Value = serde_json::from_str(&raw_json)?;

    Ok(Json(json!({
        "dry_run": true,
        "ticket_count": bundle.tickets.len(),
        "linear_json": linear_json,
    })))
}

fn generate_tracker_link_id() -> String {
    let mut bytes = [0_u8; 8];
    rand::rng().fill_bytes(&mut bytes);
    let mut id = String::with_capacity(20);
    id.push_str("trk_");
    for b in bytes {
        let _ = write!(id, "{b:02x}");
    }
    id
}

fn normalize_and_validate_tracker_fields(
    ticket_key: &str,
    title: &str,
    url: Option<&str>,
    layer: &str,
) -> Result<(String, String, Option<String>, String), ServerError> {
    let ticket_key = ticket_key.trim().to_owned();
    let title = title.trim().to_owned();
    if ticket_key.is_empty() {
        return Err(ServerError::BadRequest(
            "tracker link ticket_key cannot be empty".to_owned(),
        ));
    }
    if title.is_empty() {
        return Err(ServerError::BadRequest(
            "tracker link title cannot be empty".to_owned(),
        ));
    }
    let url = match url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let lowered = raw.to_ascii_lowercase();
            if !(lowered.starts_with("http://") || lowered.starts_with("https://")) {
                return Err(ServerError::BadRequest(
                    "tracker link url must use http:// or https://".to_owned(),
                ));
            }
            Some(raw.to_owned())
        }
        None => None,
    };
    let layer = layer.trim().to_owned();
    Ok((ticket_key, title, url, layer))
}

pub async fn put_layout(
    State(state): State<Arc<AppState>>,
    Json(layout): Json<CanvasLayout>,
) -> Result<Json<CanvasLayout>, ServerError> {
    state.store.save_layout(&layout)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::LayoutUpdated { seq });
    Ok(Json(layout))
}

#[derive(Debug, Default, Deserialize)]
pub struct FlowLayoutRequest {
    #[serde(default)]
    pub zone: Option<String>,
}

pub async fn post_flow_layout(
    State(state): State<Arc<AppState>>,
    body: Option<Json<FlowLayoutRequest>>,
) -> Result<Json<CanvasLayout>, ServerError> {
    let zone = body.and_then(|Json(req)| req.zone);
    let layout = {
        let guard = read_graph(&state)?;
        guard.compute_flow_layout(zone.as_deref())
    };
    state.store.save_layout(&layout)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::LayoutUpdated { seq });
    Ok(Json(layout))
}

pub async fn get_design(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Option<DesignContract>>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.design().cloned()))
}

pub async fn put_design(
    State(state): State<Arc<AppState>>,
    Json(mut design): Json<DesignContract>,
) -> Result<Json<DesignContract>, ServerError> {
    design.updated_at = Utc::now();
    state.store.save_design(&mut design)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(design))
}

pub async fn get_design_registries(
    State(state): State<Arc<AppState>>,
) -> Json<Vec<crate::design_registries::EnrichedRegistryEntry>> {
    crate::design_registries::get_design_registries(State(state)).await
}

#[derive(Debug, Default, Deserialize)]
pub struct DomProbeQuery {
    #[serde(default)]
    pub replace: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum DomProbeRequest {
    WithOptions {
        findings: Vec<DomProbeFinding>,
        #[serde(default = "default_true")]
        replace: bool,
    },
    Findings(Vec<DomProbeFinding>),
}

pub async fn post_surface_dom_probe(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Query(query): Query<DomProbeQuery>,
    Json(payload): Json<DomProbeRequest>,
) -> Result<Json<Surface>, ServerError> {
    let surface_id: SurfaceId = id_raw.parse()?;
    let (findings, body_replace) = match payload {
        DomProbeRequest::WithOptions { findings, replace } => (findings, Some(replace)),
        DomProbeRequest::Findings(findings) => (findings, None),
    };
    let replace = query.replace.or(body_replace).unwrap_or(true);

    let mut surface = {
        let guard = read_graph(&state)?;
        guard
            .surface(&surface_id)
            .cloned()
            .ok_or_else(|| ServerError::NotFound(format!("surface `{surface_id}` not found")))?
    };

    if replace {
        surface.dom_probe_findings = findings;
    } else {
        surface.dom_probe_findings.extend(findings);
    }
    surface.updated_at = Utc::now();
    state.store.save_surface(&mut surface)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(surface))
}

#[derive(Debug, Deserialize)]
pub struct ProbeRunRequest {
    pub url: String,
}

pub async fn post_surface_probe_run(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Json(req): Json<ProbeRunRequest>,
) -> Result<Json<crate::probe_runner::ProbeRunReport>, ServerError> {
    let surface_id: SurfaceId = id_raw.parse()?;
    let validated = crate::probe_runner::validate_loopback_probe_url(&req.url)?;

    let mut surface = {
        let guard = read_graph(&state)?;
        guard
            .surface(&surface_id)
            .cloned()
            .ok_or_else(|| ServerError::NotFound(format!("surface `{surface_id}` not found")))?
    };

    let target_url = validated.url;
    let repo_root = state.store.repo_root().to_path_buf();
    let report = tokio::task::spawn_blocking(move || {
        crate::probe_runner::run_dom_probe_with_root(&target_url, Some(&repo_root))
    })
    .await
    .map_err(|err| ServerError::Conflict(format!("probe task panicked: {err}")))??;

    surface.dom_probe_findings.clone_from(&report.findings);
    surface.updated_at = Utc::now();
    state.store.save_surface(&mut surface)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(report))
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum SurfaceSignalsRequest {
    Many(Vec<SurfaceSignal>),
    One(SurfaceSignal),
}

pub async fn post_surface_signals(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    Json(payload): Json<SurfaceSignalsRequest>,
) -> Result<Json<Surface>, ServerError> {
    let surface_id: SurfaceId = id_raw.parse()?;
    let incoming = match payload {
        SurfaceSignalsRequest::Many(list) => list,
        SurfaceSignalsRequest::One(single) => vec![single],
    };

    for sig in &incoming {
        if sig.id.trim().is_empty() {
            return Err(ServerError::BadRequest(
                "surface signal id cannot be empty".to_owned(),
            ));
        }
    }

    let mut surface = {
        let guard = read_graph(&state)?;
        guard
            .surface(&surface_id)
            .cloned()
            .ok_or_else(|| ServerError::NotFound(format!("surface `{surface_id}` not found")))?
    };

    for sig in incoming {
        if let Some(existing) = surface.signals.iter_mut().find(|s| s.id == sig.id) {
            *existing = sig;
        } else {
            surface.signals.push(sig);
        }
    }
    surface.updated_at = Utc::now();
    state.store.save_surface(&mut surface)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(surface))
}

pub async fn get_parity(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<RedesignParityReport>>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.compute_redesign_parity()))
}

pub async fn get_surface_page_contract(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<PageImplementationContract>, ServerError> {
    let surface_id: SurfaceId = id_raw.parse()?;
    let stored_external = state.external_audit.load_findings();
    let guard = read_graph(&state)?;
    let mut contract = guard.compile_page_contract(&surface_id)?;
    if !stored_external.is_empty() {
        let correlated =
            correlate_external_findings(&guard, Some(state.store.repo_root()), stored_external);
        contract.markdown =
            append_external_findings_to_markdown(contract.markdown, &surface_id, &correlated);
    }
    Ok(Json(contract))
}

#[derive(Debug, Deserialize)]
pub struct FeatureContractQuery {
    pub zone: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct DiffQuery {
    #[serde(default)]
    pub base: Option<String>,
}

pub async fn get_audit(
    State(state): State<Arc<AppState>>,
) -> Result<Json<AuditReport>, ServerError> {
    let migration_lints = routeloom_scanner_sql::lint_sql_migrations(
        state.store.repo_root(),
        &SqlScanOptions::default(),
    );
    let stored_external = state.external_audit.load_findings();
    let guard = read_graph(&state)?;
    let correlated =
        correlate_external_findings(&guard, Some(state.store.repo_root()), stored_external);
    Ok(Json(
        guard.build_audit_report_full(migration_lints, correlated),
    ))
}

pub async fn get_diff(
    State(state): State<Arc<AppState>>,
    Query(query): Query<DiffQuery>,
) -> Result<Json<GraphDiffReport>, ServerError> {
    let base_ref = query
        .base
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("HEAD")
        .to_owned();

    let base_snapshot = match load_snapshot_from_git_ref(state.store.repo_root(), &base_ref) {
        Ok(Some(snap)) => snap,
        Ok(None) => {
            return Ok(Json(GraphDiffReport {
                base_ref: base_ref.clone(),
                available: false,
                note: Some(format!(
                    "Aucun snapshot `.routeloom/manifest.toml` trouvé sur la référence Git `{base_ref}`."
                )),
                added_surfaces: Vec::new(),
                removed_surfaces: Vec::new(),
                added_objects: Vec::new(),
                removed_objects: Vec::new(),
                added_decisions: Vec::new(),
                added_scenarios: Vec::new(),
                missing_states_delta: 0,
                rls_covered_delta: 0,
                errors_delta: 0,
                warnings_delta: 0,
                score_delta: 0,
                markdown: format!(
                    "Aucun snapshot `.routeloom/` trouvé sur `{base_ref}`."
                ),
            }));
        }
        Err(err) => {
            return Ok(Json(GraphDiffReport {
                base_ref: base_ref.clone(),
                available: false,
                note: Some(format!("Référence Git invalide ou inaccessible : {err}")),
                added_surfaces: Vec::new(),
                removed_surfaces: Vec::new(),
                added_objects: Vec::new(),
                removed_objects: Vec::new(),
                added_decisions: Vec::new(),
                added_scenarios: Vec::new(),
                missing_states_delta: 0,
                rls_covered_delta: 0,
                errors_delta: 0,
                warnings_delta: 0,
                score_delta: 0,
                markdown: format!("Diff Git indisponible pour `{base_ref}` : {err}"),
            }));
        }
    };

    let base_graph = ProductGraph::from_snapshot(base_snapshot);
    let guard = read_graph(&state)?;
    Ok(Json(compute_graph_diff(&base_ref, &base_graph, &guard)))
}

pub async fn get_readiness(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<FeatureReadinessSummary>>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.compute_feature_readiness()))
}

pub async fn get_preferences(State(state): State<Arc<AppState>>) -> Json<UserPreferences> {
    Json(state.user_prefs.load())
}

pub async fn put_preferences(
    State(state): State<Arc<AppState>>,
    Json(prefs): Json<UserPreferences>,
) -> Result<Json<UserPreferences>, ServerError> {
    Ok(Json(state.user_prefs.save(&prefs)?))
}

pub async fn get_wave_digests(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<WaveDigestItem>>, ServerError> {
    let guard = read_graph(&state)?;
    let proposals: Vec<Proposal> = guard
        .proposals()
        .values()
        .map(|entry| entry.proposal.clone())
        .collect();
    Ok(Json(guard.compute_wave_digests(&proposals)))
}

#[derive(Debug, Deserialize)]
pub struct PromoteZoneRequest {
    pub zone: String,
}

#[derive(Debug, Serialize)]
pub struct PromoteZoneResponse {
    pub zone: String,
    pub promoted_count: usize,
    pub surface_ids: Vec<SurfaceId>,
}

pub async fn post_promote_zone(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PromoteZoneRequest>,
) -> Result<Json<PromoteZoneResponse>, ServerError> {
    let target_zone = req.zone.trim();
    if target_zone.is_empty() {
        return Err(ServerError::BadRequest("zone cannot be empty".to_owned()));
    }

    let mut to_promote: Vec<Surface> = {
        let guard = read_graph(&state)?;
        guard
            .surfaces()
            .values()
            .filter(|s| {
                if s.status != SurfaceStatus::Sandbox {
                    return false;
                }
                let zone_key = s
                    .zone
                    .as_deref()
                    .map(str::trim)
                    .filter(|z| !z.is_empty())
                    .unwrap_or(routeloom_graph::feature_contract::UNCLASSIFIED_ZONE);
                zone_key == target_zone
            })
            .cloned()
            .collect()
    };

    let now = Utc::now();
    let mut surface_ids = Vec::with_capacity(to_promote.len());
    for surface in &mut to_promote {
        surface.status = SurfaceStatus::Existing;
        surface.updated_at = now;
        state.store.save_surface(surface)?;
        surface_ids.push(surface.id.clone());
    }

    let promoted_count = surface_ids.len();
    if promoted_count > 0 {
        state.reload_graph()?;
        state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    }

    Ok(Json(PromoteZoneResponse {
        zone: target_zone.to_owned(),
        promoted_count,
        surface_ids,
    }))
}

pub async fn get_feature_contract(
    State(state): State<Arc<AppState>>,
    Query(query): Query<FeatureContractQuery>,
) -> Result<Json<FeatureImplementationContract>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.compile_feature_contract(&query.zone)?))
}

#[derive(Debug, Deserialize)]
pub struct SliceQuery {
    pub zone: String,
}

#[derive(Debug, Deserialize)]
pub struct VerifyContractQuery {
    pub target: String,
    #[serde(default)]
    pub base_hash: String,
}

const fn default_one() -> u32 {
    1
}

#[derive(Debug, Deserialize)]
pub struct RecordAgentOpsRunRequest {
    #[serde(default)]
    pub id: String,
    pub task_tier: TaskTier,
    pub target: String,
    pub one_shot: bool,
    #[serde(default = "default_one")]
    pub iterations: u32,
    #[serde(default)]
    pub failure_reason: Option<String>,
    #[serde(default)]
    pub timestamp: Option<DateTime<Utc>>,
}

pub async fn get_agent_ops(State(state): State<Arc<AppState>>) -> Json<AgentOpsMetrics> {
    Json(state.agent_ops.load_metrics())
}

pub async fn post_agent_ops_run(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RecordAgentOpsRunRequest>,
) -> Result<Json<AgentOpsMetrics>, ServerError> {
    let run = AgentOpsRun {
        id: req.id,
        task_tier: req.task_tier,
        target: req.target,
        one_shot: req.one_shot,
        iterations: req.iterations,
        failure_reason: req.failure_reason,
        timestamp: req.timestamp.unwrap_or_else(Utc::now),
    };
    Ok(Json(state.agent_ops.record_run(run)?))
}

pub async fn post_proposal_duel(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ProposalDuelRequest>,
) -> Result<Json<Decision>, ServerError> {
    let title = req.title.trim();
    let code = req.code.trim();
    let first_title = req.option_a_title.trim();
    let first_stmt = req.option_a_statement.trim();
    let second_title = req.option_b_title.trim();
    let second_stmt = req.option_b_statement.trim();
    if title.is_empty()
        || code.is_empty()
        || first_title.is_empty()
        || first_stmt.is_empty()
        || second_title.is_empty()
        || second_stmt.is_empty()
    {
        return Err(ServerError::BadRequest(
            "proposal duel title, code, and both options must be non-empty".to_owned(),
        ));
    }

    let winner_norm = req.winner.trim().to_ascii_lowercase();
    let (winning_statement, rejected_entry) = match winner_norm.as_str() {
        "a" | "option_a" => (
            first_stmt.to_owned(),
            format!("{second_title}: {second_stmt}"),
        ),
        "b" | "option_b" => (
            second_stmt.to_owned(),
            format!("{first_title}: {first_stmt}"),
        ),
        other => {
            return Err(ServerError::BadRequest(format!(
                "invalid duel winner `{other}`: expected `a` or `b`"
            )));
        }
    };

    let now = Utc::now();
    let mut decision = Decision {
        id: DecisionId::generate(),
        code: code.to_owned(),
        title: title.to_owned(),
        status: DecisionStatus::Active,
        statement: winning_statement,
        rationale: req.rationale.trim().to_owned(),
        alternatives_rejected: vec![rejected_entry],
        superseded_by: None,
        depends_on: Vec::new(),
        origin: "proposal-duel".to_owned(),
        reviewed_by: Some("human".to_owned()),
        created_at: now,
        updated_at: now,
        rev_hash: "00000000".parse()?,
        validated_refs: BTreeMap::new(),
    };
    state.store.save_decision(&mut decision)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(decision))
}

pub async fn get_slice(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SliceQuery>,
) -> Result<Json<FeatureSlicePlan>, ServerError> {
    let zone = query.zone.trim();
    if zone.is_empty() {
        return Err(ServerError::BadRequest("zone cannot be empty".to_owned()));
    }
    let guard = read_graph(&state)?;
    Ok(Json(guard.compute_feature_slices(zone)?))
}

pub async fn get_ratchet(
    State(state): State<Arc<AppState>>,
    Query(query): Query<DiffQuery>,
) -> Result<Json<RatchetReport>, ServerError> {
    let base_ref = query
        .base
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("HEAD")
        .to_owned();

    let repo_root = state.store.repo_root();
    let guard = read_graph(&state)?;
    let (base_graph, missing_note) = match load_snapshot_from_git_ref(repo_root, &base_ref) {
        Ok(Some(snap)) => (ProductGraph::from_snapshot(snap), None),
        Ok(None) => (
            ProductGraph::from_snapshot(guard.snapshot().clone()),
            Some(format!(
                "Note : aucun snapshot `.routeloom/` trouvé sur `{base_ref}` ; vérification effectuée sur l'état courant uniquement."
            )),
        ),
        Err(err) => (
            ProductGraph::from_snapshot(guard.snapshot().clone()),
            Some(format!(
                "Note : référence Git `{base_ref}` indisponible ({err}) ; vérification effectuée sur l'état courant uniquement."
            )),
        ),
    };

    let stored_external = state.external_audit.load_findings();
    let correlated = correlate_external_findings(&guard, Some(repo_root), stored_external);
    let mut report = evaluate_ratchet_with_external(
        &base_graph,
        &guard,
        &base_ref,
        Some(repo_root),
        &correlated,
    );
    if let Some(note) = missing_note {
        report.markdown = format!("{note}\n\n{}", report.markdown);
    }
    Ok(Json(report))
}

pub async fn get_verify_contract(
    State(state): State<Arc<AppState>>,
    Query(query): Query<VerifyContractQuery>,
) -> Result<Json<ContractVerifyReport>, ServerError> {
    let target = query.target.trim();
    if target.is_empty() {
        return Err(ServerError::BadRequest("target cannot be empty".to_owned()));
    }
    let base_hash = query.base_hash.trim();
    let guard = read_graph(&state)?;

    let (current_hash, markdown) = if let Ok(surface_id) = target.parse::<SurfaceId>() {
        let contract = guard.compile_page_contract(&surface_id)?;
        (contract.contract_hash, contract.markdown)
    } else {
        let contract = guard.compile_feature_contract(target)?;
        (contract.contract_hash, contract.markdown)
    };

    Ok(Json(verify_contract(
        target,
        base_hash,
        &current_hash,
        &markdown,
    )))
}

pub async fn list_proposals(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<ProposalEntry>>, ServerError> {
    let guard = read_graph(&state)?;
    let list = guard
        .proposals()
        .values()
        .map(|loaded| ProposalEntry {
            proposal: loaded.proposal.clone(),
            origin: match loaded.origin {
                ProposalOrigin::Local => "local",
                ProposalOrigin::Staged => "staged",
            },
            relative_path: loaded.relative_path.clone(),
        })
        .collect();
    Ok(Json(list))
}

pub async fn create_proposal(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateProposalRequest>,
) -> Result<Json<Proposal>, ServerError> {
    validate_patch_payload(&req.patch)?;
    if req.title.trim().is_empty() {
        return Err(ServerError::BadRequest(
            "proposal title cannot be empty".to_owned(),
        ));
    }

    let id = ProposalId::generate();
    let proposal = Proposal {
        id: id.clone(),
        author: req.author,
        lens: req.lens,
        kind: req.kind,
        title: req.title,
        rationale: req.rationale,
        state: ProposalState::Pending,
        rejection_reason: None,
        created_at: Utc::now(),
        target_ref: req.target_ref,
        patch: req.patch,
    };

    state.store.save_local_proposal(&proposal)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::ProposalAdded {
        seq,
        proposal_id: id,
    });
    Ok(Json(proposal))
}

pub async fn post_accept_proposal(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Proposal>, ServerError> {
    let id: ProposalId = id_raw.parse()?;
    let mut proposal = load_pending_proposal(&state, &id)?;
    apply_proposal_patch(&state, &proposal.patch)?;

    proposal.state = ProposalState::Accepted;
    state.store.save_local_proposal(&proposal)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::ProposalUpdated {
        seq,
        proposal_id: id,
    });
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(proposal))
}

pub async fn post_reject_proposal(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
    body: Option<Json<RejectProposalRequest>>,
) -> Result<Json<Proposal>, ServerError> {
    let id: ProposalId = id_raw.parse()?;
    let mut proposal = load_pending_proposal(&state, &id)?;
    proposal.state = ProposalState::Rejected;
    proposal.rejection_reason = body.and_then(|Json(r)| r.reason);
    state.store.save_local_proposal(&proposal)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::ProposalUpdated {
        seq,
        proposal_id: id,
    });
    Ok(Json(proposal))
}

pub async fn post_stage_proposal(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let id: ProposalId = id_raw.parse()?;
    let staged_path = state.store.stage_proposal(&id)?;
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::ProposalUpdated {
        seq,
        proposal_id: id.clone(),
    });
    Ok(Json(json!({
        "proposal_id": id,
        "staged_path": staged_path.display().to_string(),
    })))
}

pub async fn get_macro_pack(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(serde_json::to_value(guard.build_macro_index_pack())?))
}

pub async fn get_focused_pack(
    State(state): State<Arc<AppState>>,
    Query(query): Query<FocusedPackQuery>,
) -> Result<Json<Value>, ServerError> {
    let target: EntityId = query.target.parse()?;
    let budget = query.budget.unwrap_or(DEFAULT_FOCUSED_PACK_BUDGET);
    let guard = read_graph(&state)?;
    let pack = guard.build_focused_context_pack(&target, budget)?;
    Ok(Json(serde_json::to_value(pack)?))
}

pub async fn get_entity_pack(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let id: EntityId = id_raw.parse()?;
    let guard = read_graph(&state)?;
    let pack = guard.build_entity_pack(&id)?;
    Ok(Json(serde_json::to_value(pack)?))
}

pub async fn get_surface_page_ia(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<PageIaBlueprint>, ServerError> {
    let surface_id: SurfaceId = id_raw.parse()?;
    let guard = read_graph(&state)?;
    Ok(Json(guard.analyze_page_ia(&surface_id)?))
}

pub async fn get_ingestion_pack(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, ServerError> {
    let guard = read_graph(&state)?;
    Ok(Json(guard.build_ingestion_pack()))
}

pub async fn get_page_ia_pack(
    State(state): State<Arc<AppState>>,
    Path(id_raw): Path<String>,
) -> Result<Json<Value>, ServerError> {
    let surface_id: SurfaceId = id_raw.parse()?;
    let guard = read_graph(&state)?;
    Ok(Json(guard.build_page_ia_pack(&surface_id)?))
}

pub async fn get_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let last_event_id = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());

    let rx = state.events_tx.subscribe();
    let replay = last_event_id.map_or_default(|last| state.events_since(last));

    let replay_stream = tokio_stream::iter(replay.into_iter().map(|ev| Ok(to_sse_event(&ev))));
    let live_stream = BroadcastStream::new(rx).filter_map(move |item| {
        let ev = item.ok()?;
        if last_event_id.is_some_and(|last| event_seq(&ev) <= last) {
            return None;
        }
        Some(Ok(to_sse_event(&ev)))
    });

    Sse::new(replay_stream.chain(live_stream)).keep_alive(KeepAlive::default())
}

fn to_sse_event(ev: &DaemonEvent) -> Event {
    let data = serde_json::to_string(ev).unwrap_or_else(|_| "{}".to_owned());
    Event::default()
        .id(event_seq(ev).to_string())
        .event(event_name(ev))
        .data(data)
}

fn read_graph(
    state: &AppState,
) -> Result<std::sync::RwLockReadGuard<'_, ProductGraph>, ServerError> {
    state
        .graph
        .read()
        .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))
}

fn ensure_no_decision_cycle(
    state: &AppState,
    from: &DecisionId,
    deps: &[DecisionId],
) -> Result<(), ServerError> {
    let guard = read_graph(state)?;
    for dep in deps {
        if guard.would_create_decision_cycle(from, dep) {
            return Err(ServerError::Conflict(format!(
                "dependency `{from}` -> `{dep}` would introduce a normative decision cycle"
            )));
        }
    }
    Ok(())
}

fn load_pending_proposal(state: &AppState, id: &ProposalId) -> Result<Proposal, ServerError> {
    let guard = read_graph(state)?;
    let loaded = guard
        .proposals()
        .get(id)
        .ok_or_else(|| ServerError::NotFound(format!("proposal `{id}` not found")))?;
    if loaded.proposal.state != ProposalState::Pending {
        return Err(ServerError::Conflict(format!(
            "proposal `{id}` is not pending"
        )));
    }
    Ok(loaded.proposal.clone())
}

fn validate_patch_payload(patch: &ProposalPatch) -> Result<(), ServerError> {
    match patch {
        ProposalPatch::AddFinding { message } if message.trim().is_empty() => Err(
            ServerError::BadRequest("finding message cannot be empty".to_owned()),
        ),
        ProposalPatch::CreateSurface {
            title,
            kind: SurfaceKind::OffApp,
            channel: None,
            ..
        } if !title.is_empty() => Err(ServerError::BadRequest(
            "off_app surface requires a channel".to_owned(),
        )),
        ProposalPatch::CreateSurface { title, .. } if title.trim().is_empty() => Err(
            ServerError::BadRequest("surface title cannot be empty".to_owned()),
        ),
        ProposalPatch::CreateDecision {
            code,
            title,
            statement,
            ..
        } if code.trim().is_empty() || title.trim().is_empty() || statement.trim().is_empty() => {
            Err(ServerError::BadRequest(
                "decision code, title, and statement cannot be empty".to_owned(),
            ))
        }
        ProposalPatch::CreatePersona { name, role, .. }
            if name.trim().is_empty() || role.trim().is_empty() =>
        {
            Err(ServerError::BadRequest(
                "persona name and role cannot be empty".to_owned(),
            ))
        }
        ProposalPatch::CreateBusinessRule {
            code,
            title,
            statement,
            ..
        } if code.trim().is_empty() || title.trim().is_empty() || statement.trim().is_empty() => {
            Err(ServerError::BadRequest(
                "business rule code, title, and statement cannot be empty".to_owned(),
            ))
        }
        ProposalPatch::CreateScenario { code, title, .. }
            if code.trim().is_empty() || title.trim().is_empty() =>
        {
            Err(ServerError::BadRequest(
                "scenario code and title cannot be empty".to_owned(),
            ))
        }
        ProposalPatch::UpdateWireframe { blocks, .. } if blocks.is_empty() => Err(
            ServerError::BadRequest("wireframe update must contain at least one block".to_owned()),
        ),
        ProposalPatch::UpdateWireframe { blocks, .. }
            if blocks.iter().any(|b| b.label.trim().is_empty()) =>
        {
            Err(ServerError::BadRequest(
                "wireframe block label cannot be empty".to_owned(),
            ))
        }
        _ => Ok(()),
    }
}

fn apply_proposal_patch(state: &AppState, patch: &ProposalPatch) -> Result<(), ServerError> {
    let now = Utc::now();
    let placeholder: RevHash = "00000000".parse()?;

    match patch {
        ProposalPatch::AddFinding { .. } => Ok(()),
        ProposalPatch::CreateSurface { .. } => {
            apply_create_surface_patch(state, patch, now, placeholder)
        }
        ProposalPatch::UpdateSurface { .. } => apply_update_surface_patch(state, patch, now),
        ProposalPatch::CreateDecision { .. } => {
            apply_create_decision_patch(state, patch, now, placeholder)
        }
        ProposalPatch::AddEdge {
            source_surface_id,
            edge,
        } => {
            let mut surface = {
                let guard = read_graph(state)?;
                guard.surface(source_surface_id).cloned().ok_or_else(|| {
                    ServerError::NotFound(format!("surface `{source_surface_id}` not found"))
                })?
            };
            surface.edges.push(edge.clone());
            surface.updated_at = now;
            state.store.save_surface(&mut surface)?;
            Ok(())
        }
        ProposalPatch::ReconcileSurface { surface_id, .. } => {
            reconcile_surface_refs(state, surface_id, now).map(|_| ())
        }
        ProposalPatch::CreatePersona { .. } => {
            apply_create_persona_patch(state, patch, now, placeholder)
        }
        ProposalPatch::CreateBusinessRule {
            code,
            title,
            statement,
            severity,
            object_id,
            surface_ids,
        } => {
            let mut rule = BusinessRule {
                id: RuleId::generate(),
                code: code.clone(),
                title: title.clone(),
                statement: statement.clone(),
                severity: *severity,
                object_id: object_id.clone(),
                created_at: now,
                updated_at: now,
                rev_hash: placeholder,
                surface_ids: surface_ids.clone(),
                validated_refs: BTreeMap::new(),
            };
            state.store.save_rule(&mut rule)?;
            Ok(())
        }
        ProposalPatch::CreateScenario {
            code,
            title,
            goal,
            persona_id,
            steps,
        } => {
            let mut scenario = Scenario {
                id: ScenarioId::generate(),
                code: code.clone(),
                title: title.clone(),
                goal: goal.clone(),
                persona_id: persona_id.clone(),
                created_at: now,
                updated_at: now,
                rev_hash: placeholder,
                steps: steps.clone(),
                validated_refs: BTreeMap::new(),
            };
            state.store.save_scenario(&mut scenario)?;
            Ok(())
        }
        ProposalPatch::UpdateWireframe { .. } => apply_update_wireframe_patch(state, patch, now),
    }
}

fn apply_update_wireframe_patch(
    state: &AppState,
    patch: &ProposalPatch,
    now: chrono::DateTime<Utc>,
) -> Result<(), ServerError> {
    let ProposalPatch::UpdateWireframe {
        surface_id,
        archetype,
        blocks,
    } = patch
    else {
        return Ok(());
    };
    let mut surface = {
        let guard = read_graph(state)?;
        guard
            .surface(surface_id)
            .cloned()
            .ok_or_else(|| ServerError::NotFound(format!("surface `{surface_id}` not found")))?
    };
    surface.wireframe = Some(WireframeSpec {
        blocks: blocks.clone(),
    });
    if let Some(next_archetype) = archetype {
        surface.archetype = Some(*next_archetype);
    }
    if surface.fidelity == Fidelity::Intention {
        surface.fidelity = Fidelity::Wireframe;
    }
    surface.updated_at = now;
    state.store.save_surface(&mut surface)?;
    Ok(())
}

fn apply_create_persona_patch(
    state: &AppState,
    patch: &ProposalPatch,
    now: chrono::DateTime<Utc>,
    placeholder: RevHash,
) -> Result<(), ServerError> {
    let ProposalPatch::CreatePersona {
        name,
        role,
        plan,
        context,
    } = patch
    else {
        return Ok(());
    };
    let mut persona = Persona {
        id: PersonaId::generate(),
        name: name.clone(),
        role: role.clone(),
        plan: plan.clone(),
        context: context.clone(),
        frequency: UsageFrequency::default(),
        tech_comfort: TechComfort::default(),
        error_cost: ErrorCost::default(),
        created_at: now,
        updated_at: now,
        rev_hash: placeholder,
        surface_access: BTreeMap::new(),
        validated_refs: BTreeMap::new(),
        field_constraints: None,
    };
    state.store.save_persona(&mut persona)?;
    crate::ingest::hydrate_objects_for_persona(&state.store, &persona)?;
    Ok(())
}

fn apply_create_surface_patch(
    state: &AppState,
    patch: &ProposalPatch,
    now: chrono::DateTime<Utc>,
    placeholder: RevHash,
) -> Result<(), ServerError> {
    let ProposalPatch::CreateSurface {
        title,
        summary,
        kind,
        channel,
        fidelity,
        status,
        archetype,
    } = patch
    else {
        return Ok(());
    };
    let mut surface = Surface {
        id: SurfaceId::generate(),
        title: title.clone(),
        summary: summary.clone(),
        kind: *kind,
        channel: *channel,
        fidelity: if *fidelity == Fidelity::default() {
            Fidelity::Intention
        } else {
            *fidelity
        },
        status: if *status == SurfaceStatus::default() {
            SurfaceStatus::Ghost
        } else {
            *status
        },
        archetype: *archetype,
        zone: None,
        external_entry: false,
        object_refs: Vec::new(),
        direct_object_refs: Vec::new(),
        replaces_surface_id: None,
        code_binding: None,
        states: routeloom_model::SurfaceStates::default(),
        edges: Vec::new(),
        signals: Vec::new(),
        dom_probe_findings: Vec::new(),
        wireframe: None,
        validated_refs: BTreeMap::new(),
        created_at: now,
        updated_at: now,
        rev_hash: placeholder,
    };
    state.store.save_surface(&mut surface)?;
    Ok(())
}

fn apply_update_surface_patch(
    state: &AppState,
    patch: &ProposalPatch,
    now: chrono::DateTime<Utc>,
) -> Result<(), ServerError> {
    let ProposalPatch::UpdateSurface {
        surface_id,
        title,
        summary,
        fidelity,
        archetype,
        states,
    } = patch
    else {
        return Ok(());
    };
    let mut surface = {
        let guard = read_graph(state)?;
        guard
            .surface(surface_id)
            .cloned()
            .ok_or_else(|| ServerError::NotFound(format!("surface `{surface_id}` not found")))?
    };
    if let Some(t) = title {
        surface.title.clone_from(t);
    }
    if let Some(s) = summary {
        surface.summary.clone_from(s);
    }
    if let Some(f) = fidelity {
        surface.fidelity = *f;
    }
    if let Some(a) = archetype {
        surface.archetype = Some(*a);
    }
    if let Some(st) = states {
        surface.states = st.clone();
    }
    surface.updated_at = now;
    state.store.save_surface(&mut surface)?;
    Ok(())
}

fn apply_create_decision_patch(
    state: &AppState,
    patch: &ProposalPatch,
    now: chrono::DateTime<Utc>,
    placeholder: RevHash,
) -> Result<(), ServerError> {
    let ProposalPatch::CreateDecision {
        code,
        title,
        statement,
        rationale,
        alternatives_rejected,
        depends_on,
    } = patch
    else {
        return Ok(());
    };
    let new_id = DecisionId::generate();
    ensure_no_decision_cycle(state, &new_id, depends_on)?;
    let mut dec = Decision {
        id: new_id,
        code: code.clone(),
        title: title.clone(),
        status: DecisionStatus::Active,
        statement: statement.clone(),
        rationale: rationale.clone(),
        alternatives_rejected: alternatives_rejected.clone(),
        superseded_by: None,
        depends_on: depends_on.clone(),
        origin: "ai-proposal".to_owned(),
        reviewed_by: Some("human".to_owned()),
        created_at: now,
        updated_at: now,
        rev_hash: placeholder,
        validated_refs: BTreeMap::new(),
    };
    state.store.save_decision(&mut dec)?;
    Ok(())
}

fn reconcile_surface_refs(
    state: &AppState,
    surface_id: &SurfaceId,
    now: chrono::DateTime<Utc>,
) -> Result<Surface, ServerError> {
    let mut surface = {
        let guard = read_graph(state)?;
        let mut s = guard
            .surface(surface_id)
            .cloned()
            .ok_or_else(|| ServerError::NotFound(format!("surface `{surface_id}` not found")))?;
        let mut refreshed = BTreeMap::new();
        for (target_id, old_hash) in &s.validated_refs {
            if let Ok(dec_id) = target_id.as_str().parse::<DecisionId>() {
                if let Some(dec) = guard.decision(&dec_id) {
                    if dec.status == DecisionStatus::Active {
                        refreshed.insert(target_id.clone(), dec.rev_hash.clone());
                    } else if dec.status == DecisionStatus::Superseded {
                        // Follow `superseded_by` chain safely (cycle-guarded) to the active replacement.
                        let mut visited = BTreeSet::new();
                        let mut cursor = dec;
                        visited.insert(cursor.id.clone());
                        while cursor.status == DecisionStatus::Superseded {
                            let Some(next_id) = &cursor.superseded_by else {
                                break;
                            };
                            if !visited.insert(next_id.clone()) {
                                break;
                            }
                            let Some(next_dec) = guard.decision(next_id) else {
                                break;
                            };
                            cursor = next_dec;
                        }
                        if cursor.status == DecisionStatus::Active {
                            refreshed
                                .insert(EntityId::from(cursor.id.clone()), cursor.rev_hash.clone());
                        }
                    }
                    continue;
                }
            }
            if let Ok(surf_id) = target_id.as_str().parse::<SurfaceId>() {
                if let Some(target_surf) = guard.surface(&surf_id) {
                    if target_surf.status != SurfaceStatus::Deprecated {
                        refreshed.insert(target_id.clone(), target_surf.rev_hash.clone());
                    }
                    continue;
                }
            }
            refreshed.insert(target_id.clone(), old_hash.clone());
        }
        s.validated_refs = refreshed;
        s.updated_at = now;
        s
    };
    state.store.save_surface(&mut surface)?;
    Ok(surface)
}
