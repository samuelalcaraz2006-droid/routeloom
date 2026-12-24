//! Dependency-aware feature slicing into collision-free parallelizable implementation waves.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use routeloom_model::{
    EdgeKind, FeatureSlicePlan, ObjectId, SliceWave, Surface, SurfaceId, SurfaceStatus,
};

use crate::error::GraphError;
use crate::feature_contract::{direct_object_ids_of, zone_key_of};
use crate::graph::ProductGraph;

impl ProductGraph {
    /// Partitions active surfaces in `zone` into collision-free parallelizable [`SliceWave`]s.
    ///
    /// Two surfaces conflict (and are placed into distinct waves) when they share any
    /// direct domain object reference or are linked directly by a non-chrome transition.
    #[allow(clippy::too_many_lines)]
    pub fn compute_feature_slices(&self, zone: &str) -> Result<FeatureSlicePlan, GraphError> {
        let target_zone = zone.trim();
        if target_zone.is_empty() {
            return Err(GraphError::ZoneNotFound(target_zone.to_owned()));
        }

        let mut surfaces: Vec<&Surface> = self
            .surfaces()
            .values()
            .filter(|s| s.status != SurfaceStatus::Deprecated && zone_key_of(s) == target_zone)
            .collect();
        if surfaces.is_empty() {
            return Err(GraphError::ZoneNotFound(target_zone.to_owned()));
        }

        surfaces.sort_by(|a, b| {
            let route_a = a
                .code_binding
                .as_ref()
                .map_or("", |binding| binding.route_pattern.as_str());
            let route_b = b
                .code_binding
                .as_ref()
                .map_or("", |binding| binding.route_pattern.as_str());
            route_a
                .cmp(route_b)
                .then_with(|| a.title.cmp(&b.title))
                .then_with(|| a.id.cmp(&b.id))
        });

        let obj_sets: BTreeMap<SurfaceId, BTreeSet<ObjectId>> = surfaces
            .iter()
            .map(|s| (s.id.clone(), direct_object_ids_of(s)))
            .collect();
        let direct_transitions = build_undirected_transitions(&surfaces);

        // Greedy graph coloring: assign each surface to the earliest wave with no conflicts.
        let mut wave_buckets: Vec<Vec<&Surface>> = Vec::new();
        let mut deferral_notes: Vec<BTreeMap<SurfaceId, Vec<String>>> = Vec::new();

        for surface in &surfaces {
            let s_objs = &obj_sets[&surface.id];
            let mut placed = false;
            let mut reasons_seen: BTreeSet<String> = BTreeSet::new();

            for (wave_idx, bucket) in wave_buckets.iter_mut().enumerate() {
                let mut conflicts_with_wave = false;
                for existing in bucket.iter() {
                    let shared = shared_object_names(self, s_objs, &obj_sets[&existing.id]);
                    let linked = direct_transitions
                        .get(&surface.id)
                        .is_some_and(|nbrs| nbrs.contains(&existing.id));

                    if !shared.is_empty() || linked {
                        conflicts_with_wave = true;
                        for obj_name in shared {
                            reasons_seen.insert(format!(
                                "objet partagé `{obj_name}` avec `{}` (vague {})",
                                existing.title,
                                wave_idx + 1
                            ));
                        }
                        if linked {
                            reasons_seen.insert(format!(
                                "transition directe avec `{}` (vague {})",
                                existing.title,
                                wave_idx + 1
                            ));
                        }
                    }
                }
                if !conflicts_with_wave {
                    bucket.push(surface);
                    if !reasons_seen.is_empty() {
                        deferral_notes[wave_idx].insert(
                            surface.id.clone(),
                            std::mem::take(&mut reasons_seen).into_iter().collect(),
                        );
                    }
                    placed = true;
                    break;
                }
            }

            if !placed {
                let mut notes = BTreeMap::new();
                if !reasons_seen.is_empty() {
                    notes.insert(surface.id.clone(), reasons_seen.into_iter().collect());
                }
                wave_buckets.push(vec![surface]);
                deferral_notes.push(notes);
            }
        }

        let waves: Vec<SliceWave> = wave_buckets
            .into_iter()
            .enumerate()
            .map(|(idx, bucket)| {
                let shared_objects = collect_wave_shared_objects(self, &bucket, &obj_sets);
                let has_internal_transition =
                    has_wave_internal_transition(&bucket, &direct_transitions);
                let parallel_safe = shared_objects.is_empty() && !has_internal_transition;
                let surface_ids = bucket.iter().map(|s| s.id.clone()).collect();
                let titles = bucket.iter().map(|s| s.title.clone()).collect();

                let note_map = &deferral_notes[idx];
                let rationale = if idx == 0 {
                    if bucket.len() == 1 {
                        "Vague initiale autonome (1 surface).".to_owned()
                    } else {
                        format!(
                            "Vague initiale parallélisable : {} surfaces sans objet partagé ni transition directe.",
                            bucket.len()
                        )
                    }
                } else {
                    let parts: Vec<String> = note_map
                        .values()
                        .flat_map(|v| v.iter().cloned())
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    if parts.is_empty() {
                        "Vague séquentielle indépendante.".to_owned()
                    } else {
                        format!("Isolée après conflits : {}.", parts.join(" ; "))
                    }
                };

                SliceWave {
                    wave_index: idx + 1,
                    parallel_safe,
                    surface_ids,
                    titles,
                    shared_objects,
                    rationale,
                }
            })
            .collect();

        let markdown = format_slice_plan_markdown(target_zone, surfaces.len(), &waves);
        Ok(FeatureSlicePlan {
            zone: target_zone.to_owned(),
            total_surfaces: surfaces.len(),
            waves,
            markdown,
        })
    }
}

