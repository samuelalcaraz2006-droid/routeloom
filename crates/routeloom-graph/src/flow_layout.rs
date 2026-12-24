use std::collections::{BTreeMap, BTreeSet};

use routeloom_model::{
    CanvasLayout, CanvasNodeLayout, EdgeKind, EntityId, Surface, SurfaceId, SurfaceKind,
};

use crate::graph::ProductGraph;

const UNCLASSIFIED_ZONE: &str = "non-classé";
const ORIGIN_X: f64 = 60.0;
const ORIGIN_Y: f64 = 60.0;
const LAYER_DX: f64 = 350.0;
const NODE_DY: f64 = 185.0;
const ZONE_BAND_GAP: f64 = 160.0;
const MAX_COLS: usize = 6;

fn zone_key(surface: &Surface) -> String {
    surface
        .zone
        .as_deref()
        .map(str::trim)
        .filter(|z| !z.is_empty())
        .unwrap_or(UNCLASSIFIED_ZONE)
        .to_owned()
}

fn is_entry_surface(surface: &Surface) -> bool {
    if surface.external_entry || surface.kind == SurfaceKind::OffApp {
        return true;
    }
    let zone = zone_key(surface).to_ascii_lowercase();
    if zone.contains("auth") || zone.contains("login") || zone.contains("public") {
        return true;
    }
    surface.code_binding.as_ref().is_some_and(|b| {
        let r = b.route_pattern.to_ascii_lowercase();
        r == "/"
            || r.contains("/login")
            || r.contains("/signin")
            || r.contains("/sign-in")
            || r.contains("/signup")
            || r.contains("/sign-up")
    })
}

fn route_depth_hint(surface: &Surface) -> usize {
    let Some(binding) = &surface.code_binding else {
        return 0;
    };
    let segs: Vec<&str> = binding
        .route_pattern
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let has_param = segs.iter().any(|s| s.starts_with('[') && s.ends_with(']'));
    if has_param {
        segs.len().saturating_add(1).min(MAX_COLS - 1)
    } else {
        segs.len().min(3)
    }
}

