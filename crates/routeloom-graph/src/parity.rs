use std::collections::{BTreeMap, BTreeSet};

use routeloom_model::{
    EdgeKind, RedesignParityReport, StateCoverage, Surface, SurfaceId, SurfaceStateKey,
    SurfaceStatus,
};

use crate::graph::ProductGraph;

const CANONICAL_STATE_KEYS: [SurfaceStateKey; 5] = [
    SurfaceStateKey::Normal,
    SurfaceStateKey::Empty,
    SurfaceStateKey::Loading,
    SurfaceStateKey::Error,
    SurfaceStateKey::Unauthorized,
];

fn state_coverage_of(surface: &Surface, key: SurfaceStateKey) -> StateCoverage {
    match key {
        SurfaceStateKey::Normal => surface.states.normal,
        SurfaceStateKey::Empty => surface.states.empty,
        SurfaceStateKey::Loading => surface.states.loading,
        SurfaceStateKey::Error => surface.states.error,
        SurfaceStateKey::Unauthorized => surface.states.unauthorized,
    }
}

fn is_state_satisfied(cov: StateCoverage) -> bool {
    matches!(cov, StateCoverage::Covered | StateCoverage::Na)
}

fn leaf_route_signature(surface: &Surface) -> Option<String> {
    let route = surface.code_binding.as_ref()?.route_pattern.as_str();
    let segs: Vec<&str> = route.split('/').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return None;
    }
    let last = *segs.last()?;
    if last.starts_with('[') && last.ends_with(']') && segs.len() >= 2 {
        Some(format!(
            "{}/[param]",
            segs[segs.len() - 2].to_ascii_lowercase()
        ))
    } else {
        Some(last.to_ascii_lowercase())
    }
}

fn effective_object_ids(surface: &Surface) -> BTreeSet<String> {
    let source = if surface.direct_object_refs.is_empty() {
        &surface.object_refs
    } else {
        &surface.direct_object_refs
    };
    source.iter().map(ToString::to_string).collect()
}

impl ProductGraph {
    /// Computes redesign parity reports for explicit `replaces_surface_id` links and
    /// auto-suggested V1 <-> V2 pairs across `<zone>/<subzone>` vs `<zone>` sharing a leaf route.
    #[must_use]
    pub fn compute_redesign_parity(&self) -> Vec<RedesignParityReport> {
        let mut reports = Vec::new();
        let mut explicit_pairs: BTreeSet<(SurfaceId, SurfaceId)> = BTreeSet::new();

        for surface in self.surfaces().values() {
            if surface.status == SurfaceStatus::Deprecated {
                continue;
            }
            if let Some(target_id) = &surface.replaces_surface_id {
                if let Some(target) = self.surface(target_id) {
                    explicit_pairs.insert((surface.id.clone(), target.id.clone()));
                    reports.push(self.build_parity_report(surface, target, false));
                }
            }
        }

        // Auto-suggest candidates between sub-zones (`base/sub`) and their parent zone (`base`).
        let mut base_by_zone_and_leaf: BTreeMap<(String, String), Vec<&Surface>> = BTreeMap::new();
        for surface in self.surfaces().values() {
            if surface.status == SurfaceStatus::Deprecated {
                continue;
            }
            let Some(zone) = surface.zone.as_deref().map(str::trim) else {
                continue;
            };
            if zone.is_empty() || zone.contains('/') {
                continue;
            }
            if let Some(leaf) = leaf_route_signature(surface) {
                base_by_zone_and_leaf
                    .entry((zone.to_owned(), leaf))
                    .or_default()
                    .push(surface);
            }
        }

        let mut suggested_seen: BTreeSet<SurfaceId> = BTreeSet::new();
        for surface in self.surfaces().values() {
            if surface.status == SurfaceStatus::Deprecated
                || surface.replaces_surface_id.is_some()
                || suggested_seen.contains(&surface.id)
            {
                continue;
            }
            let Some(zone) = surface.zone.as_deref().map(str::trim) else {
                continue;
            };
            let Some((base_zone, _sub)) = zone.split_once('/') else {
                continue;
            };
            let Some(leaf) = leaf_route_signature(surface) else {
                continue;
            };
            if let Some(candidates) = base_by_zone_and_leaf.get(&(base_zone.to_owned(), leaf)) {
                if let Some(target) = candidates.first() {
                    if target.id != surface.id
                        && !explicit_pairs.contains(&(surface.id.clone(), target.id.clone()))
                    {
                        suggested_seen.insert(surface.id.clone());
                        reports.push(self.build_parity_report(surface, target, true));
                    }
                }
            }
        }

        reports.sort_by(|a, b| {
            a.is_suggested
                .cmp(&b.is_suggested)
                .then_with(|| a.parity_score.cmp(&b.parity_score))
                .then_with(|| a.replacement_title.cmp(&b.replacement_title))
        });
        reports
    }