fn build_undirected_transitions(surfaces: &[&Surface]) -> BTreeMap<SurfaceId, BTreeSet<SurfaceId>> {
    let zone_ids: BTreeSet<&SurfaceId> = surfaces.iter().map(|s| &s.id).collect();
    let mut adj: BTreeMap<SurfaceId, BTreeSet<SurfaceId>> = BTreeMap::new();
    for surface in surfaces {
        for edge in &surface.edges {
            if edge.kind == EdgeKind::NavigationChrome || edge.target_id == surface.id {
                continue;
            }
            if zone_ids.contains(&edge.target_id) {
                adj.entry(surface.id.clone())
                    .or_default()
                    .insert(edge.target_id.clone());
                adj.entry(edge.target_id.clone())
                    .or_default()
                    .insert(surface.id.clone());
            }
        }
    }
    adj
}

fn shared_object_names(
    graph: &ProductGraph,
    a: &BTreeSet<ObjectId>,
    b: &BTreeSet<ObjectId>,
) -> Vec<String> {
    let mut names = BTreeSet::new();
    for oid in a.intersection(b) {
        let name = graph
            .object(oid)
            .map_or_else(|| oid.to_string(), |o| o.name.clone());
        names.insert(name);
    }
    names.into_iter().collect()
}

fn collect_wave_shared_objects(
    graph: &ProductGraph,
    bucket: &[&Surface],
    obj_sets: &BTreeMap<SurfaceId, BTreeSet<ObjectId>>,
) -> Vec<String> {
    let mut shared = BTreeSet::new();
    for i in 0..bucket.len() {
        for j in (i + 1)..bucket.len() {
            for name in
                shared_object_names(graph, &obj_sets[&bucket[i].id], &obj_sets[&bucket[j].id])
            {
                shared.insert(name);
            }
        }
    }
    shared.into_iter().collect()
}

fn has_wave_internal_transition(
    bucket: &[&Surface],
    adj: &BTreeMap<SurfaceId, BTreeSet<SurfaceId>>,
) -> bool {
    for (i, left) in bucket.iter().enumerate() {
        let Some(nbrs) = adj.get(&left.id) else {
            continue;
        };
        for right in bucket.iter().skip(i + 1) {
            if nbrs.contains(&right.id) {
                return true;
            }
        }
    }
    false
}

