//! Semantic graph diff between two [`ProductGraph`] snapshots (e.g. `HEAD` vs working tree).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use routeloom_model::{GraphDiffReport, SurfaceStatus};

use crate::graph::{missing_states_for, DiagnosticScope, ProductGraph};

/// Computes a deterministic semantic delta comparing `base` (at `base_ref`) against `head`.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn compute_graph_diff(
    base_ref: &str,
    base: &ProductGraph,
    head: &ProductGraph,
) -> GraphDiffReport {
    let base_surfaces: BTreeMap<String, String> = base
        .surfaces()
        .values()
        .map(|s| (surface_key(s), s.title.clone()))
        .collect();
    let head_surfaces: BTreeMap<String, String> = head
        .surfaces()
        .values()
        .map(|s| (surface_key(s), s.title.clone()))
        .collect();

    let added_surfaces = added_labels(&base_surfaces, &head_surfaces);
    let removed_surfaces = added_labels(&head_surfaces, &base_surfaces);

    let base_objects: BTreeMap<String, String> = base
        .objects()
        .values()
        .map(|o| {
            (
                o.table_name.clone().unwrap_or_else(|| o.id.to_string()),
                o.name.clone(),
            )
        })
        .collect();
    let head_objects: BTreeMap<String, String> = head
        .objects()
        .values()
        .map(|o| {
            (
                o.table_name.clone().unwrap_or_else(|| o.id.to_string()),
                o.name.clone(),
            )
        })
        .collect();

    let added_objects = added_labels(&base_objects, &head_objects);
    let removed_objects = added_labels(&head_objects, &base_objects);

    let base_decisions: BTreeMap<String, String> = base
        .decisions()
        .values()
        .map(|d| (d.code.clone(), format!("{} — {}", d.code, d.title)))
        .collect();
    let head_decisions: BTreeMap<String, String> = head
        .decisions()
        .values()
        .map(|d| (d.code.clone(), format!("{} — {}", d.code, d.title)))
        .collect();
    let added_decisions = added_labels(&base_decisions, &head_decisions);

    let base_scenarios: BTreeMap<String, String> = base
        .scenarios()
        .values()
        .map(|s| (s.code.clone(), format!("{} — {}", s.code, s.title)))
        .collect();
    let head_scenarios: BTreeMap<String, String> = head
        .scenarios()
        .values()
        .map(|s| (s.code.clone(), format!("{} — {}", s.code, s.title)))
        .collect();
    let added_scenarios = added_labels(&base_scenarios, &head_scenarios);

    let base_missing = count_missing_states(base);
    let head_missing = count_missing_states(head);
    let base_rls = count_rls_objects(base);
    let head_rls = count_rls_objects(head);

    let base_diag = base.run_diagnostics(DiagnosticScope::All);
    let head_diag = head.run_diagnostics(DiagnosticScope::All);
    let base_score = i32::from(base.build_audit_report().global_score);
    let head_score = i32::from(head.build_audit_report().global_score);

    let missing_states_delta = head_missing - base_missing;
    let rls_covered_delta = head_rls - base_rls;
    let errors_delta = to_i32(head_diag.error_count) - to_i32(base_diag.error_count);
    let warnings_delta = to_i32(head_diag.warning_count) - to_i32(base_diag.warning_count);
    let score_delta = head_score - base_score;

    let mut md = String::new();
    let _ = writeln!(
        md,
        "## Diff sémantique RouteLoom (`{base_ref}` → working tree)\n"
    );
    let _ = writeln!(
        md,
        "- Score global : **{base_score} → {head_score}** ({score_delta:+})"
    );
    let _ = writeln!(md, "- États UI manquants : {missing_states_delta:+}");
    let _ = writeln!(md, "- Tables couvertes RLS : {rls_covered_delta:+}");
    let _ = writeln!(
        md,
        "- Erreurs / Warnings : {errors_delta:+} / {warnings_delta:+}"
    );
    if !added_surfaces.is_empty() {
        let _ = writeln!(
            md,
            "- Surfaces ajoutées ({}) : {}",
            added_surfaces.len(),
            added_surfaces.join(", ")
        );
    }
    if !removed_surfaces.is_empty() {
        let _ = writeln!(
            md,
            "- Surfaces retirées ({}) : {}",
            removed_surfaces.len(),
            removed_surfaces.join(", ")
        );
    }
    if !added_objects.is_empty() {
        let _ = writeln!(
            md,
            "- Objets ajoutés ({}) : {}",
            added_objects.len(),
            added_objects.join(", ")
        );
    }
    if !added_decisions.is_empty() {
        let _ = writeln!(
            md,
            "- Décisions ajoutées ({}) : {}",
            added_decisions.len(),
            added_decisions.join(", ")
        );
    }
    if !added_scenarios.is_empty() {
        let _ = writeln!(
            md,
            "- Scénarios ajoutés ({}) : {}",
            added_scenarios.len(),
            added_scenarios.join(", ")
        );
    }

    GraphDiffReport {
        base_ref: base_ref.to_owned(),
        available: true,
        note: None,
        added_surfaces,
        removed_surfaces,
        added_objects,
        removed_objects,
        added_decisions,
        added_scenarios,
        missing_states_delta,
        rls_covered_delta,
        errors_delta,
        warnings_delta,
        score_delta,
        markdown: md,
    }
}

fn surface_key(s: &routeloom_model::Surface) -> String {
    s.code_binding
        .as_ref()
        .map_or_else(|| s.id.to_string(), |b| b.route_pattern.clone())
}

fn added_labels(
    old_map: &BTreeMap<String, String>,
    new_map: &BTreeMap<String, String>,
) -> Vec<String> {
    new_map
        .iter()
        .filter(|(k, _)| !old_map.contains_key(*k))
        .map(|(_, v)| v.clone())
        .collect()
}

fn count_missing_states(graph: &ProductGraph) -> i32 {
    let total: usize = graph
        .surfaces()
        .values()
        .filter(|s| s.status != SurfaceStatus::Deprecated)
        .map(|s| missing_states_for(s).len())
        .sum();
    to_i32(total)
}

fn count_rls_objects(graph: &ProductGraph) -> i32 {
    let total = graph
        .objects()
        .values()
        .filter(|o| o.rls_enabled == Some(true) || !o.rls_matrix.is_empty())
        .count();
    to_i32(total)
}

fn to_i32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}