impl ProductGraph {
    /// Computes a deterministic hierarchical left-to-right flow layout grouped by zone bands.
    ///
    /// Preserves existing node positions outside `zone_filter` when a filter is supplied.
    #[must_use]
    #[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
    pub fn compute_flow_layout(&self, zone_filter: Option<&str>) -> CanvasLayout {
        let mut layout = self.layout().clone();
        let filter_trimmed = zone_filter.map(str::trim).filter(|z| !z.is_empty());

        let mut by_zone: BTreeMap<String, Vec<&Surface>> = BTreeMap::new();
        for surface in self.surfaces().values() {
            let z = zone_key(surface);
            if let Some(target_zone) = filter_trimmed {
                if z != target_zone {
                    continue;
                }
            }
            by_zone.entry(z).or_default().push(surface);
        }

        let mut sorted_zones: Vec<String> = by_zone.keys().cloned().collect();
        sorted_zones.sort_by(
            |a, b| match (a == UNCLASSIFIED_ZONE, b == UNCLASSIFIED_ZONE) {
                (true, false) => std::cmp::Ordering::Greater,
                (false, true) => std::cmp::Ordering::Less,
                _ => a.cmp(b),
            },
        );

        let mut cursor_y = ORIGIN_Y;
        for z in sorted_zones {
            let Some(mut nodes) = by_zone.remove(&z) else {
                continue;
            };
            nodes.sort_by(|a, b| {
                let ra = a
                    .code_binding
                    .as_ref()
                    .map_or("", |bd| bd.route_pattern.as_str());
                let rb = b
                    .code_binding
                    .as_ref()
                    .map_or("", |bd| bd.route_pattern.as_str());
                ra.cmp(rb).then_with(|| a.id.cmp(&b.id))
            });

            let ids: BTreeSet<&SurfaceId> = nodes.iter().map(|s| &s.id).collect();
            let mut outgoing: BTreeMap<&SurfaceId, Vec<&SurfaceId>> = BTreeMap::new();
            let mut in_degree: BTreeMap<&SurfaceId, usize> = BTreeMap::new();
            for s in &nodes {
                in_degree.entry(&s.id).or_insert(0);
                outgoing.entry(&s.id).or_default();
            }
            for s in &nodes {
                for edge in &s.edges {
                    if edge.kind == EdgeKind::NavigationChrome || edge.target_id == s.id {
                        continue;
                    }
                    if ids.contains(&edge.target_id) {
                        outgoing.entry(&s.id).or_default().push(&edge.target_id);
                        *in_degree.entry(&edge.target_id).or_insert(0) += 1;
                    }
                }
            }
            for targets in outgoing.values_mut() {
                targets.sort();
                targets.dedup();
            }

            let mut layers: BTreeMap<&SurfaceId, usize> = BTreeMap::new();
            for s in &nodes {
                let base = usize::from(
                    !(is_entry_surface(s) || in_degree.get(&s.id).copied().unwrap_or(0) == 0),
                );
                layers.insert(&s.id, base);
            }

            // Relax longest-path layer assignment up to |V| iterations (cycle-safe, clamped).
            let max_iters = nodes.len().clamp(1, MAX_COLS * 2);
            for _ in 0..max_iters {
                let mut changed = false;
                for s in &nodes {
                    let src_layer = layers.get(&s.id).copied().unwrap_or(0);
                    let next_layer = (src_layer + 1).min(MAX_COLS - 1);
                    if let Some(targets) = outgoing.get(&s.id) {
                        for tgt in targets {
                            if let Some(cur) = layers.get_mut(tgt) {
                                if next_layer > *cur {
                                    *cur = next_layer;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
                if !changed {
                    break;
                }
            }

            // Refine isolated nodes with route depth so hubs/lists stay left and `[id]` editors sit right.
            for s in &nodes {
                let has_in = in_degree.get(&s.id).copied().unwrap_or(0) > 0;
                let has_out = outgoing.get(&s.id).is_some_and(|v| !v.is_empty());
                if !has_in && !has_out {
                    layers.insert(&s.id, route_depth_hint(s));
                } else if has_in && !has_out {
                    let cur = layers.get(&s.id).copied().unwrap_or(1);
                    let hinted = cur.max(route_depth_hint(s)).min(MAX_COLS - 1);
                    layers.insert(&s.id, hinted);
                }
            }

            // Pack layers into compact columns starting at 0 while preserving left-to-right order.
            let mut columns: BTreeMap<usize, Vec<&Surface>> = BTreeMap::new();
            for s in &nodes {
                let col = layers.get(&s.id).copied().unwrap_or(0);
                columns.entry(col).or_default().push(*s);
            }

            let mut max_rows = 1_usize;
            for (dense_col, (_orig_col, col_nodes)) in columns.into_iter().enumerate() {
                max_rows = max_rows.max(col_nodes.len());
                for (row, s) in col_nodes.into_iter().enumerate() {
                    let x = ORIGIN_X + (dense_col as f64) * LAYER_DX;
                    let y = cursor_y + (row as f64) * NODE_DY;
                    let key = EntityId::from(s.id.clone());
                    let existing = layout.nodes.get(&key);
                    let collapsed = existing.is_some_and(|n| n.collapsed);
                    let group = existing.and_then(|n| n.group.clone());
                    layout.nodes.insert(
                        key,
                        CanvasNodeLayout {
                            x,
                            y,
                            collapsed,
                            group,
                        },
                    );
                }
            }

            cursor_y += (max_rows as f64) * NODE_DY + ZONE_BAND_GAP;
        }

        layout
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use routeloom_model::{
        BindingConfidence, BindingOrigin, CanvasLayout, CodeBinding, Fidelity, Manifest, RevHash,
        SurfaceEdge, SurfaceStates, SurfaceStatus, TrackerLinksFile,
    };
    use routeloom_store::RepoSnapshot;

    fn make_surf(id: &str, title: &str, route: &str, zone: &str, targets: &[&str]) -> Surface {
        let ts = Utc.with_ymd_and_hms(2026, 12, 24, 8, 0, 0).unwrap();
        let mut s = Surface {
            id: id.parse().unwrap(),
            title: title.to_owned(),
            summary: String::new(),
            kind: SurfaceKind::Page,
            channel: None,
            fidelity: Fidelity::LiveMockup,
            status: SurfaceStatus::Existing,
            archetype: None,
            zone: Some(zone.to_owned()),
            external_entry: route == "/login",
            object_refs: Vec::new(),
            direct_object_refs: Vec::new(),
            replaces_surface_id: None,
            code_binding: Some(CodeBinding {
                route_pattern: route.to_owned(),
                entry_file: "app/page.tsx".parse().unwrap(),
                fingerprint: "00000000".to_owned(),
                origin: BindingOrigin::ScannerNextjs,
                confidence: BindingConfidence::Exact,
            }),
            states: SurfaceStates::default(),
            edges: targets
                .iter()
                .map(|t| SurfaceEdge {
                    target_id: t.parse().unwrap(),
                    kind: EdgeKind::Navigation,
                    trigger: None,
                    from_state: None,
                    to_state: None,
                    preserves_context: None,
                })
                .collect(),
            signals: Vec::new(),
            dom_probe_findings: Vec::new(),
            wireframe: None,
            validated_refs: BTreeMap::new(),
            created_at: ts,
            updated_at: ts,
            rev_hash: "00000000".parse::<RevHash>().unwrap(),
        };
        s.refresh_rev_hash().unwrap();
        s
    }

    #[test]
    fn flow_layout_orders_chain_left_to_right_without_overlap() {
        let id_login = "surf_01j9f100000000000000000001";
        let id_dash = "surf_01j9f100000000000000000002";
        let id_list = "surf_01j9f100000000000000000003";
        let id_detail = "surf_01j9f100000000000000000004";

        let mut surfaces = BTreeMap::new();
        for s in [
            make_surf(id_login, "Login", "/login", "app", &[id_dash]),
            make_surf(id_dash, "Dashboard", "/dashboard", "app", &[id_list]),
            make_surf(id_list, "Items", "/items", "app", &[id_detail]),
            make_surf(id_detail, "Item Detail", "/items/[id]", "app", &[]),
        ] {
            surfaces.insert(s.id.clone(), s);
        }

        let snapshot = RepoSnapshot {
            manifest: Manifest::new("Flow Test", ""),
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

        let graph = ProductGraph::from_snapshot(snapshot);
        let layout = graph.compute_flow_layout(None);

        let x = |id: &str| layout.nodes[&id.parse::<EntityId>().unwrap()].x;
        assert!(x(id_login) < x(id_dash));
        assert!(x(id_dash) < x(id_list));
        assert!(x(id_list) < x(id_detail));
    }
}