fn format_slice_plan_markdown(zone: &str, total_surfaces: usize, waves: &[SliceWave]) -> String {
    let mut md = String::new();
    let _ = writeln!(md, "# Plan de découpage parallèle — `{zone}`");
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- **Surfaces actives** : `{total_surfaces}`\n- **Vagues** : `{}`",
        waves.len()
    );
    for wave in waves {
        let safety = if wave.parallel_safe {
            "parallèle sûr"
        } else {
            "séquentiel requis"
        };
        let _ = writeln!(md, "\n## Vague {} ({safety})", wave.wave_index);
        for (id, title) in wave.surface_ids.iter().zip(wave.titles.iter()) {
            let _ = writeln!(md, "- **{title}** (`{id}`)");
        }
        if !wave.shared_objects.is_empty() {
            let _ = writeln!(
                md,
                "- **Objets partagés** : {}",
                wave.shared_objects.join(", ")
            );
        }
        let _ = writeln!(md, "- **Justification** : {}", wave.rationale);
    }
    md
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::{TimeZone, Utc};
    use routeloom_model::{
        DomainObject, EdgeKind, Fidelity, Manifest, ObjectId, RevHash, Surface, SurfaceEdge,
        SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus,
    };
    use routeloom_store::RepoSnapshot;

    use super::*;

    fn ts() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 24, 12, 0, 0)
            .single()
            .expect("timestamp")
    }

    fn make_obj(id: &str, name: &str) -> DomainObject {
        DomainObject {
            id: id.parse::<ObjectId>().expect("obj id"),
            name: name.to_owned(),
            description: String::new(),
            table_name: None,
            rls_enabled: Some(true),
            created_at: ts(),
            updated_at: ts(),
            rev_hash: "00000000".parse::<RevHash>().expect("hash"),
            endpoints: Vec::new(),
            fields: Vec::new(),
            raw_policies: Vec::new(),
            endpoint_audits: Vec::new(),
            rls_matrix: BTreeMap::new(),
            validated_refs: BTreeMap::new(),
            lifecycle: None,
        }
    }

    fn make_surf(id: &str, title: &str, objs: Vec<ObjectId>, edges: Vec<SurfaceEdge>) -> Surface {
        Surface {
            id: id.parse::<SurfaceId>().expect("surf id"),
            title: title.to_owned(),
            summary: format!("{title} summary"),
            kind: SurfaceKind::Page,
            channel: None,
            fidelity: Fidelity::Intention,
            status: SurfaceStatus::Existing,
            archetype: None,
            zone: Some("sales".to_owned()),
            external_entry: false,
            object_refs: objs.clone(),
            direct_object_refs: objs,
            replaces_surface_id: None,
            code_binding: None,
            states: SurfaceStates::default(),
            edges,
            signals: Vec::new(),
            dom_probe_findings: Vec::new(),
            wireframe: None,
            validated_refs: BTreeMap::new(),
            created_at: ts(),
            updated_at: ts(),
            rev_hash: "00000000".parse::<RevHash>().expect("hash"),
        }
    }

    #[test]
    fn compute_feature_slices_separates_shared_objects_and_transitions() {
        let quote = make_obj("obj_01j951c0000000000000000001", "Quote");
        let invoice = make_obj("obj_01j951c0000000000000000002", "Invoice");
        let settings = make_obj("obj_01j951c0000000000000000003", "SalesSettings");

        let s1 = make_surf(
            "surf_01j951c0000000000000000001",
            "A Quote List",
            vec![quote.id.clone()],
            Vec::new(),
        );
        // Shares Quote with s1 -> must move to wave 2.
        let s2 = make_surf(
            "surf_01j951c0000000000000000002",
            "B Quote Detail",
            vec![quote.id.clone()],
            Vec::new(),
        );
        // Disjoint object, no edge -> can run in parallel with s1 in wave 1.
        let s3 = make_surf(
            "surf_01j951c0000000000000000003",
            "C Invoice List",
            vec![invoice.id.clone()],
            Vec::new(),
        );
        // Disjoint object, but linked by transition from s3 -> must move to wave 2 (safe with s2!).
        let s4 = make_surf(
            "surf_01j951c0000000000000000004",
            "D Settings",
            vec![settings.id.clone()],
            vec![SurfaceEdge {
                target_id: s3.id.clone(),
                trigger: Some("Configure".to_owned()),
                kind: EdgeKind::Navigation,
                from_state: None,
                to_state: None,
                preserves_context: None,
            }],
        );

        let mut snap = RepoSnapshot {
            manifest: Manifest::new("slice-demo", "test"),
            decisions: BTreeMap::new(),
            surfaces: BTreeMap::new(),
            personas: BTreeMap::new(),
            scenarios: BTreeMap::new(),
            rules: BTreeMap::new(),
            objects: BTreeMap::new(),
            design: None,
            proposals: BTreeMap::new(),
            layout: routeloom_model::CanvasLayout::default(),
            tracker_links: routeloom_model::TrackerLinksFile::default(),
            parse_errors: Vec::new(),
        };
        for o in [quote, invoice, settings] {
            snap.objects.insert(o.id.clone(), o);
        }
        for s in [&s1, &s2, &s3, &s4] {
            snap.surfaces.insert(s.id.clone(), s.clone());
        }

        let graph = ProductGraph::from_snapshot(snap);
        let plan = graph.compute_feature_slices("sales").expect("slice plan");

        assert_eq!(plan.zone, "sales");
        assert_eq!(plan.total_surfaces, 4);
        assert_eq!(plan.waves.len(), 2);

        // Wave 1: A Quote List + C Invoice List (parallel_safe).
        assert_eq!(plan.waves[0].wave_index, 1);
        assert!(plan.waves[0].parallel_safe);
        assert_eq!(plan.waves[0].surface_ids, vec![s1.id, s3.id]);

        // Wave 2: B Quote Detail + D Settings (parallel_safe with each other).
        assert_eq!(plan.waves[1].wave_index, 2);
        assert!(plan.waves[1].parallel_safe);
        assert_eq!(plan.waves[1].surface_ids, vec![s2.id, s4.id]);
        assert!(plan.waves[1].rationale.contains("Quote"));
        assert!(plan.waves[1].rationale.contains("C Invoice List"));
        assert!(plan.markdown.contains("Plan de découpage parallèle"));

        assert!(graph.compute_feature_slices("missing-zone").is_err());
    }
}
