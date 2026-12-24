use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use routeloom_model::{
    ApiEndpointAudit, BindingConfidence, BindingOrigin, CanvasLayout, CanvasNodeLayout,
    CodeBinding, Decision, DecisionId, DomainObject, EdgeKind, EntityId, Fidelity, ObjectField,
    ObjectId, Persona, Proposal, ProposalId, ProposalKind, ProposalLens, ProposalPatch,
    ProposalState, ProposalTargetRef, RelativePath, RevHash, Scenario, ScenarioId, ScenarioStep,
    SqlPolicySummary, StateCoverage, Surface, SurfaceEdge, SurfaceId, SurfaceKind, SurfaceSignal,
    SurfaceStateKey, SurfaceStates, SurfaceStatus,
};
use routeloom_ports::{
    compute_scan_diff, DiscoveredEdge, DiscoveredRlsPolicy, DomainScannerPort, ScanDiff,
    ScanOptions, ScanResult, ScannerPort, SqlScanOptions, SqlScanResult,
};
use routeloom_scanner_multistack::{
    scan_multistack, MultistackEntity, MultistackKind, MultistackRoute,
};
use routeloom_scanner_nextjs::backend::audit_source_files_security;
use routeloom_scanner_nextjs::{
    find_glossary_violations, parse_design_glossary_rules, scan_adr_decisions, scan_api_endpoints,
    scan_design_contract, scan_e2e_scenarios, scan_nextjs_advanced, DiscoveredDecision,
    DiscoveredScenario, GlossaryRule, NextjsAdvancedSummary, NextjsScanner,
};
use routeloom_scanner_sql::{compute_rls_for_role, SqlDomainScanner};
use routeloom_store::{RepoSnapshot, RepoStore};
use serde::{Deserialize, Serialize};

use crate::error::ServerError;

const CARDS_PER_ROW: usize = 6;
const LAYOUT_DX: f64 = 310.0;
const LAYOUT_DY: f64 = 200.0;
const LAYOUT_ZONE_GAP: f64 = 150.0;

/// Summary counts produced when [`run_full_ingestion`] persists discovered artifacts (`apply = true`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestionApplySummary {
    pub surfaces_created: usize,
    pub surfaces_updated: usize,
    pub surfaces_unchanged: usize,
    pub edges_wired: usize,
    pub objects_created: usize,
    pub objects_updated: usize,
    pub roles_proposed: usize,
    pub layout_placed: usize,
    pub design_tokens_extracted: usize,
    pub decisions_created: usize,
    pub decisions_updated: usize,
    pub scenarios_created: usize,
    pub scenarios_updated: usize,
    pub server_actions_audited: usize,
    pub overlay_routes_attached: usize,
}

/// Runs Next.js, API route, and SQL domain scanners in read-only mode and optionally applies
/// discovered objects, surfaces, navigation edges, zone auto-layout, and quarantined persona drafts.
#[allow(clippy::too_many_lines)]
pub fn run_full_ingestion(
    store: &RepoStore,
    existing: &RepoSnapshot,
    apply: bool,
) -> Result<
    (
        ScanResult,
        ScanDiff,
        Option<SqlScanResult>,
        Option<IngestionApplySummary>,
    ),
    ServerError,
> {
    let repo_root = store.repo_root();
    let nextjs_opts = ScanOptions::from(&existing.manifest.scanners.nextjs);
    let scan = NextjsScanner.scan(repo_root, &nextjs_opts)?;
    let diff = compute_scan_diff(&existing.surfaces, &scan);

    let advanced_scan = if existing.manifest.scanners.nextjs.enabled {
        scan_nextjs_advanced(repo_root, &nextjs_opts).ok()
    } else {
        None
    };

    let (table_endpoints, server_actions_audited) = if existing.manifest.scanners.backend.enabled
        && existing.manifest.scanners.backend.scan_api_routes
    {
        let mut map = collect_table_endpoints(repo_root, &nextjs_opts)?;
        let actions_count = if let Some(ref adv) = advanced_scan {
            merge_server_action_audits(repo_root, &nextjs_opts, adv, &mut map)?
        } else {
            0
        };
        (map, actions_count)
    } else {
        (BTreeMap::new(), 0)
    };

    let sql_scan = if existing.manifest.scanners.sql.enabled {
        let sql_opts = SqlScanOptions {
            migration_dirs: existing.manifest.scanners.sql.migration_dirs.clone(),
            ..SqlScanOptions::default()
        };
        Some(SqlDomainScanner.scan_domain(repo_root, &sql_opts)?)
    } else {
        None
    };

    let multistack_scan = scan_multistack(repo_root).ok();

    if !apply {
        return Ok((scan, diff, sql_scan, None));
    }

    let now = Utc::now();
    let placeholder_hash: RevHash = "00000000".parse()?;
    let mut summary = IngestionApplySummary::default();

    let (mut object_lookup, objects_created, objects_updated) = upsert_domain_objects(
        store,
        existing,
        sql_scan.as_ref(),
        &table_endpoints,
        now,
        &placeholder_hash,
    )?;
    summary.objects_created = objects_created;
    summary.objects_updated = objects_updated;

    if let Some(ref ms) = multistack_scan {
        let ms_objects_created = materialize_multistack_objects(
            store,
            existing,
            &ms.entities,
            &mut object_lookup,
            now,
            &placeholder_hash,
        )?;
        summary.objects_created += ms_objects_created;
    }

    let active_design = if existing.manifest.scanners.design.enabled {
        let design_cfg = &existing.manifest.scanners.design;
        if let Ok(Some(mut design)) = scan_design_contract(
            repo_root,
            &design_cfg.extra_css_paths,
            &existing.manifest.scanners.nextjs.exclude,
            nextjs_opts.max_file_bytes,
        ) {
            if let Some(prev) = &existing.design {
                design
                    .canonical_glossary
                    .clone_from(&prev.canonical_glossary);
                design.anti_patterns.clone_from(&prev.anti_patterns);
                design
                    .approved_registries
                    .clone_from(&prev.approved_registries);
                design
                    .expressiveness_by_zone
                    .clone_from(&prev.expressiveness_by_zone);
                design.motion_profile.clone_from(&prev.motion_profile);
                design.art_direction.clone_from(&prev.art_direction);
                if design.theme_summary.trim().is_empty() && !prev.theme_summary.trim().is_empty() {
                    design.theme_summary.clone_from(&prev.theme_summary);
                }
            }
            design.normalize();
            let _ = design.refresh_rev_hash();
            summary.design_tokens_extracted = design.tokens.len();
            let should_save = existing
                .design
                .as_ref()
                .is_none_or(|prev| prev.rev_hash != design.rev_hash);
            if should_save {
                store.save_design(&mut design)?;
            }
            Some(design)
        } else {
            existing.design.clone()
        }
    } else {
        existing.design.clone()
    };

    let glossary_rules = active_design
        .as_ref()
        .map_or_else(Vec::new, parse_design_glossary_rules);

    let mut surface_outcome = upsert_surfaces(
        store,
        &existing.surfaces,
        &scan,
        &object_lookup,
        advanced_scan.as_ref(),
        &glossary_rules,
        now,
        &placeholder_hash,
    )?;
    summary.surfaces_created = surface_outcome.created;
    summary.surfaces_updated = surface_outcome.updated;
    summary.surfaces_unchanged = surface_outcome.unchanged;
    summary.edges_wired = surface_outcome.edges_wired;
    summary.server_actions_audited = server_actions_audited;
    summary.overlay_routes_attached = surface_outcome.overlay_routes_attached;

    if scan.surfaces.is_empty() {
        if let Some(ref ms) = multistack_scan {
            let ms_surfaces_created = materialize_multistack_surfaces(
                store,
                &existing.surfaces,
                &ms.routes,
                &mut surface_outcome.saved,
                now,
                &placeholder_hash,
            )?;
            summary.surfaces_created += ms_surfaces_created;
        }
    }

    summary.layout_placed = auto_layout_new_surfaces(
        store,
        &existing.layout,
        &existing.surfaces,
        &surface_outcome.saved,
    )?;

    if let Some(sql_res) = sql_scan.as_ref() {
        summary.roles_proposed = quarantine_persona_drafts(store, existing, sql_res, now)?;
    }

    if let Ok(discovered_adrs) = scan_adr_decisions(
        repo_root,
        &existing.manifest.scanners.nextjs.exclude,
        nextjs_opts.max_file_bytes,
    ) {
        let (dc, du) =
            upsert_adr_decisions(store, existing, &discovered_adrs, now, &placeholder_hash)?;
        summary.decisions_created = dc;
        summary.decisions_updated = du;
    }

    let known_routes: BTreeSet<String> = surface_outcome
        .saved
        .values()
        .filter_map(|s| s.code_binding.as_ref().map(|b| b.route_pattern.clone()))
        .collect();
    let route_to_id: BTreeMap<String, SurfaceId> = surface_outcome
        .saved
        .values()
        .filter_map(|s| {
            s.code_binding
                .as_ref()
                .map(|b| (b.route_pattern.clone(), s.id.clone()))
        })
        .collect();
    if let Ok(discovered_scenarios) = scan_e2e_scenarios(
        repo_root,
        &known_routes,
        &existing.manifest.scanners.nextjs.exclude,
        nextjs_opts.max_file_bytes,
    ) {
        let (sc, su) = upsert_e2e_scenarios(
            store,
            existing,
            &discovered_scenarios,
            &route_to_id,
            now,
            &placeholder_hash,
        )?;
        summary.scenarios_created = sc;
        summary.scenarios_updated = su;
    }

    Ok((scan, diff, sql_scan, Some(summary)))
}

