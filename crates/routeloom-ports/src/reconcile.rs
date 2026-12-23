use std::collections::{BTreeMap, BTreeSet};

use routeloom_model::{Surface, SurfaceId, SurfaceStatus};
use serde::{Deserialize, Serialize};

use crate::scanner::{DiscoveredSurface, ScanResult};

/// Summary of differences between an existing Surface and its freshly scanned counterpart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceUpdate {
    pub surface_id: SurfaceId,
    pub route_pattern: String,
    pub fingerprint_changed: bool,
    pub states_changed: bool,
    pub added_edges: usize,
}

/// Non-destructive diff between existing `.routeloom/surfaces/` and a [`ScanResult`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanDiff {
    pub new_surfaces: Vec<DiscoveredSurface>,
    pub updated_surfaces: Vec<SurfaceUpdate>,
    pub missing_from_code: Vec<SurfaceId>,
    pub unchanged_count: usize,
}

/// Matches a [`ScanResult`] against existing Surfaces by `code_binding.route_pattern`
/// or `code_binding.entry_file`, producing a deterministic diff with zero writes.
#[must_use]
pub fn compute_scan_diff(existing: &BTreeMap<SurfaceId, Surface>, scan: &ScanResult) -> ScanDiff {
    let mut by_route: BTreeMap<&str, &Surface> = BTreeMap::new();
    let mut by_entry: BTreeMap<&str, &Surface> = BTreeMap::new();

    for surface in existing.values() {
        if let Some(binding) = &surface.code_binding {
            by_route.insert(binding.route_pattern.as_str(), surface);
            by_entry.insert(binding.entry_file.as_str(), surface);
        }
    }

    let mut matched_ids: BTreeSet<SurfaceId> = BTreeSet::new();
    let mut new_surfaces = Vec::new();
    let mut updated_surfaces = Vec::new();
    let mut unchanged_count = 0_usize;

    for discovered in &scan.surfaces {
        let matched = by_route
            .get(discovered.route_pattern.as_str())
            .or_else(|| by_entry.get(discovered.entry_file.as_str()))
            .copied();

        if let Some(surface) = matched {
            matched_ids.insert(surface.id.clone());
            let fingerprint_changed = surface
                .code_binding
                .as_ref()
                .is_some_and(|b| b.fingerprint != discovered.fingerprint);
            let states_changed = surface.states != discovered.states;

            let existing_targets: BTreeSet<&str> = surface
                .edges
                .iter()
                .filter_map(|e| {
                    existing
                        .get(&e.target_id)
                        .and_then(|t| t.code_binding.as_ref())
                        .map(|b| b.route_pattern.as_str())
                })
                .collect();
            let added_edges = discovered
                .edges
                .iter()
                .filter(|e| e.target_route != discovered.route_pattern)
                .filter(|e| !existing_targets.contains(e.target_route.as_str()))
                .count();

            if fingerprint_changed || states_changed || added_edges > 0 {
                updated_surfaces.push(SurfaceUpdate {
                    surface_id: surface.id.clone(),
                    route_pattern: discovered.route_pattern.clone(),
                    fingerprint_changed,
                    states_changed,
                    added_edges,
                });
            } else {
                unchanged_count += 1;
            }
        } else {
            new_surfaces.push(discovered.clone());
        }
    }

    let mut missing_from_code = Vec::new();
    for surface in existing.values() {
        if surface.code_binding.is_some()
            && surface.status != SurfaceStatus::Deprecated
            && !matched_ids.contains(&surface.id)
        {
            missing_from_code.push(surface.id.clone());
        }
    }

    ScanDiff {
        new_surfaces,
        updated_surfaces,
        missing_from_code,
        unchanged_count,
    }
}