    #[allow(
        clippy::too_many_lines,
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn build_parity_report(
        &self,
        replacement: &Surface,
        target: &Surface,
        is_suggested: bool,
    ) -> RedesignParityReport {
        // States (35%)
        let mut states_target_total = 0_usize;
        let mut states_covered = 0_usize;
        let mut missing_states_vs_target = Vec::new();
        for key in CANONICAL_STATE_KEYS {
            if is_state_satisfied(state_coverage_of(target, key)) {
                states_target_total += 1;
                if is_state_satisfied(state_coverage_of(replacement, key)) {
                    states_covered += 1;
                } else {
                    missing_states_vs_target.push(key);
                }
            }
        }
        let states_ratio = if states_target_total == 0 {
            1.0
        } else {
            states_covered as f64 / states_target_total as f64
        };

        // Objects (30%)
        let target_objs = effective_object_ids(target);
        let rep_objs = effective_object_ids(replacement);
        let mut missing_objects_vs_target = Vec::new();
        let mut objs_covered = 0_usize;
        for obj_id in &target_objs {
            if rep_objs.contains(obj_id) {
                objs_covered += 1;
            } else {
                let label = self
                    .objects()
                    .values()
                    .find(|o| o.id.to_string() == *obj_id)
                    .map_or_else(|| obj_id.clone(), |o| o.name.clone());
                missing_objects_vs_target.push(label);
            }
        }
        missing_objects_vs_target.sort();
        let objects_ratio = if target_objs.is_empty() {
            1.0
        } else {
            objs_covered as f64 / target_objs.len() as f64
        };

        // Business rules (20%)
        let target_rules: BTreeSet<&str> = self
            .rules()
            .values()
            .filter(|r| r.surface_ids.contains(&target.id))
            .map(|r| r.code.as_str())
            .collect();
        let rep_rules: BTreeSet<&str> = self
            .rules()
            .values()
            .filter(|r| r.surface_ids.contains(&replacement.id))
            .map(|r| r.code.as_str())
            .collect();
        let mut missing_rules_vs_target: Vec<String> = target_rules
            .difference(&rep_rules)
            .map(|c| (*c).to_owned())
            .collect();
        missing_rules_vs_target.sort();
        let rules_ratio = if target_rules.is_empty() {
            1.0
        } else {
            (target_rules.len() - missing_rules_vs_target.len()) as f64 / target_rules.len() as f64
        };

        // Business outgoing transitions (15%)
        let target_out: BTreeSet<String> = target
            .edges
            .iter()
            .filter(|e| e.kind != EdgeKind::NavigationChrome)
            .map(|e| {
                self.surface(&e.target_id)
                    .map_or_else(|| e.target_id.to_string(), |s| s.title.clone())
            })
            .collect();
        let rep_out: BTreeSet<String> = replacement
            .edges
            .iter()
            .filter(|e| e.kind != EdgeKind::NavigationChrome)
            .map(|e| {
                self.surface(&e.target_id)
                    .map_or_else(|| e.target_id.to_string(), |s| s.title.clone())
            })
            .collect();
        let mut missing_outgoing_vs_target: Vec<String> =
            target_out.difference(&rep_out).cloned().collect();
        missing_outgoing_vs_target.sort();
        let out_ratio = if target_out.is_empty() {
            1.0
        } else {
            (target_out.len() - missing_outgoing_vs_target.len()) as f64 / target_out.len() as f64
        };

        let score =
            (states_ratio * 35.0 + objects_ratio * 30.0 + rules_ratio * 20.0 + out_ratio * 15.0)
                .round() as usize;

        RedesignParityReport {
            replacement_id: replacement.id.clone(),
            target_id: target.id.clone(),
            replacement_title: replacement.title.clone(),
            target_title: target.title.clone(),
            replacement_route: replacement
                .code_binding
                .as_ref()
                .map(|b| b.route_pattern.clone()),
            target_route: target
                .code_binding
                .as_ref()
                .map(|b| b.route_pattern.clone()),
            is_suggested,
            parity_score: score.min(100),
            states_covered,
            states_target_total,
            missing_states_vs_target,
            missing_objects_vs_target,
            missing_rules_vs_target,
            missing_outgoing_vs_target,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use routeloom_model::{
        BindingConfidence, BindingOrigin, CanvasLayout, CodeBinding, Fidelity, Manifest, RevHash,
        SurfaceKind, SurfaceStates, TrackerLinksFile,
    };
    use routeloom_store::RepoSnapshot;

    #[test]
    fn detects_suggested_and_explicit_v1_v2_parity() {
        let ts = Utc.with_ymd_and_hms(2026, 12, 24, 8, 0, 0).unwrap();
        let v1_id: SurfaceId = "surf_01j9p100000000000000000001".parse().unwrap();
        let v2_id: SurfaceId = "surf_01j9p100000000000000000002".parse().unwrap();

        let mut v1 = Surface {
            id: v1_id.clone(),
            title: "Invoices".to_owned(),
            summary: String::new(),
            kind: SurfaceKind::Page,
            channel: None,
            fidelity: Fidelity::LiveMockup,
            status: SurfaceStatus::Existing,
            archetype: None,
            zone: Some("app".to_owned()),
            external_entry: false,
            object_refs: Vec::new(),
            direct_object_refs: Vec::new(),
            replaces_surface_id: None,
            code_binding: Some(CodeBinding {
                route_pattern: "/app/invoices".to_owned(),
                entry_file: "app/invoices/page.tsx".parse().unwrap(),
                fingerprint: "00000000".to_owned(),
                origin: BindingOrigin::ScannerNextjs,
                confidence: BindingConfidence::Exact,
            }),
            states: SurfaceStates {
                normal: StateCoverage::Covered,
                empty: StateCoverage::Covered,
                loading: StateCoverage::Covered,
                error: StateCoverage::Covered,
                unauthorized: StateCoverage::Na,
            },
            edges: Vec::new(),
            signals: Vec::new(),
            dom_probe_findings: Vec::new(),
            wireframe: None,
            validated_refs: BTreeMap::new(),
            created_at: ts,
            updated_at: ts,
            rev_hash: "00000000".parse::<RevHash>().unwrap(),
        };
        v1.refresh_rev_hash().unwrap();

        let mut v2 = v1.clone();
        v2.id = v2_id.clone();
        v2.title = "Invoices V2".to_owned();
        v2.zone = Some("app/next".to_owned());
        v2.code_binding = Some(CodeBinding {
            route_pattern: "/app/next/invoices".to_owned(),
            entry_file: "app/next/invoices/page.tsx".parse().unwrap(),
            fingerprint: "11111111".to_owned(),
            origin: BindingOrigin::ScannerNextjs,
            confidence: BindingConfidence::Exact,
        });
        v2.states.empty = StateCoverage::Missing;
        v2.refresh_rev_hash().unwrap();

        let mut surfaces = BTreeMap::new();
        surfaces.insert(v1.id.clone(), v1);
        surfaces.insert(v2.id.clone(), v2);

        let snapshot = RepoSnapshot {
            manifest: Manifest::new("Parity Test", ""),
            decisions: BTreeMap::new(),
            surfaces,
            personas: BTreeMap::new(),
            scenarios: BTreeMap::new(),
            rules: BTreeMap::new(),
            objects: BTreeMap::new(),
            design: None,
            tracker_links: TrackerLinksFile::default(),
            layout: CanvasLayout::default(),
            proposals: BTreeMap::new(),
            parse_errors: Vec::new(),
        };

        let suggested = ProductGraph::from_snapshot(snapshot.clone()).compute_redesign_parity();
        assert_eq!(suggested.len(), 1);
        assert!(suggested[0].is_suggested);
        assert_eq!(suggested[0].target_id, v1_id);
        assert_eq!(
            suggested[0].missing_states_vs_target,
            vec![SurfaceStateKey::Empty]
        );
        assert!(suggested[0].parity_score < 100);

        let mut explicit_snap = snapshot;
        explicit_snap
            .surfaces
            .get_mut(&v2_id)
            .unwrap()
            .replaces_surface_id = Some(v1_id);
        let explicit = ProductGraph::from_snapshot(explicit_snap).compute_redesign_parity();
        assert_eq!(explicit.len(), 1);
        assert!(!explicit[0].is_suggested);
    }
}