/// Recomputes and persists `DomainObject.rls_matrix` entries for a single newly created persona
/// across all objects that carry `raw_policies`.
///
/// Existing entries are left untouched when `compute_rls_for_role` returns `None`.
pub fn hydrate_objects_for_persona(
    store: &RepoStore,
    persona: &Persona,
) -> Result<usize, ServerError> {
    let snapshot = store.load_snapshot()?;
    let now = Utc::now();
    let mut updated_count = 0_usize;

    for mut obj in snapshot.objects.into_values() {
        if obj.raw_policies.is_empty() {
            continue;
        }
        if let Some(perms) = compute_rls_for_role(&persona.role, &obj.raw_policies) {
            if obj.rls_matrix.get(&persona.id).copied() != Some(perms) {
                obj.rls_matrix.insert(persona.id.clone(), perms);
                obj.updated_at = now;
                store.save_object(&mut obj)?;
                updated_count += 1;
            }
        }
    }

    Ok(updated_count)
}

#[derive(Default)]
struct TableEndpointData {
    endpoints: BTreeSet<String>,
    audits: BTreeSet<ApiEndpointAudit>,
}

fn collect_table_endpoints(
    repo_root: &std::path::Path,
    nextjs_opts: &ScanOptions,
) -> Result<BTreeMap<String, TableEndpointData>, ServerError> {
    let discovered = scan_api_endpoints(repo_root, nextjs_opts)?;
    let mut map: BTreeMap<String, TableEndpointData> = BTreeMap::new();
    for ep in discovered {
        let formatted = format!("{} {}", ep.method, ep.path);
        let audit = ApiEndpointAudit {
            method: ep.method,
            path: ep.path,
            source_file: ep.source_file.as_str().to_owned(),
            auth_guard: ep.auth_guard,
            uses_admin_client: ep.uses_admin_client,
            is_public_webhook: ep.is_public_webhook,
        };
        for table in ep.tables {
            let key = normalize_table_key(&table);
            if !key.is_empty() {
                let entry = map.entry(key).or_default();
                entry.endpoints.insert(formatted.clone());
                entry.audits.insert(audit.clone());
            }
        }
    }
    Ok(map)
}

