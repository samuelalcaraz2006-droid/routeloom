//! Opt-in production/CI signal ingestion, PII/RGPD compliance reporting,
//! and curated Loom Pack HTTP handlers.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axum::extract::State;
use axum::Json;
use chrono::Utc;
use routeloom_graph::{deterministic_signal_id, ComplianceReport};
use routeloom_model::{DaemonEvent, Surface, SurfaceId, SurfaceSignal};
use routeloom_store::{
    apply_loom_pack, list_loom_packs, LoomPackApplyResult, LoomPackMeta, RepoSnapshot, RepoStore,
    StoreError,
};
use serde::{Deserialize, Serialize};

use crate::error::ServerError;
use crate::state::AppState;

const ALLOWED_SIGNAL_SOURCES: [&str; 4] = ["sentry", "lcp", "ci", "analytics"];

const fn default_one() -> u32 {
    1
}

/// Request payload for `POST /api/signals/ingest` and `routeloom signals import`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SignalIngestRequest {
    pub source: String,
    pub items: Vec<SignalIngestItem>,
}

/// Single production/CI signal entry to match onto one or more surfaces.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SignalIngestItem {
    #[serde(default)]
    pub route_pattern: Option<String>,
    #[serde(default)]
    pub surface_id: Option<String>,
    #[serde(default)]
    pub rule_code: Option<String>,
    #[serde(default)]
    pub scenario_code: Option<String>,
    pub severity: String,
    pub summary: String,
    #[serde(default = "default_one")]
    pub count: u32,
    #[serde(default)]
    pub cost_cents: Option<u64>,
}

/// Summary returned by `POST /api/signals/ingest` and `routeloom signals import`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalIngestResponse {
    pub updated_surfaces: usize,
    pub unmatched_count: usize,
    pub signals_ingested: usize,
    pub surface_ids: Vec<SurfaceId>,
}

/// Request payload for `POST /api/loom-packs/apply`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ApplyLoomPackRequest {
    pub pack_id: String,
}

fn normalize_source(raw: &str) -> Result<String, ServerError> {
    let normalized = raw.trim().to_ascii_lowercase();
    if ALLOWED_SIGNAL_SOURCES.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(ServerError::BadRequest(format!(
            "invalid signal source `{raw}` (expected one of: sentry, lcp, ci, analytics)"
        )))
    }
}

fn normalize_route(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed == "/" {
        "/".to_owned()
    } else {
        trimmed.trim_end_matches('/').to_owned()
    }
}

fn match_surfaces_for_item(
    item: &SignalIngestItem,
    snapshot: &RepoSnapshot,
    by_route: &BTreeMap<String, Vec<SurfaceId>>,
    by_rule_code: &BTreeMap<String, Vec<SurfaceId>>,
    by_scenario_code: &BTreeMap<String, Vec<SurfaceId>>,
) -> Vec<SurfaceId> {
    if let Some(raw_id) = item
        .surface_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Ok(sid) = raw_id.parse::<SurfaceId>() {
            if snapshot.surfaces.contains_key(&sid) {
                return vec![sid];
            }
        }
    }

    if let Some(route) = item
        .route_pattern
        .as_deref()
        .map(normalize_route)
        .filter(|s| !s.is_empty())
    {
        if let Some(matches) = by_route.get(&route) {
            if !matches.is_empty() {
                return matches.clone();
            }
        }
    }

    if let Some(rule_code) = item
        .rule_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(matches) = by_rule_code.get(&rule_code.to_ascii_lowercase()) {
            if !matches.is_empty() {
                return matches.clone();
            }
        }
    }

    if let Some(scenario_code) = item
        .scenario_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(matches) = by_scenario_code.get(&scenario_code.to_ascii_lowercase()) {
            if !matches.is_empty() {
                return matches.clone();
            }
        }
    }

    Vec::new()
}

struct SignalLookup {
    routes: BTreeMap<String, Vec<SurfaceId>>,
    rule_codes: BTreeMap<String, Vec<SurfaceId>>,
    scenario_codes: BTreeMap<String, Vec<SurfaceId>>,
}

fn build_signal_lookup(snapshot: &RepoSnapshot) -> SignalLookup {
    let mut routes: BTreeMap<String, Vec<SurfaceId>> = BTreeMap::new();
    for surface in snapshot.surfaces.values() {
        if let Some(binding) = &surface.code_binding {
            routes
                .entry(normalize_route(&binding.route_pattern))
                .or_default()
                .push(surface.id.clone());
        }
    }

    let mut rule_codes: BTreeMap<String, Vec<SurfaceId>> = BTreeMap::new();
    for rule in snapshot.rules.values() {
        let mut sids: BTreeSet<SurfaceId> = BTreeSet::new();
        for sid in &rule.surface_ids {
            if snapshot.surfaces.contains_key(sid) {
                sids.insert(sid.clone());
            }
        }
        if let Some(obj_id) = &rule.object_id {
            for surface in snapshot.surfaces.values() {
                if surface.object_refs.contains(obj_id)
                    || surface.direct_object_refs.contains(obj_id)
                {
                    sids.insert(surface.id.clone());
                }
            }
        }
        if !sids.is_empty() {
            rule_codes.insert(rule.code.to_ascii_lowercase(), sids.into_iter().collect());
        }
    }

    let mut scenario_codes: BTreeMap<String, Vec<SurfaceId>> = BTreeMap::new();
    for scenario in snapshot.scenarios.values() {
        let sids: BTreeSet<SurfaceId> = scenario
            .steps
            .iter()
            .filter(|step| snapshot.surfaces.contains_key(&step.surface_id))
            .map(|step| step.surface_id.clone())
            .collect();
        if !sids.is_empty() {
            scenario_codes.insert(
                scenario.code.to_ascii_lowercase(),
                sids.into_iter().collect(),
            );
        }
    }

    SignalLookup {
        routes,
        rule_codes,
        scenario_codes,
    }
}