fn merge_server_action_audits(
    repo_root: &std::path::Path,
    nextjs_opts: &ScanOptions,
    advanced: &NextjsAdvancedSummary,
    map: &mut BTreeMap<String, TableEndpointData>,
) -> Result<usize, ServerError> {
    if advanced.server_actions.is_empty() {
        return Ok(0);
    }

    let unique_files: Vec<routeloom_model::RelativePath> = advanced
        .server_actions
        .iter()
        .map(|a| a.source_file.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let audits_by_file = audit_source_files_security(repo_root, &unique_files, nextjs_opts)?;
    let mut actions_audited = 0_usize;

    for action in &advanced.server_actions {
        let Some(file_audit) = audits_by_file.get(&action.source_file) else {
            continue;
        };
        if file_audit.tables.is_empty() {
            continue;
        }
        let path = format!("ACTION {}", action.name);
        let audit = ApiEndpointAudit {
            method: "ACTION".to_owned(),
            path: path.clone(),
            source_file: action.source_file.as_str().to_owned(),
            auth_guard: file_audit.auth_guard.clone(),
            uses_admin_client: file_audit.uses_admin_client,
            is_public_webhook: false,
        };
        let mut attached = false;
        for table in &file_audit.tables {
            let key = normalize_table_key(table);
            if !key.is_empty() {
                let entry = map.entry(key).or_default();
                entry.endpoints.insert(path.clone());
                entry.audits.insert(audit.clone());
                attached = true;
            }
        }
        if attached {
            actions_audited += 1;
        }
    }

    Ok(actions_audited)
}

fn collect_route_overlays(advanced: &NextjsAdvancedSummary) -> BTreeMap<String, BTreeSet<String>> {
    let mut overlays: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for parallel in &advanced.parallel_routes {
        overlays
            .entry(parallel.parent_route.clone())
            .or_default()
            .insert(parallel.slot.clone());
    }
    for intercept in &advanced.intercepting_routes {
        let label = match &intercept.slot {
            Some(slot) => format!("{slot}/{}", intercept.segment),
            None => intercept.segment.clone(),
        };
        overlays
            .entry(intercept.owner_route.clone())
            .or_default()
            .insert(label);
    }
    overlays
}

fn apply_overlay_signals(
    surface: &mut Surface,
    labels: Option<&BTreeSet<String>>,
) -> (usize, bool) {
    let desired: Vec<SurfaceSignal> = labels
        .into_iter()
        .flatten()
        .map(|label| SurfaceSignal {
            id: format!("overlay:{label}"),
            source: "nextjs-advanced".to_owned(),
            severity: "info".to_owned(),
            summary: format!("Next.js overlay route {label}"),
            count: 1,
        })
        .collect();

    let prev: Vec<SurfaceSignal> = surface
        .signals
        .iter()
        .filter(|s| s.source == "nextjs-advanced")
        .cloned()
        .collect();
    if prev == desired {
        return (desired.len(), false);
    }
    surface.signals.retain(|s| s.source != "nextjs-advanced");
    surface.signals.extend(desired.iter().cloned());
    surface.signals.sort();
    (desired.len(), true)
}

fn apply_complexity_signals(surface: &mut Surface, warnings: &[String]) -> bool {
    let desired: Vec<SurfaceSignal> = warnings
        .iter()
        .enumerate()
        .map(|(idx, msg)| SurfaceSignal {
            id: format!("complexity:{idx}"),
            source: "scanner-complexity".to_owned(),
            severity: "warning".to_owned(),
            summary: msg.clone(),
            count: 1,
        })
        .collect();
    let prev: Vec<SurfaceSignal> = surface
        .signals
        .iter()
        .filter(|s| s.source == "scanner-complexity")
        .cloned()
        .collect();
    if prev == desired {
        return false;
    }
    surface.signals.retain(|s| s.source != "scanner-complexity");
    surface.signals.extend(desired);
    surface.signals.sort();
    true
}

fn slugify_glossary_term(term: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in term.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            slug.push(lower);
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "term".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn apply_glossary_signals(
    surface: &mut Surface,
    ui_texts: &[String],
    rules: &[GlossaryRule],
) -> bool {
    let desired: Vec<SurfaceSignal> = find_glossary_violations(ui_texts, rules)
        .into_iter()
        .map(|v| {
            let summary = match v.replacement {
                Some(rep) => format!(
                    "Terme banni « {} » → utiliser « {rep} » ({})",
                    v.banned, v.sample
                ),
                None => format!("Terme banni « {} » ({})", v.banned, v.sample),
            };
            SurfaceSignal {
                id: format!("glossary:{}", slugify_glossary_term(&v.banned)),
                source: "design-glossary".to_owned(),
                severity: "warning".to_owned(),
                summary,
                count: u32::try_from(v.count).unwrap_or(u32::MAX),
            }
        })
        .collect();
    let prev: Vec<SurfaceSignal> = surface
        .signals
        .iter()
        .filter(|s| s.source == "design-glossary")
        .cloned()
        .collect();
    if prev == desired {
        return false;
    }
    surface.signals.retain(|s| s.source != "design-glossary");
    surface.signals.extend(desired);
    surface.signals.sort();
    true
}

fn upsert_domain_objects(
    store: &RepoStore,
    existing: &RepoSnapshot,
    sql_scan: Option<&SqlScanResult>,
    table_endpoints: &BTreeMap<String, TableEndpointData>,
    now: DateTime<Utc>,
    placeholder_hash: &RevHash,
) -> Result<(BTreeMap<String, ObjectId>, usize, usize), ServerError> {
    let mut object_lookup: BTreeMap<String, ObjectId> = BTreeMap::new();
    let mut existing_by_table: BTreeMap<String, ObjectId> = BTreeMap::new();
    let mut existing_by_name: BTreeMap<String, ObjectId> = BTreeMap::new();

    for obj in existing.objects.values() {
        let name_key = normalize_table_key(&obj.name);
        if !name_key.is_empty() {
            object_lookup.insert(name_key.clone(), obj.id.clone());
            existing_by_name.insert(name_key, obj.id.clone());
        }
        if let Some(table_name) = &obj.table_name {
            let table_key = normalize_table_key(table_name);
            if !table_key.is_empty() {
                object_lookup.insert(table_key.clone(), obj.id.clone());
                existing_by_table.insert(table_key, obj.id.clone());
            }
        }
    }

    let Some(sql_res) = sql_scan else {
        return Ok((object_lookup, 0, 0));
    };

    let mut created = 0_usize;
    let mut updated = 0_usize;

    for disc in &sql_res.objects {
        let table_key = normalize_table_key(&disc.table_name);
        let display_key = normalize_table_key(&disc.display_name);
        let matched_id = existing_by_table
            .get(&table_key)
            .or_else(|| existing_by_name.get(&table_key))
            .or_else(|| existing_by_name.get(&display_key))
            .cloned();

        let raw_policies: Vec<SqlPolicySummary> =
            disc.policies.iter().map(to_policy_summary).collect();
        let discovered_eps = table_endpoints.get(&table_key);

        if let Some(id) = matched_id {
            let before = existing.objects[&id].clone();
            let mut obj = before.clone();
            obj.table_name = Some(disc.table_name.clone());
            obj.rls_enabled = Some(disc.rls_enabled);
            obj.fields.clone_from(&disc.fields);
            obj.raw_policies = raw_policies;
            if let Some(ep_data) = discovered_eps {
                obj.endpoints.extend(ep_data.endpoints.iter().cloned());
                obj.endpoint_audits = ep_data.audits.iter().cloned().collect();
            }
            hydrate_rls_for_all_personas(&mut obj, &existing.personas);

            if object_changed(&before, &obj) {
                obj.updated_at = now;
                store.save_object(&mut obj)?;
                updated += 1;
            }
            register_object_lookup(&mut object_lookup, &obj);
        } else {
            let mut obj = DomainObject {
                id: ObjectId::generate(),
                name: disc.display_name.clone(),
                description: format!("Discovered table `{}`", disc.table_name),
                table_name: Some(disc.table_name.clone()),
                rls_enabled: Some(disc.rls_enabled),
                created_at: now,
                updated_at: now,
                rev_hash: placeholder_hash.clone(),
                endpoints: discovered_eps
                    .map_or_default(|eps| eps.endpoints.iter().cloned().collect()),
                fields: disc.fields.clone(),
                raw_policies,
                endpoint_audits: discovered_eps
                    .map_or_default(|eps| eps.audits.iter().cloned().collect()),
                rls_matrix: BTreeMap::new(),
                validated_refs: BTreeMap::new(),
                lifecycle: None,
            };
            hydrate_rls_for_all_personas(&mut obj, &existing.personas);
            store.save_object(&mut obj)?;
            created += 1;
            register_object_lookup(&mut object_lookup, &obj);
        }
    }

    Ok((object_lookup, created, updated))
}

fn register_object_lookup(lookup: &mut BTreeMap<String, ObjectId>, obj: &DomainObject) {
    let name_key = normalize_table_key(&obj.name);
    if !name_key.is_empty() {
        lookup.insert(name_key, obj.id.clone());
    }
    if let Some(table_name) = &obj.table_name {
        let table_key = normalize_table_key(table_name);
        if !table_key.is_empty() {
            lookup.insert(table_key, obj.id.clone());
        }
    }
}

fn hydrate_rls_for_all_personas(
    obj: &mut DomainObject,
    personas: &BTreeMap<routeloom_model::PersonaId, Persona>,
) {
    for persona in personas.values() {
        if let Some(perms) = compute_rls_for_role(&persona.role, &obj.raw_policies) {
            obj.rls_matrix.insert(persona.id.clone(), perms);
        }
    }
}

fn object_changed(before: &DomainObject, after: &DomainObject) -> bool {
    let mut b = before.clone();
    let mut a = after.clone();
    b.normalize();
    a.normalize();
    b.table_name != a.table_name
        || b.rls_enabled != a.rls_enabled
        || b.fields != a.fields
        || b.raw_policies != a.raw_policies
        || b.endpoints != a.endpoints
        || b.endpoint_audits != a.endpoint_audits
        || b.rls_matrix != a.rls_matrix
}

fn to_policy_summary(policy: &DiscoveredRlsPolicy) -> SqlPolicySummary {
    SqlPolicySummary {
        name: policy.name.clone(),
        sql_roles: policy.sql_roles.clone(),
        app_roles: policy.app_roles.clone(),
        commands: policy.commands,
    }
}

struct UpsertSurfacesOutcome {
    saved: BTreeMap<SurfaceId, Surface>,
    created: usize,
    updated: usize,
    unchanged: usize,
    edges_wired: usize,
    overlay_routes_attached: usize,
}

fn build_updated_surface(
    existing_surface: &Surface,
    discovered: &routeloom_ports::DiscoveredSurface,
    binding: CodeBinding,
    resolved_object_refs: Vec<ObjectId>,
    resolved_direct_refs: Vec<ObjectId>,
) -> (Surface, bool) {
    let mut surface = existing_surface.clone();
    let mut prev_object_refs = existing_surface.object_refs.clone();
    prev_object_refs.sort();
    prev_object_refs.dedup();
    let mut prev_direct_refs = existing_surface.direct_object_refs.clone();
    prev_direct_refs.sort();
    prev_direct_refs.dedup();

    surface.code_binding = Some(binding);
    surface.status = SurfaceStatus::Existing;
    if discovered.channel.is_some() {
        surface.channel = discovered.channel;
    }
    if discovered.zone.is_some() {
        surface.zone.clone_from(&discovered.zone);
    }
    surface.external_entry = discovered.external_entry;
    surface.states = merge_surface_states(&existing_surface.states, &discovered.states);
    surface.object_refs = resolved_object_refs;
    surface.direct_object_refs = resolved_direct_refs;

    let changed = existing_surface.code_binding != surface.code_binding
        || existing_surface.status != surface.status
        || existing_surface.channel != surface.channel
        || existing_surface.zone != surface.zone
        || existing_surface.external_entry != surface.external_entry
        || existing_surface.states != surface.states
        || prev_object_refs != surface.object_refs
        || prev_direct_refs != surface.direct_object_refs;

    (surface, changed)
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn upsert_surfaces(
    store: &RepoStore,
    existing: &BTreeMap<SurfaceId, Surface>,
    scan: &ScanResult,
    object_lookup: &BTreeMap<String, ObjectId>,
    advanced_scan: Option<&NextjsAdvancedSummary>,
    glossary_rules: &[GlossaryRule],
    now: DateTime<Utc>,
    placeholder_hash: &RevHash,
) -> Result<UpsertSurfacesOutcome, ServerError> {
    let route_overlays = advanced_scan.map_or_else(BTreeMap::new, collect_route_overlays);
    let mut by_route: BTreeMap<String, SurfaceId> = BTreeMap::new();
    let mut by_entry: BTreeMap<String, SurfaceId> = BTreeMap::new();
    for surface in existing.values() {
        if let Some(binding) = &surface.code_binding {
            by_route.insert(binding.route_pattern.clone(), surface.id.clone());
            by_entry.insert(binding.entry_file.as_str().to_owned(), surface.id.clone());
        }
    }

    let mut working: BTreeMap<SurfaceId, (Surface, bool, bool)> = BTreeMap::new();
    let mut route_to_id = by_route.clone();
    let mut created = 0_usize;

    for discovered in &scan.surfaces {
        let matched_id = by_route
            .get(&discovered.route_pattern)
            .or_else(|| by_entry.get(discovered.entry_file.as_str()))
            .cloned();

        let binding = CodeBinding {
            route_pattern: discovered.route_pattern.clone(),
            entry_file: discovered.entry_file.clone(),
            fingerprint: discovered.fingerprint.clone(),
            origin: discovered.origin,
            confidence: discovered.confidence,
        };

        let resolved_object_refs = resolve_object_hints(&discovered.object_hints, object_lookup);
        let resolved_direct_refs =
            resolve_object_hints(&discovered.direct_object_hints, object_lookup);

        if let Some(id) = matched_id {
            let (surface, changed) = build_updated_surface(
                &existing[&id],
                discovered,
                binding,
                resolved_object_refs,
                resolved_direct_refs,
            );
            route_to_id.insert(discovered.route_pattern.clone(), id.clone());
            working.insert(id, (surface, false, changed));
        } else {
            let id = SurfaceId::generate();
            created += 1;
            let surface = Surface {
                id: id.clone(),
                title: discovered.title.clone(),
                summary: format!("Discovered route `{}`", discovered.route_pattern),
                kind: discovered.kind,
                channel: discovered.channel,
                fidelity: Fidelity::LiveMockup,
                status: SurfaceStatus::Existing,
                archetype: None,
                zone: discovered.zone.clone(),
                external_entry: discovered.external_entry,
                object_refs: resolved_object_refs,
                direct_object_refs: resolved_direct_refs,
                replaces_surface_id: None,
                code_binding: Some(binding),
                states: discovered.states.clone(),
                edges: Vec::new(),
                signals: Vec::new(),
                dom_probe_findings: Vec::new(),
                wireframe: None,
                validated_refs: BTreeMap::new(),
                created_at: now,
                updated_at: now,
                rev_hash: placeholder_hash.clone(),
            };
            route_to_id.insert(discovered.route_pattern.clone(), id.clone());
            working.insert(id, (surface, true, true));
        }
    }

    let mut edges_wired = 0_usize;
    let mut overlay_routes_attached = 0_usize;
    for discovered in &scan.surfaces {
        let Some(src_id) = route_to_id.get(&discovered.route_pattern).cloned() else {
            continue;
        };
        let Some((surface, _is_new, changed)) = working.get_mut(&src_id) else {
            continue;
        };
        let (wired, edge_changed) = wire_surface_edges(
            &src_id,
            &discovered.route_pattern,
            &discovered.edges,
            &route_to_id,
            surface,
        );
        let (ov_count, ov_changed) =
            apply_overlay_signals(surface, route_overlays.get(&discovered.route_pattern));
        let complexity_changed = apply_complexity_signals(surface, &discovered.complexity_warnings);
        let glossary_changed =
            apply_glossary_signals(surface, &discovered.ui_texts, glossary_rules);
        edges_wired += wired;
        overlay_routes_attached += ov_count;
        *changed |= edge_changed || ov_changed || complexity_changed || glossary_changed;
    }

    let mut saved: BTreeMap<SurfaceId, Surface> = BTreeMap::new();
    let mut updated = 0_usize;
    let mut unchanged = 0_usize;
    for (mut surface, is_new, changed) in working.into_values() {
        if is_new {
            store.save_surface(&mut surface)?;
        } else if changed {
            surface.updated_at = now;
            store.save_surface(&mut surface)?;
            updated += 1;
        } else {
            unchanged += 1;
        }
        saved.insert(surface.id.clone(), surface);
    }

    Ok(UpsertSurfacesOutcome {
        saved,
        created,
        updated,
        unchanged,
        edges_wired,
        overlay_routes_attached,
    })
}

fn resolve_object_hints(
    hints: &[String],
    object_lookup: &BTreeMap<String, ObjectId>,
) -> Vec<ObjectId> {
    let mut refs: BTreeSet<ObjectId> = BTreeSet::new();
    for hint in hints {
        let key = normalize_table_key(hint);
        if let Some(id) = object_lookup.get(&key) {
            refs.insert(id.clone());
        }
    }
    refs.into_iter().collect()
}

const fn merge_state_coverage(existing: StateCoverage, discovered: StateCoverage) -> StateCoverage {
    match discovered {
        StateCoverage::Missing => existing,
        StateCoverage::Draft if matches!(existing, StateCoverage::Covered) => existing,
        StateCoverage::Na if matches!(existing, StateCoverage::Covered | StateCoverage::Draft) => {
            existing
        }
        StateCoverage::Draft | StateCoverage::Covered | StateCoverage::Na => discovered,
    }
}

const fn merge_surface_states(
    existing: &SurfaceStates,
    discovered: &SurfaceStates,
) -> SurfaceStates {
    SurfaceStates {
        normal: merge_state_coverage(existing.normal, discovered.normal),
        empty: merge_state_coverage(existing.empty, discovered.empty),
        loading: merge_state_coverage(existing.loading, discovered.loading),
        error: merge_state_coverage(existing.error, discovered.error),
        unauthorized: merge_state_coverage(existing.unauthorized, discovered.unauthorized),
    }
}

fn wire_surface_edges(
    src_id: &SurfaceId,
    discovered_route: &str,
    discovered_edges: &[DiscoveredEdge],
    route_to_id: &BTreeMap<String, SurfaceId>,
    surface: &mut Surface,
) -> (usize, bool) {
    let mut candidates: BTreeMap<(SurfaceId, EdgeKind), &DiscoveredEdge> = BTreeMap::new();
    let mut has_nav_target: BTreeSet<SurfaceId> = BTreeSet::new();

    for edge in discovered_edges {
        if edge.target_route == discovered_route {
            continue;
        }
        let Some(target_id) = route_to_id.get(&edge.target_route) else {
            continue;
        };
        if target_id == src_id {
            continue;
        }
        if edge.kind == EdgeKind::Navigation {
            has_nav_target.insert(target_id.clone());
            candidates.remove(&(target_id.clone(), EdgeKind::NavigationChrome));
        } else if edge.kind == EdgeKind::NavigationChrome && has_nav_target.contains(target_id) {
            continue;
        }
        candidates
            .entry((target_id.clone(), edge.kind))
            .or_insert(edge);
    }

    let mut wired = 0_usize;
    let mut changed = false;

    for ((target_id, kind), edge) in candidates {
        if kind == EdgeKind::Navigation {
            let before_len = surface.edges.len();
            surface
                .edges
                .retain(|e| !(e.target_id == target_id && e.kind == EdgeKind::NavigationChrome));
            if surface.edges.len() != before_len {
                changed = true;
            }
        } else if kind == EdgeKind::NavigationChrome
            && surface
                .edges
                .iter()
                .any(|e| e.target_id == target_id && e.kind == EdgeKind::Navigation)
        {
            continue;
        }

        let exists = surface
            .edges
            .iter()
            .any(|e| e.target_id == target_id && e.kind == kind);
        if !exists {
            surface.edges.push(SurfaceEdge {
                target_id,
                kind,
                trigger: edge.trigger.clone(),
                from_state: None,
                to_state: None,
                preserves_context: None,
            });
            wired += 1;
            changed = true;
        }
    }

    (wired, changed)
}

fn auto_layout_new_surfaces(
    store: &RepoStore,
    existing_layout: &CanvasLayout,
    existing_surfaces: &BTreeMap<SurfaceId, Surface>,
    working_surfaces: &BTreeMap<SurfaceId, Surface>,
) -> Result<usize, ServerError> {
    let mut layout = existing_layout.clone();
    let mut grouped: BTreeMap<String, Vec<&Surface>> = BTreeMap::new();

    for surface in working_surfaces.values() {
        if surface.status == SurfaceStatus::Deprecated {
            continue;
        }
        let eid = EntityId::from(surface.id.clone());
        if layout.nodes.contains_key(&eid) {
            continue;
        }
        let zone_key = surface
            .zone
            .as_deref()
            .map(str::trim)
            .filter(|z| !z.is_empty())
            .unwrap_or("unassigned")
            .to_owned();
        grouped.entry(zone_key).or_default().push(surface);
    }

    for (id, surface) in existing_surfaces {
        if working_surfaces.contains_key(id) || surface.status == SurfaceStatus::Deprecated {
            continue;
        }
        let eid = EntityId::from(surface.id.clone());
        if layout.nodes.contains_key(&eid) {
            continue;
        }
        let zone_key = surface
            .zone
            .as_deref()
            .map(str::trim)
            .filter(|z| !z.is_empty())
            .unwrap_or("unassigned")
            .to_owned();
        grouped.entry(zone_key).or_default().push(surface);
    }

    if grouped.is_empty() {
        return Ok(0);
    }

    let mut cursor_y = if layout.nodes.is_empty() {
        0.0
    } else {
        layout
            .nodes
            .values()
            .map(|n| n.y)
            .fold(f64::NEG_INFINITY, f64::max)
            + LAYOUT_DY
            + LAYOUT_ZONE_GAP
    };

    let mut placed = 0_usize;
    for mut surfaces in grouped.into_values() {
        surfaces.sort_by(|a, b| {
            let a_route = a
                .code_binding
                .as_ref()
                .map_or("", |cb| cb.route_pattern.as_str());
            let b_route = b
                .code_binding
                .as_ref()
                .map_or("", |cb| cb.route_pattern.as_str());
            a_route
                .cmp(b_route)
                .then_with(|| a.title.cmp(&b.title))
                .then_with(|| a.id.cmp(&b.id))
        });

        let count = surfaces.len();
        for (idx, surface) in surfaces.into_iter().enumerate() {
            let col = idx % CARDS_PER_ROW;
            let row = idx / CARDS_PER_ROW;
            layout.nodes.insert(
                EntityId::from(surface.id.clone()),
                CanvasNodeLayout {
                    x: usize_to_f64(col) * LAYOUT_DX,
                    y: cursor_y + usize_to_f64(row) * LAYOUT_DY,
                    collapsed: true,
                    group: surface.zone.clone(),
                },
            );
            placed += 1;
        }

        let rows = count.div_ceil(CARDS_PER_ROW);
        cursor_y += usize_to_f64(rows) * LAYOUT_DY + LAYOUT_ZONE_GAP;
    }

    if placed > 0 {
        store.save_layout(&layout)?;
    }

    Ok(placed)
}

fn quarantine_persona_drafts(
    store: &RepoStore,
    existing: &RepoSnapshot,
    sql_scan: &SqlScanResult,
    now: DateTime<Utc>,
) -> Result<usize, ServerError> {
    let mut known_roles: BTreeSet<String> = existing
        .personas
        .values()
        .map(|p| p.role.trim().to_ascii_lowercase())
        .filter(|r| !r.is_empty())
        .collect();

    for loaded in existing.proposals.values() {
        if loaded.proposal.state != ProposalState::Pending {
            continue;
        }
        if let ProposalPatch::CreatePersona { role, .. } = &loaded.proposal.patch {
            let key = role.trim().to_ascii_lowercase();
            if !key.is_empty() {
                known_roles.insert(key);
            }
        }
    }

    let mut proposed = 0_usize;
    for disc_role in &sql_scan.roles {
        let key = disc_role.role.trim().to_ascii_lowercase();
        if key.is_empty() || !known_roles.insert(key) {
            continue;
        }

        let proposal = Proposal {
            id: ProposalId::generate(),
            author: "scanner-sql".to_owned(),
            lens: ProposalLens::Security,
            kind: ProposalKind::PersonaDraft,
            title: format!("Persona draft: {}", disc_role.display_name),
            rationale: format!(
                "Role `{}` discovered by static SQL/TypeScript scan.",
                disc_role.role
            ),
            state: ProposalState::Pending,
            rejection_reason: None,
            created_at: now,
            target_ref: ProposalTargetRef::default(),
            patch: ProposalPatch::CreatePersona {
                name: disc_role.display_name.clone(),
                role: disc_role.role.clone(),
                plan: String::new(),
                context: format!("Detected in: {}", disc_role.sources.join(", ")),
            },
        };
        store.save_local_proposal(&proposal)?;
        proposed += 1;
    }

    Ok(proposed)
}

fn materialize_multistack_objects(
    store: &RepoStore,
    existing: &RepoSnapshot,
    entities: &[MultistackEntity],
    object_lookup: &mut BTreeMap<String, ObjectId>,
    now: DateTime<Utc>,
    placeholder_hash: &RevHash,
) -> Result<usize, ServerError> {
    let mut created = 0_usize;

    for entity in entities {
        if !matches!(
            entity.stack,
            MultistackKind::Prisma | MultistackKind::Drizzle
        ) {
            continue;
        }
        let name_key = normalize_table_key(&entity.name);
        let table_key = entity
            .table_name
            .as_deref()
            .map(normalize_table_key)
            .filter(|k| !k.is_empty());

        let already_exists = (!name_key.is_empty() && object_lookup.contains_key(&name_key))
            || table_key
                .as_ref()
                .is_some_and(|tk| object_lookup.contains_key(tk))
            || existing.objects.values().any(|obj| {
                normalize_table_key(&obj.name) == name_key
                    || obj.table_name.as_deref().is_some_and(|t| {
                        let existing_tk = normalize_table_key(t);
                        existing_tk == name_key
                            || table_key.as_deref() == Some(existing_tk.as_str())
                    })
            });
        if already_exists {
            continue;
        }

        let stack_label = match entity.stack {
            MultistackKind::Prisma => "Prisma",
            MultistackKind::Drizzle => "Drizzle",
            _ => "schema",
        };
        let fields: Vec<ObjectField> = entity
            .fields
            .iter()
            .filter(|f| !f.trim().is_empty())
            .map(|f| ObjectField {
                name: f.trim().to_owned(),
                field_type: "unknown".to_owned(),
                required: false,
                notes: format!(
                    "Discovered via {stack_label} schema ({})",
                    entity.source_file
                ),
            })
            .collect();

        let mut obj = DomainObject {
            id: ObjectId::generate(),
            name: entity.name.clone(),
            description: format!(
                "Discovered {stack_label} model `{}` ({})",
                entity.name, entity.source_file
            ),
            table_name: entity.table_name.clone(),
            rls_enabled: None,
            created_at: now,
            updated_at: now,
            rev_hash: placeholder_hash.clone(),
            endpoints: Vec::new(),
            fields,
            raw_policies: Vec::new(),
            endpoint_audits: Vec::new(),
            rls_matrix: BTreeMap::new(),
            validated_refs: BTreeMap::new(),
            lifecycle: None,
        };
        store.save_object(&mut obj)?;
        register_object_lookup(object_lookup, &obj);
        created += 1;
    }

    Ok(created)
}

fn materialize_multistack_surfaces(
    store: &RepoStore,
    existing: &BTreeMap<SurfaceId, Surface>,
    routes: &[MultistackRoute],
    saved: &mut BTreeMap<SurfaceId, Surface>,
    now: DateTime<Utc>,
    placeholder_hash: &RevHash,
) -> Result<usize, ServerError> {
    let mut known_routes: BTreeSet<String> = existing
        .values()
        .chain(saved.values())
        .filter_map(|s| s.code_binding.as_ref().map(|b| b.route_pattern.clone()))
        .collect();
    let mut created = 0_usize;

    for route in routes {
        if !matches!(
            route.stack,
            MultistackKind::ViteReactRouter | MultistackKind::SvelteKit | MultistackKind::Nuxt
        ) {
            continue;
        }
        let pattern = if route.path.trim().is_empty() {
            "/".to_owned()
        } else {
            route.path.trim().to_owned()
        };
        if !known_routes.insert(pattern.clone()) {
            continue;
        }
        let Ok(entry_file) = RelativePath::try_from(route.source_file.clone()) else {
            continue;
        };
        let stack_label = match route.stack {
            MultistackKind::ViteReactRouter => "vite-react-router",
            MultistackKind::SvelteKit => "sveltekit",
            MultistackKind::Nuxt => "nuxt",
            _ => "multistack",
        };
        let mut surface = Surface {
            id: SurfaceId::generate(),
            title: title_from_route_pattern(&pattern),
            summary: format!("Discovered {stack_label} route `{pattern}`"),
            kind: SurfaceKind::Page,
            channel: None,
            fidelity: Fidelity::LiveMockup,
            status: SurfaceStatus::Existing,
            archetype: None,
            zone: zone_from_route_pattern(&pattern),
            external_entry: pattern == "/",
            object_refs: Vec::new(),
            direct_object_refs: Vec::new(),
            replaces_surface_id: None,
            code_binding: Some(CodeBinding {
                route_pattern: pattern.clone(),
                entry_file,
                fingerprint: format!("{stack_label}:{pattern}"),
                origin: BindingOrigin::Manual,
                confidence: BindingConfidence::Heuristic,
            }),
            states: SurfaceStates::default(),
            edges: Vec::new(),
            signals: vec![SurfaceSignal {
                id: format!("multistack:{stack_label}"),
                source: "scanner-multistack".to_owned(),
                severity: "info".to_owned(),
                summary: format!("Discovered via {stack_label} scanner"),
                count: 1,
            }],
            dom_probe_findings: Vec::new(),
            wireframe: None,
            validated_refs: BTreeMap::new(),
            created_at: now,
            updated_at: now,
            rev_hash: placeholder_hash.clone(),
        };
        store.save_surface(&mut surface)?;
        saved.insert(surface.id.clone(), surface);
        created += 1;
    }

    Ok(created)
}

fn title_from_route_pattern(route: &str) -> String {
    let trimmed = route.trim().trim_matches('/');
    if trimmed.is_empty() {
        return "Home".to_owned();
    }
    trimmed
        .split('/')
        .filter(|seg| !seg.is_empty())
        .map(|seg| {
            let mut chars = seg.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    let mut word = first.to_uppercase().to_string();
                    word.push_str(&chars.as_str().replace(['-', '_'], " "));
                    word
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn zone_from_route_pattern(route: &str) -> Option<String> {
    let first = route
        .trim()
        .trim_matches('/')
        .split('/')
        .find(|seg| !seg.is_empty() && !seg.starts_with(':') && !seg.starts_with('['))?;
    Some(first.to_ascii_lowercase())
}

fn normalize_table_key(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    trimmed
        .rsplit('.')
        .next()
        .map_or(trimmed.clone(), str::to_owned)
}

fn usize_to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

#[allow(clippy::too_many_lines)]
fn upsert_adr_decisions(
    store: &RepoStore,
    existing: &RepoSnapshot,
    discovered: &[DiscoveredDecision],
    now: DateTime<Utc>,
    placeholder_hash: &RevHash,
) -> Result<(usize, usize), ServerError> {
    if discovered.is_empty() {
        return Ok((0, 0));
    }

    let mut existing_by_code: BTreeMap<String, Decision> = BTreeMap::new();
    let mut code_to_id: BTreeMap<String, DecisionId> = BTreeMap::new();
    for dec in existing.decisions.values() {
        existing_by_code.insert(dec.code.to_ascii_uppercase(), dec.clone());
        code_to_id.insert(dec.code.to_ascii_uppercase(), dec.id.clone());
    }

    let mut working: BTreeMap<String, (Decision, bool)> = BTreeMap::new();
    for adr in discovered {
        let key = adr.code.to_ascii_uppercase();
        if let Some(prev) = existing_by_code.get(&key) {
            code_to_id.insert(key.clone(), prev.id.clone());
            // Never overwrite decisions edited/created by a human.
            if prev.origin != "scanner-adr" {
                working.insert(key, (prev.clone(), false));
                continue;
            }
            let mut next = prev.clone();
            next.title.clone_from(&adr.title);
            next.status = adr.status;
            next.statement.clone_from(&adr.statement);
            next.rationale.clone_from(&adr.rationale);
            next.alternatives_rejected
                .clone_from(&adr.alternatives_rejected);
            let changed = next.title != prev.title
                || next.status != prev.status
                || next.statement != prev.statement
                || next.rationale != prev.rationale
                || next.alternatives_rejected != prev.alternatives_rejected;
            working.insert(key, (next, changed));
        } else {
            let id = DecisionId::generate();
            code_to_id.insert(key.clone(), id.clone());
            let dec = Decision {
                id,
                code: adr.code.clone(),
                title: adr.title.clone(),
                status: adr.status,
                statement: adr.statement.clone(),
                rationale: adr.rationale.clone(),
                alternatives_rejected: adr.alternatives_rejected.clone(),
                superseded_by: None,
                depends_on: Vec::new(),
                origin: "scanner-adr".to_owned(),
                reviewed_by: None,
                created_at: now,
                updated_at: now,
                rev_hash: placeholder_hash.clone(),
                validated_refs: BTreeMap::new(),
            };
            working.insert(key, (dec, true));
        }
    }

    // Build cycle-free `depends_on` edges among scanner-managed ADR decisions.
    let mut adjacency: BTreeMap<DecisionId, BTreeSet<DecisionId>> = BTreeMap::new();
    for dec in existing.decisions.values() {
        adjacency
            .entry(dec.id.clone())
            .or_default()
            .extend(dec.depends_on.iter().cloned());
    }

    for adr in discovered {
        let key = adr.code.to_ascii_uppercase();
        let Some((dec, changed)) = working.get_mut(&key) else {
            continue;
        };
        if dec.origin != "scanner-adr" {
            continue;
        }
        let mut next_deps = Vec::new();
        for dep_code in &adr.depends_on_codes {
            let Some(target_id) = code_to_id.get(&dep_code.to_ascii_uppercase()) else {
                continue;
            };
            if *target_id == dec.id || decision_reaches(&adjacency, target_id, &dec.id) {
                continue;
            }
            adjacency
                .entry(dec.id.clone())
                .or_default()
                .insert(target_id.clone());
            next_deps.push(target_id.clone());
        }
        next_deps.sort();
        next_deps.dedup();
        if next_deps != dec.depends_on {
            dec.depends_on = next_deps;
            *changed = true;
        }
    }

    let mut created = 0_usize;
    let mut updated = 0_usize;
    for (key, (mut dec, changed)) in working {
        let is_new = !existing_by_code.contains_key(&key);
        if is_new {
            store.save_decision(&mut dec)?;
            created += 1;
        } else if changed {
            dec.updated_at = now;
            store.save_decision(&mut dec)?;
            updated += 1;
        }
    }

    Ok((created, updated))
}

fn decision_reaches(
    adjacency: &BTreeMap<DecisionId, BTreeSet<DecisionId>>,
    start: &DecisionId,
    goal: &DecisionId,
) -> bool {
    let mut visited = BTreeSet::new();
    let mut stack = vec![start.clone()];
    while let Some(cur) = stack.pop() {
        if cur == *goal {
            return true;
        }
        if !visited.insert(cur.clone()) {
            continue;
        }
        if let Some(neighbors) = adjacency.get(&cur) {
            for n in neighbors {
                stack.push(n.clone());
            }
        }
    }
    false
}

fn upsert_e2e_scenarios(
    store: &RepoStore,
    existing: &RepoSnapshot,
    discovered: &[DiscoveredScenario],
    route_to_id: &BTreeMap<String, SurfaceId>,
    now: DateTime<Utc>,
    placeholder_hash: &RevHash,
) -> Result<(usize, usize), ServerError> {
    let mut existing_by_code: BTreeMap<String, Scenario> = BTreeMap::new();
    for sc in existing.scenarios.values() {
        existing_by_code.insert(sc.code.to_ascii_uppercase(), sc.clone());
    }

    let mut created = 0_usize;
    let mut updated = 0_usize;

    for disc in discovered {
        let steps: Vec<ScenarioStep> = disc
            .steps
            .iter()
            .filter_map(|step| {
                let surface_id = route_to_id.get(&step.target_route)?.clone();
                Some(ScenarioStep {
                    surface_id,
                    state: SurfaceStateKey::Normal,
                    action: step.action.clone(),
                    expected_outcome: step.expected_outcome.clone(),
                    friction_note: None,
                })
            })
            .collect();
        if steps.is_empty() {
            continue;
        }

        let key = disc.code.to_ascii_uppercase();
        if let Some(prev) = existing_by_code.get(&key) {
            let mut next = prev.clone();
            next.title.clone_from(&disc.title);
            next.goal.clone_from(&disc.goal);
            next.steps = steps;
            if next.title != prev.title || next.goal != prev.goal || next.steps != prev.steps {
                next.updated_at = now;
                store.save_scenario(&mut next)?;
                updated += 1;
            }
        } else {
            let mut sc = Scenario {
                id: ScenarioId::generate(),
                code: disc.code.clone(),
                title: disc.title.clone(),
                goal: disc.goal.clone(),
                persona_id: None,
                created_at: now,
                updated_at: now,
                rev_hash: placeholder_hash.clone(),
                steps,
                validated_refs: BTreeMap::new(),
            };
            store.save_scenario(&mut sc)?;
            created += 1;
        }
    }

    Ok((created, updated))
}

#[cfg(test)]
mod tests {
    use super::{merge_state_coverage, run_full_ingestion, RepoStore};
    use routeloom_model::StateCoverage;

    #[test]
    fn merge_state_coverage_preserves_manual_edits() {
        // Scanner `Missing` never overwrites manual `Covered`, `Draft`, or `Na`.
        assert_eq!(
            merge_state_coverage(StateCoverage::Covered, StateCoverage::Missing),
            StateCoverage::Covered
        );
        assert_eq!(
            merge_state_coverage(StateCoverage::Draft, StateCoverage::Missing),
            StateCoverage::Draft
        );
        assert_eq!(
            merge_state_coverage(StateCoverage::Na, StateCoverage::Missing),
            StateCoverage::Na
        );

        // Scanner `Draft` or `Na` never downgrades manual `Covered`/`Draft`.
        assert_eq!(
            merge_state_coverage(StateCoverage::Covered, StateCoverage::Draft),
            StateCoverage::Covered
        );
        assert_eq!(
            merge_state_coverage(StateCoverage::Covered, StateCoverage::Na),
            StateCoverage::Covered
        );
        assert_eq!(
            merge_state_coverage(StateCoverage::Draft, StateCoverage::Na),
            StateCoverage::Draft
        );

        // Scanner `Covered`/`Na`/`Draft` upgrades `Missing`, and `Covered` upgrades `Draft`.
        assert_eq!(
            merge_state_coverage(StateCoverage::Missing, StateCoverage::Na),
            StateCoverage::Na
        );
        assert_eq!(
            merge_state_coverage(StateCoverage::Missing, StateCoverage::Covered),
            StateCoverage::Covered
        );
        assert_eq!(
            merge_state_coverage(StateCoverage::Draft, StateCoverage::Covered),
            StateCoverage::Covered
        );
    }

    #[test]
    fn ingests_adr_decisions_and_e2e_scenarios_idempotently() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("src/app");
        let adr = dir.path().join("docs/adr");
        let e2e = dir.path().join("tests/e2e");
        std::fs::create_dir_all(app.join("items")).unwrap();
        std::fs::create_dir_all(&adr).unwrap();
        std::fs::create_dir_all(&e2e).unwrap();
        std::fs::write(
            app.join("page.tsx"),
            "export default function Home() { return <main>Home</main>; }",
        )
        .unwrap();
        std::fs::write(
            app.join("items/page.tsx"),
            "export default function Items() { return <main>Items</main>; }",
        )
        .unwrap();
        std::fs::write(
            adr.join("0001-local-first.md"),
            "# ADR 0001 — Local-first\n\n## Statut\nAccepté\n\n## Décision\nStore data in Git. See ADR 0002.\n",
        )
        .unwrap();
        std::fs::write(
            adr.join("0002-toml-format.md"),
            "# ADR 0002 — TOML format\n\n## Statut\nAccepté\n\n## Décision\nUse TOML. Compatible with ADR 0001.\n",
        )
        .unwrap();
        std::fs::write(
            e2e.join("items.spec.ts"),
            "test.describe('Items flow', () => { test('visits items', async ({ page }) => { await page.goto('/'); await page.goto('/items'); }); });",
        )
        .unwrap();

        let store = RepoStore::new(dir.path());
        store.init("Test", "").unwrap();
        let snap1 = store.load_snapshot().unwrap();
        let (_, _, _, sum1) = run_full_ingestion(&store, &snap1, true).unwrap();
        let s1 = sum1.unwrap();
        assert_eq!(s1.decisions_created, 2);
        assert_eq!(s1.scenarios_created, 1);

        let snap2 = store.load_snapshot().unwrap();
        assert_eq!(snap2.decisions.len(), 2);
        assert_eq!(snap2.scenarios.len(), 1);
        let graph = routeloom_graph::ProductGraph::from_snapshot(snap2.clone());
        assert_eq!(
            graph
                .run_diagnostics(routeloom_graph::DiagnosticScope::All)
                .error_count,
            0
        );

        let (_, _, _, sum2) = run_full_ingestion(&store, &snap2, true).unwrap();
        let s2 = sum2.unwrap();
        assert_eq!(s2.decisions_created, 0);
        assert_eq!(s2.decisions_updated, 0);
        assert_eq!(s2.scenarios_created, 0);
        assert_eq!(s2.scenarios_updated, 0);
    }

    #[test]
    fn ingests_server_actions_and_overlay_routes_idempotently() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("src/app");
        let lib = dir.path().join("src/lib");
        let sql = dir.path().join("supabase/migrations");
        std::fs::create_dir_all(app.join("items/@modal/(.)new")).unwrap();
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(&sql).unwrap();

        std::fs::write(
            sql.join("001_items.sql"),
            "CREATE TABLE public.items (id uuid primary key);\nALTER TABLE public.items ENABLE ROW LEVEL SECURITY;\n",
        )
        .unwrap();
        std::fs::write(
            lib.join("auth.ts"),
            "export async function resolveAuth() { return supabase.auth.getClaims(); }\n",
        )
        .unwrap();
        std::fs::write(
            lib.join("item-actions.ts"),
            r#""use server";
import { resolveAuth } from './auth';
export async function createItemAction() {
  await resolveAuth();
  return supabase.from('items').insert({});
}
"#,
        )
        .unwrap();
        std::fs::write(
            app.join("items/page.tsx"),
            "export default function Items() { return <main>Items</main>; }",
        )
        .unwrap();

        let store = RepoStore::new(dir.path());
        store.init("Test", "").unwrap();
        let snap1 = store.load_snapshot().unwrap();
        let (_, _, _, sum1) = run_full_ingestion(&store, &snap1, true).unwrap();
        let s1 = sum1.unwrap();
        assert_eq!(s1.server_actions_audited, 1);
        assert!(s1.overlay_routes_attached >= 1);

        let snap2 = store.load_snapshot().unwrap();
        let items_obj = snap2
            .objects
            .values()
            .find(|o| o.table_name.as_deref() == Some("items"))
            .expect("items object");
        let action_audit = items_obj
            .endpoint_audits
            .iter()
            .find(|a| a.method == "ACTION" && a.path == "ACTION createItemAction")
            .expect("ACTION audit");
        assert_eq!(
            action_audit.auth_guard.as_deref(),
            Some("resolveAuth -> getClaims")
        );

        let items_surface = snap2
            .surfaces
            .values()
            .find(|s| {
                s.code_binding
                    .as_ref()
                    .is_some_and(|b| b.route_pattern == "/items")
            })
            .expect("/items surface");
        assert!(items_surface
            .signals
            .iter()
            .any(|sig| sig.source == "nextjs-advanced" && sig.id.contains("@modal")));

        // Second run must be idempotent for overlay signals and action audits.
        let (_, _, _, sum2) = run_full_ingestion(&store, &snap2, true).unwrap();
        let s2 = sum2.unwrap();
        assert_eq!(s2.surfaces_updated, 0);
        assert_eq!(s2.objects_updated, 0);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn preserves_design_glossary_and_tracks_banned_ui_terms_idempotently() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("src/app");
        std::fs::create_dir_all(app.join("clients")).unwrap();
        std::fs::write(
            app.join("globals.css"),
            ":root { --background: #ffffff; --foreground: #111827; }\n",
        )
        .unwrap();
        std::fs::write(
            app.join("clients/page.tsx"),
            r#"
// tenant RLS commentaire ignoré
export default function Clients() {
  const internalVar = "tenant";
  return (
    <main>
      <h1>Créer un tenant</h1>
      <p>Disponible maintenant</p>
      <input placeholder="Filtrer par RLS" />
      <span>{internalVar}</span>
    </main>
  );
}
"#,
        )
        .unwrap();

        let store = RepoStore::new(dir.path());
        store.init("Test", "").unwrap();
        let mut design = routeloom_model::DesignContract {
            theme_summary: "Theme humain".to_owned(),
            source_files: Vec::new(),
            canonical_glossary: vec!["tenant -> entreprise".to_owned()],
            anti_patterns: vec!["jargon: RLS".to_owned(), "Carrousel auto".to_owned()],
            updated_at: chrono::Utc::now(),
            rev_hash: "00000000".parse().unwrap(),
            tokens: Vec::new(),
            components: Vec::new(),
            approved_registries: Vec::new(),
            expressiveness_by_zone: std::collections::BTreeMap::new(),
            motion_profile: None,
            art_direction: None,
        };
        store.save_design(&mut design).unwrap();

        let snap1 = store.load_snapshot().unwrap();
        run_full_ingestion(&store, &snap1, true).unwrap();

        let snap2 = store.load_snapshot().unwrap();
        let saved_design = snap2.design.as_ref().expect("design preserved");
        assert_eq!(
            saved_design.canonical_glossary,
            vec!["tenant -> entreprise".to_owned()]
        );
        assert_eq!(
            saved_design.anti_patterns,
            vec!["Carrousel auto".to_owned(), "jargon: RLS".to_owned()]
        );

        let clients = snap2
            .surfaces
            .values()
            .find(|s| {
                s.code_binding
                    .as_ref()
                    .is_some_and(|b| b.route_pattern == "/clients")
            })
            .expect("/clients surface");
        let glossary_sigs: Vec<&routeloom_model::SurfaceSignal> = clients
            .signals
            .iter()
            .filter(|s| s.source == "design-glossary")
            .collect();
        assert_eq!(glossary_sigs.len(), 2, "signals: {glossary_sigs:?}");
        assert!(glossary_sigs.iter().any(|s| s.id == "glossary:tenant"
            && s.count == 1
            && s.summary.contains("entreprise")));
        assert!(glossary_sigs
            .iter()
            .any(|s| s.id == "glossary:rls" && s.count == 1));

        let audit =
            routeloom_graph::ProductGraph::from_snapshot(snap2.clone()).build_audit_report();
        let design_axis = audit.axes.iter().find(|a| a.key == "design").unwrap();
        assert!(design_axis.summary.contains("2 terme(s) banni(s)"));
        assert!(audit
            .action_items
            .iter()
            .any(|a| a.axis == "design" && a.id.contains("glossary:tenant")));

        // Second run with unchanged files must be strictly idempotent.
        let (_, _, _, sum2) = run_full_ingestion(&store, &snap2, true).unwrap();
        assert_eq!(sum2.unwrap().surfaces_updated, 0);

        // Fixing the UI text clears the signals cleanly.
        std::fs::write(
            app.join("clients/page.tsx"),
            "export default function Clients() { return <main><h1>Créer une entreprise</h1><p>Disponible maintenant</p></main>; }",
        )
        .unwrap();
        let (_, _, _, sum3) = run_full_ingestion(&store, &snap2, true).unwrap();
        assert_eq!(sum3.unwrap().surfaces_updated, 1);

        let snap3 = store.load_snapshot().unwrap();
        let clients_fixed = snap3
            .surfaces
            .values()
            .find(|s| {
                s.code_binding
                    .as_ref()
                    .is_some_and(|b| b.route_pattern == "/clients")
            })
            .unwrap();
        assert!(!clients_fixed
            .signals
            .iter()
            .any(|s| s.source == "design-glossary"));
    }
}