/// Validates, matches, deduplicates/upserts, and persists production/CI signals onto surfaces.
pub fn ingest_signals_into_store(
    store: &RepoStore,
    snapshot: &RepoSnapshot,
    req: &SignalIngestRequest,
) -> Result<SignalIngestResponse, ServerError> {
    let source = normalize_source(&req.source)?;
    for item in &req.items {
        if item.summary.trim().is_empty() {
            return Err(ServerError::BadRequest(
                "signal summary cannot be empty".to_owned(),
            ));
        }
    }

    let lookup = build_signal_lookup(snapshot);
    let mut modified: BTreeMap<SurfaceId, Surface> = BTreeMap::new();
    let mut unmatched_count = 0_usize;
    let mut signals_ingested = 0_usize;

    for item in &req.items {
        let targets = match_surfaces_for_item(
            item,
            snapshot,
            &lookup.routes,
            &lookup.rule_codes,
            &lookup.scenario_codes,
        );
        if targets.is_empty() {
            unmatched_count += 1;
            continue;
        }

        let severity = {
            let trimmed = item.severity.trim().to_ascii_lowercase();
            if trimmed.is_empty() {
                "warning".to_owned()
            } else {
                trimmed
            }
        };
        let summary = match item.cost_cents {
            Some(cents) => format!("{} [cost: {cents}¢]", item.summary.trim()),
            None => item.summary.trim().to_owned(),
        };

        for sid in targets {
            let surface = modified
                .entry(sid.clone())
                .or_insert_with(|| snapshot.surfaces[&sid].clone());
            let id = deterministic_signal_id(
                &source,
                sid.as_str(),
                item.summary.trim(),
                item.rule_code.as_deref(),
                item.scenario_code.as_deref(),
            );
            let sig = SurfaceSignal {
                id: id.clone(),
                source: source.clone(),
                severity: severity.clone(),
                summary: summary.clone(),
                count: item.count,
            };
            if let Some(existing) = surface.signals.iter_mut().find(|s| s.id == id) {
                *existing = sig;
            } else {
                surface.signals.push(sig);
            }
            signals_ingested += 1;
        }
    }

    let now = Utc::now();
    let mut surface_ids = Vec::with_capacity(modified.len());
    for (sid, mut surface) in modified {
        surface.updated_at = now;
        store.save_surface(&mut surface)?;
        surface_ids.push(sid);
    }

    Ok(SignalIngestResponse {
        updated_surfaces: surface_ids.len(),
        unmatched_count,
        signals_ingested,
        surface_ids,
    })
}

/// `GET /api/compliance` — returns the deterministic PII/RGPD report and Markdown audit trail.
pub async fn get_compliance(
    State(state): State<Arc<AppState>>,
) -> Result<Json<ComplianceReport>, ServerError> {
    let guard = state
        .graph
        .read()
        .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
    Ok(Json(guard.build_compliance_report()))
}

/// `POST /api/signals/ingest` — opt-in ingestion of production/CI signals onto matching surfaces.
pub async fn post_signals_ingest(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SignalIngestRequest>,
) -> Result<Json<SignalIngestResponse>, ServerError> {
    let snapshot = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        guard.snapshot().clone()
    };
    let response = ingest_signals_into_store(&state.store, &snapshot, &req)?;
    if response.updated_surfaces > 0 {
        state.reload_graph()?;
        state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    }
    Ok(Json(response))
}

/// `GET /api/loom-packs` — lists built-in curated Loom Packs.
pub async fn get_loom_packs() -> Json<Vec<LoomPackMeta>> {
    Json(list_loom_packs())
}

/// `POST /api/loom-packs/apply` — idempotently applies a curated Loom Pack and refreshes the graph.
pub async fn post_apply_loom_pack(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ApplyLoomPackRequest>,
) -> Result<Json<LoomPackApplyResult>, ServerError> {
    let pack_id = req.pack_id.trim();
    if pack_id.is_empty() {
        return Err(ServerError::BadRequest(
            "pack_id cannot be empty".to_owned(),
        ));
    }
    let result = match apply_loom_pack(&state.store, pack_id) {
        Ok(res) => res,
        Err(StoreError::UnknownLoomPack(id)) => {
            return Err(ServerError::NotFound(format!("unknown loom pack `{id}`")));
        }
        Err(err) => return Err(ServerError::Store(err)),
    };
    state.reload_graph()?;
    state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    Ok(Json(result))
}
