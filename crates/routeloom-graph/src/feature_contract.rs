use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use routeloom_model::{
    BusinessRule, EdgeKind, FeatureImplementationContract, FeatureReadinessSummary, ObjectId,
    Persona, PersonaAccessLevel, Proposal, ProposalState, ReadingPriority, RedesignParityReport,
    StateCoverage, Surface, SurfaceId, SurfaceStatus, WaveDigestItem, WireframeBlock,
};

use crate::error::GraphError;
use crate::graph::{missing_states_for, ProductGraph};

/// Fallback zone key used for surfaces without a non-empty `zone`.
pub const UNCLASSIFIED_ZONE: &str = "non-classé";

const CANONICAL_STATE_COUNT: usize = 5;

pub(crate) fn zone_key_of(surface: &Surface) -> &str {
    surface
        .zone
        .as_deref()
        .map(str::trim)
        .filter(|z| !z.is_empty())
        .unwrap_or(UNCLASSIFIED_ZONE)
}

fn is_intent_covered(surface: &Surface) -> bool {
    let trimmed = surface.summary.trim();
    !trimmed.is_empty() && !trimmed.starts_with("Discovered route")
}

fn satisfied_state_count(surface: &Surface) -> usize {
    [
        surface.states.normal,
        surface.states.empty,
        surface.states.loading,
        surface.states.error,
        surface.states.unauthorized,
    ]
    .into_iter()
    .filter(|cov| matches!(cov, StateCoverage::Covered | StateCoverage::Na))
    .count()
}

fn has_wireframe(surface: &Surface) -> bool {
    surface
        .wireframe
        .as_ref()
        .is_some_and(|wf| !wf.blocks.is_empty())
}

pub(crate) fn direct_object_ids_of(surface: &Surface) -> BTreeSet<ObjectId> {
    let source = if surface.direct_object_refs.is_empty() {
        &surface.object_refs
    } else {
        &surface.direct_object_refs
    };
    source.iter().cloned().collect()
}

fn format_surface_label(surface: &Surface) -> String {
    surface.code_binding.as_ref().map_or_else(
        || surface.title.clone(),
        |binding| format!("{} (`{}`)", surface.title, binding.route_pattern),
    )
}

impl ProductGraph {
    /// Aggregates readiness metrics and a weighted `0..=100` score for every active zone.
    #[must_use]
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn compute_feature_readiness(&self) -> Vec<FeatureReadinessSummary> {
        let mut by_zone: BTreeMap<String, Vec<&Surface>> = BTreeMap::new();
        for surface in self.surfaces().values() {
            if surface.status == SurfaceStatus::Deprecated {
                continue;
            }
            by_zone
                .entry(zone_key_of(surface).to_owned())
                .or_default()
                .push(surface);
        }

        let parity_reports = self.compute_redesign_parity();

        by_zone
            .into_iter()
            .map(|(zone, surfaces)| build_zone_readiness(self, zone, &surfaces, &parity_reports))
            .collect()
    }

    /// Compiles a self-contained multi-surface Markdown implementation contract for `zone`.
    #[allow(clippy::too_many_lines)]
    pub fn compile_feature_contract(
        &self,
        zone: &str,
    ) -> Result<FeatureImplementationContract, GraphError> {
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

        let parity_reports = self.compute_redesign_parity();
        let readiness =
            build_zone_readiness(self, target_zone.to_owned(), &surfaces, &parity_reports);
        let zone_surface_ids: BTreeSet<SurfaceId> = surfaces.iter().map(|s| s.id.clone()).collect();

        let mut md = String::new();
        write_contract_header(&mut md, &readiness);

        // 1. Surfaces, intents, outgoing business edges, and P1/P2/P3 wireframe blocks.
        let _ = writeln!(md, "\n## 1. Surfaces de la zone");
        let mut direct_obj_ids: BTreeSet<ObjectId> = BTreeSet::new();
        for surface in &surfaces {
            direct_obj_ids.extend(direct_object_ids_of(surface));
            self.write_feature_surface_section(&mut md, surface, &zone_surface_ids);
        }

        // 2. Unique direct domain objects & RLS table.
        self.write_feature_objects_and_rls_section(&mut md, &direct_obj_ids);

        // 3. Deduplicated linked BusinessRules (RM-XXX).
        self.write_feature_rules_section(&mut md, &zone_surface_ids, &direct_obj_ids);

        // 4. Missing UI states grouped per surface.
        write_missing_states_section(&mut md, &surfaces);

        // 5. Redesign parity gaps touching any surface in this zone.
        write_parity_section(&mut md, &parity_reports, &zone_surface_ids);

        // 6. Automatic operational invariants, lifecycles, and 4 stress profiles.
        let direct_objs: Vec<_> = direct_obj_ids
            .iter()
            .filter_map(|id| self.object(id))
            .collect();
        write_feature_invariants_section(&mut md, &direct_objs);

        // 6 bis. Field constraints rules across personas accessing at least one surface in the zone.
        let zone_personas: Vec<&Persona> = self
            .personas()
            .values()
            .filter(|p| {
                surfaces
                    .iter()
                    .any(|s| p.access_for(&s.id) != PersonaAccessLevel::Blocked)
            })
            .collect();
        crate::page_ia::write_field_constraints_section(
            &mut md,
            "## 6 bis. Contraintes terrain (Personas)",
            &zone_personas,
        );

        // 6 ter. Aggregated field signals and DOM probe findings across the zone.
        write_feature_signals_and_probes_summary(&mut md, &surfaces);

        // 7. Design System tokens, primitives & Living Art Direction summary.
        self.write_feature_design_section(&mut md, target_zone);

        let shared_objects = self
            .surfaces()
            .values()
            .filter(|s| !zone_surface_ids.contains(&s.id) && s.status != SurfaceStatus::Deprecated)
            .flat_map(direct_object_ids_of)
            .filter(|oid| direct_obj_ids.contains(oid))
            .collect::<BTreeSet<_>>()
            .len();
        let task_tier = crate::ratchet::classify_feature_task_tier(&surfaces, shared_objects);
        let estimated_tokens = crate::packs::estimate_tokens(&md);
        let contract_hash = crate::ratchet::compute_contract_hash(&md);
        Ok(FeatureImplementationContract {
            zone: target_zone.to_owned(),
            surface_count: surfaces.len(),
            markdown: md,
            estimated_tokens,
            contract_hash,
            task_tier,
        })
    }

    fn write_feature_surface_section(
        &self,
        md: &mut String,
        surface: &Surface,
        zone_surface_ids: &BTreeSet<SurfaceId>,
    ) {
        let route = surface
            .code_binding
            .as_ref()
            .map_or("non liée au code", |b| b.route_pattern.as_str());
        let bp = self.analyze_page_ia(&surface.id).ok();

        let _ = writeln!(md, "\n### {} (`{route}`)", surface.title);
        if let Some(ref blueprint) = bp {
            let _ = writeln!(
                md,
                "- **Archétype** : `{:?}` · **Fidélité** : `{:?}` · **Budget cognitif** : `{}` ({}/100)",
                blueprint.inferred_archetype,
                surface.fidelity,
                blueprint.cognitive_budget.level,
                blueprint.cognitive_budget.score
            );
        } else {
            let _ = writeln!(md, "- **Fidélité** : `{:?}`", surface.fidelity);
        }

        if is_intent_covered(surface) {
            let _ = writeln!(md, "- **Intention** : {}", surface.summary.trim());
        } else {
            let _ = writeln!(md, "- **Intention** : _à définir_");
        }

        let outgoing: Vec<String> = surface
            .edges
            .iter()
            .filter(|e| e.kind != EdgeKind::NavigationChrome && e.target_id != surface.id)
            .map(|edge| {
                let scope = if zone_surface_ids.contains(&edge.target_id) {
                    "intra-zone"
                } else {
                    "hors zone"
                };
                let target_label = self
                    .surface(&edge.target_id)
                    .map_or_else(|| edge.target_id.to_string(), format_surface_label);
                match edge.trigger.as_deref().filter(|t| !t.trim().is_empty()) {
                    Some(trigger) => format!("{target_label} ({scope}, via « {trigger} »)"),
                    None => format!("{target_label} ({scope})"),
                }
            })
            .collect();
        if !outgoing.is_empty() {
            let _ = writeln!(md, "- **Sorties métier** : {}", outgoing.join(", "));
        }

        let explicit_blocks = surface
            .wireframe
            .as_ref()
            .filter(|wf| !wf.blocks.is_empty())
            .map(|wf| wf.blocks.as_slice());
        let (source_label, blocks): (&str, &[WireframeBlock]) = match explicit_blocks {
            Some(b) => ("Blocs wireframe", b),
            None => (
                "Blocs proposés (archétype)",
                bp.as_ref().map_or(&[], |b| b.proposed_blocks.as_slice()),
            ),
        };
        if !blocks.is_empty() {
            let _ = writeln!(md, "- **{source_label}** :");
            for prio in [
                ReadingPriority::P1,
                ReadingPriority::P2,
                ReadingPriority::P3,
            ] {
                let labels: Vec<String> = blocks
                    .iter()
                    .filter(|b| b.priority == prio)
                    .map(|b| format!("{} (`{}`)", b.label, b.block_type))
                    .collect();
                if !labels.is_empty() {
                    let _ = writeln!(md, "  - `{prio:?}` : {}", labels.join(" · "));
                }
            }
        }
    }

    fn write_feature_objects_and_rls_section(
        &self,
        md: &mut String,
        direct_obj_ids: &BTreeSet<ObjectId>,
    ) {
        let mut objects = Vec::new();
        for id in direct_obj_ids {
            if let Some(obj) = self.object(id) {
                objects.push(obj);
            }
        }
        objects.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));

        let _ = writeln!(md, "\n## 2. Objets métier directs & RLS");
        if objects.is_empty() {
            let _ = writeln!(md, "_Aucun objet métier direct identifié dans cette zone._");
            return;
        }

        for obj in &objects {
            let table_str = obj
                .table_name
                .as_deref()
                .map_or(String::new(), |t| format!(" (`{t}`)"));
            let rls_badge = match obj.rls_enabled {
                Some(true) => "RLS activée",
                Some(false) => "RLS désactivée",
                None if !obj.rls_matrix.is_empty() => "Matrice RLS déclarée",
                None => "RLS non renseignée",
            };
            let _ = writeln!(
                md,
                "- **{}**{table_str} — {rls_badge} · {} champ(s)",
                obj.name,
                obj.fields.len()
            );
        }

        if !self.personas().is_empty() && objects.iter().any(|o| !o.rls_matrix.is_empty()) {
            let _ = writeln!(md, "\n| Objet | Rôle | C | R | U | D |");
            let _ = writeln!(md, "| --- | --- | :-: | :-: | :-: | :-: |");
            let flag = |v: bool| if v { "✓" } else { "—" };
            for obj in &objects {
                if obj.rls_matrix.is_empty() {
                    continue;
                }
                for persona in self.personas().values() {
                    if let Some(perms) = obj.rls_matrix.get(&persona.id) {
                        let _ = writeln!(
                            md,
                            "| {} | {} | {} | {} | {} | {} |",
                            obj.name,
                            persona.role,
                            flag(perms.create),
                            flag(perms.read),
                            flag(perms.update),
                            flag(perms.delete)
                        );
                    }
                }
            }
        }
    }

    fn write_feature_rules_section(
        &self,
        md: &mut String,
        zone_surface_ids: &BTreeSet<SurfaceId>,
        direct_obj_ids: &BTreeSet<ObjectId>,
    ) {
        let mut rules: Vec<&BusinessRule> = self
            .rules()
            .values()
            .filter(|rule| {
                rule.surface_ids
                    .iter()
                    .any(|sid| zone_surface_ids.contains(sid))
                    || rule
                        .object_id
                        .as_ref()
                        .is_some_and(|oid| direct_obj_ids.contains(oid))
            })
            .collect();
        rules.sort_by(|a, b| a.code.cmp(&b.code).then_with(|| a.id.cmp(&b.id)));

        let _ = writeln!(md, "\n## 3. Règles métier (`RM-XXX`)");
        if rules.is_empty() {
            let _ = writeln!(md, "_Aucune règle métier rattachée à cette zone._");
            return;
        }
        for rule in rules {
            let _ = writeln!(
                md,
                "- **{}** (`{:?}`) — {} : {}",
                rule.code, rule.severity, rule.title, rule.statement
            );
        }
    }

    fn write_feature_design_section(&self, md: &mut String, zone: &str) {
        let Some(design) = self.design() else {
            return;
        };
        crate::page_ia::write_design_contract_section(
            md,
            "## 7. Tokens Design System, Primitives & Direction Artistique",
            design,
            Some(zone),
        );
    }
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]
fn build_zone_readiness(
    graph: &ProductGraph,
    zone: String,
    surfaces: &[&Surface],
    parity_reports: &[RedesignParityReport],
) -> FeatureReadinessSummary {
    let surface_count = surfaces.len();
    let intent_covered = surfaces.iter().filter(|s| is_intent_covered(s)).count();
    let wireframe_count = surfaces.iter().filter(|s| has_wireframe(s)).count();

    let total_states = surface_count * CANONICAL_STATE_COUNT;
    let covered_states: usize = surfaces.iter().map(|s| satisfied_state_count(s)).sum();
    let states_covered_pct = if total_states == 0 {
        100
    } else {
        ((covered_states as f64 / total_states as f64) * 100.0).round() as usize
    };

    let mut direct_obj_ids: BTreeSet<ObjectId> = BTreeSet::new();
    let mut zone_surface_ids: BTreeSet<&SurfaceId> = BTreeSet::new();
    for surface in surfaces {
        zone_surface_ids.insert(&surface.id);
        direct_obj_ids.extend(direct_object_ids_of(surface));
    }

    let mut total_objects = 0_usize;
    let mut rls_protected_objects = 0_usize;
    for obj_id in direct_obj_ids {
        let Some(obj) = graph.object(&obj_id) else {
            continue;
        };
        total_objects += 1;
        if obj.rls_enabled == Some(true) || !obj.rls_matrix.is_empty() {
            rls_protected_objects += 1;
        }
    }

    let intent_ratio = if surface_count == 0 {
        1.0
    } else {
        intent_covered as f64 / surface_count as f64
    };
    let states_ratio = if total_states == 0 {
        1.0
    } else {
        covered_states as f64 / total_states as f64
    };
    let wireframe_ratio = if surface_count == 0 {
        1.0
    } else {
        wireframe_count as f64 / surface_count as f64
    };
    let rls_ratio = if total_objects == 0 {
        1.0
    } else {
        rls_protected_objects as f64 / total_objects as f64
    };

    let readiness_score =
        ((intent_ratio + states_ratio + wireframe_ratio + rls_ratio) * 25.0).round() as usize;

    let matching_parity: Vec<usize> = parity_reports
        .iter()
        .filter(|r| {
            zone_surface_ids.contains(&r.replacement_id) || zone_surface_ids.contains(&r.target_id)
        })
        .map(|r| r.parity_score)
        .collect();
    if !matching_parity.is_empty() {
        // Keep parity available in the summary below.
    }
    let parity_avg = if matching_parity.is_empty() {
        None
    } else {
        let sum: usize = matching_parity.iter().sum();
        Some((sum as f64 / matching_parity.len() as f64).round() as usize)
    };

    let sandbox_count = surfaces
        .iter()
        .filter(|s| s.status == SurfaceStatus::Sandbox)
        .count();
    let is_sandbox = surface_count > 0 && sandbox_count == surface_count;

    // Product uncertainty: missing intents (35%), missing states (30%), missing wireframes (20%),
    // missing scenario/rule anchors (15%).
    let missing_intents_ratio = 1.0 - intent_ratio;
    let missing_states_ratio = 1.0 - states_ratio;
    let missing_wf_ratio = 1.0 - wireframe_ratio;
    let has_scenarios = graph.scenarios().values().any(|sc| {
        sc.steps
            .iter()
            .any(|st| zone_surface_ids.contains(&st.surface_id))
    });
    let has_rules = graph.rules().values().any(|r| {
        r.surface_ids
            .iter()
            .any(|sid| zone_surface_ids.contains(sid))
    });
    let anchor_gap = if has_scenarios || has_rules { 0.0 } else { 1.0 };
    let product_uncertainty = ((missing_intents_ratio * 35.0)
        + (missing_states_ratio * 30.0)
        + (missing_wf_ratio * 20.0)
        + (anchor_gap * 15.0))
        .round() as usize;

    // Blast radius: cross-zone edges, shared direct objects, referenced ADR/rules, zone size.
    let cross_zone_edges = surfaces
        .iter()
        .flat_map(|s| s.edges.iter())
        .filter(|e| !zone_surface_ids.contains(&e.target_id))
        .count();
    let shared_objects = graph
        .surfaces()
        .values()
        .filter(|s| !zone_surface_ids.contains(&s.id) && s.status != SurfaceStatus::Deprecated)
        .flat_map(direct_object_ids_of)
        .filter(|oid| {
            surfaces
                .iter()
                .any(|zs| direct_object_ids_of(zs).contains(oid))
        })
        .collect::<BTreeSet<_>>()
        .len();
    let blast_radius_score =
        (surface_count * 3 + cross_zone_edges * 5 + shared_objects * 6).min(100);
    let risk_tier = if is_sandbox {
        "sandbox"
    } else if blast_radius_score >= 60 && product_uncertainty >= 45 {
        "high"
    } else if blast_radius_score >= 35 || product_uncertainty >= 60 {
        "medium"
    } else {
        "low"
    }
    .to_owned();

    FeatureReadinessSummary {
        zone,
        surface_count,
        intent_covered,
        states_covered_pct: states_covered_pct.min(100),
        wireframe_count,
        rls_protected_objects,
        total_objects,
        parity_avg,
        readiness_score: readiness_score.min(100),
        is_sandbox,
        sandbox_count,
        product_uncertainty: product_uncertainty.min(100),
        blast_radius_score,
        risk_tier,
    }
}

fn write_contract_header(md: &mut String, readiness: &FeatureReadinessSummary) {
    let _ = writeln!(md, "# Contrat de Fonctionnalité — {}", readiness.zone);
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- **Score de maturité** : `{}/100`",
        readiness.readiness_score
    );
    let _ = writeln!(md, "- **Surfaces actives** : `{}`", readiness.surface_count);
    let _ = writeln!(
        md,
        "- **Intentions documentées** : `{}/{}`",
        readiness.intent_covered, readiness.surface_count
    );
    let _ = writeln!(
        md,
        "- **Couverture des 5 états UI** : `{}%`",
        readiness.states_covered_pct
    );
    let _ = writeln!(
        md,
        "- **Wireframes définis** : `{}/{}`",
        readiness.wireframe_count, readiness.surface_count
    );
    let _ = writeln!(
        md,
        "- **Objets directs protégés (RLS)** : `{}/{}`",
        readiness.rls_protected_objects, readiness.total_objects
    );
    if let Some(parity) = readiness.parity_avg {
        let _ = writeln!(md, "- **Parité V1 ↔ V2 moyenne** : `{parity}%`");
    }
}

fn write_missing_states_section(md: &mut String, surfaces: &[&Surface]) {
    let _ = writeln!(md, "\n## 4. États UI manquants");
    let mut any_missing = false;
    for surface in surfaces {
        let missing = missing_states_for(surface);
        if missing.is_empty() {
            continue;
        }
        any_missing = true;
        let labels: Vec<String> = missing.iter().map(|s| format!("`{s:?}`")).collect();
        let _ = writeln!(md, "- **{}** : {}", surface.title, labels.join(", "));
    }
    if !any_missing {
        let _ = writeln!(
            md,
            "_Tous les états canoniques sont couverts ou N/A sur la zone._"
        );
    }
}

fn write_parity_section(
    md: &mut String,
    parity_reports: &[RedesignParityReport],
    zone_surface_ids: &BTreeSet<SurfaceId>,
) {
    let relevant: Vec<&RedesignParityReport> = parity_reports
        .iter()
        .filter(|r| {
            zone_surface_ids.contains(&r.replacement_id) || zone_surface_ids.contains(&r.target_id)
        })
        .collect();
    let _ = writeln!(md, "\n## 5. Écarts de parité (Refonte V1 ↔ V2)");
    if relevant.is_empty() {
        let _ = writeln!(
            md,
            "_Aucune paire de refonte V1 ↔ V2 détectée sur cette zone._"
        );
        return;
    }
    for report in relevant {
        let tag = if report.is_suggested {
            "suggérée"
        } else {
            "explicite"
        };
        let _ = writeln!(
            md,
            "- **{} → {}** ({tag}) : parité `{}/100`",
            report.target_title, report.replacement_title, report.parity_score
        );
        if !report.missing_states_vs_target.is_empty() {
            let st: Vec<String> = report
                .missing_states_vs_target
                .iter()
                .map(|s| format!("`{s:?}`"))
                .collect();
            let _ = writeln!(md, "  - États manquants : {}", st.join(", "));
        }
        if !report.missing_objects_vs_target.is_empty() {
            let _ = writeln!(
                md,
                "  - Objets manquants : {}",
                report.missing_objects_vs_target.join(", ")
            );
        }
        if !report.missing_rules_vs_target.is_empty() {
            let _ = writeln!(
                md,
                "  - Règles manquantes : {}",
                report.missing_rules_vs_target.join(", ")
            );
        }
        if !report.missing_outgoing_vs_target.is_empty() {
            let _ = writeln!(
                md,
                "  - Sorties manquantes : {}",
                report.missing_outgoing_vs_target.join(", ")
            );
        }
    }
}

fn write_feature_invariants_section(md: &mut String, objects: &[&routeloom_model::DomainObject]) {
    let _ = writeln!(
        md,
        "\n## 6. Invariants opérationnels, Cycles de vie & Profils de stress"
    );
    for obj in objects {
        if let Some(lc) = &obj.lifecycle {
            let _ = writeln!(
                md,
                "- **Cycle de vie `{}`** : initial `{}` · états `[{}]` · terminaux `[{}]` ({} transition(s))",
                obj.name,
                lc.initial_state,
                lc.states.join(", "),
                lc.terminal_states.join(", "),
                lc.transitions.len()
            );
        }
    }
    for line in crate::invariants::build_operational_invariants_markdown(objects) {
        let _ = writeln!(md, "- {line}");
    }
}

fn write_feature_signals_and_probes_summary(md: &mut String, surfaces: &[&Surface]) {
    let signal_entries: usize = surfaces.iter().map(|s| s.signals.len()).sum();
    let signal_occurrences: u64 = surfaces
        .iter()
        .flat_map(|s| s.signals.iter())
        .map(|sig| u64::from(sig.count))
        .sum();
    let probe_count: usize = surfaces.iter().map(|s| s.dom_probe_findings.len()).sum();

    if signal_entries == 0 && probe_count == 0 {
        return;
    }

    let mut sig_by_severity: BTreeMap<&str, usize> = BTreeMap::new();
    for sig in surfaces.iter().flat_map(|s| s.signals.iter()) {
        *sig_by_severity.entry(sig.severity.as_str()).or_insert(0) += 1;
    }
    let mut probe_by_severity: BTreeMap<&str, usize> = BTreeMap::new();
    for finding in surfaces.iter().flat_map(|s| s.dom_probe_findings.iter()) {
        *probe_by_severity
            .entry(finding.severity.as_str())
            .or_insert(0) += 1;
    }

    let _ = writeln!(md, "\n## 6 ter. Signaux terrain & Sondes DOM (agrégé)");
    let sig_detail = if sig_by_severity.is_empty() {
        String::new()
    } else {
        let parts: Vec<String> = sig_by_severity
            .into_iter()
            .map(|(k, v)| format!("{k}: {v}"))
            .collect();
        format!(" ({})", parts.join(", "))
    };
    let probe_detail = if probe_by_severity.is_empty() {
        String::new()
    } else {
        let parts: Vec<String> = probe_by_severity
            .into_iter()
            .map(|(k, v)| format!("{k}: {v}"))
            .collect();
        format!(" ({})", parts.join(", "))
    };
    let _ = writeln!(
        md,
        "- **Signaux terrain** : `{signal_entries}` entrée(s) · `{signal_occurrences}` occurrence(s){sig_detail}"
    );
    let _ = writeln!(
        md,
        "- **Sondes DOM** : `{probe_count}` anomalie(s){probe_detail}"
    );
}

impl ProductGraph {
    /// Builds risk-ranked zone review digests for the Truth-Driven loop.
    #[must_use]
    pub fn compute_wave_digests(&self, proposals: &[Proposal]) -> Vec<WaveDigestItem> {
        let readiness = self.compute_feature_readiness();
        let mut surface_zone: BTreeMap<SurfaceId, String> = BTreeMap::new();
        for s in self.surfaces().values() {
            surface_zone.insert(s.id.clone(), zone_key_of(s).to_owned());
        }

        let diagnostics = self.run_diagnostics(crate::graph::DiagnosticScope::All);
        let mut digests: Vec<WaveDigestItem> = readiness
            .into_iter()
            .map(|r| {
                let pending_proposals = proposals
                    .iter()
                    .filter(|p| {
                        p.state == ProposalState::Pending
                            && p.target_ref
                                .surface_id
                                .as_ref()
                                .and_then(|sid| surface_zone.get(sid))
                                .is_some_and(|z| z == &r.zone)
                    })
                    .count();
                let critical_findings = diagnostics
                    .items
                    .iter()
                    .filter(|item| {
                        matches!(
                            item.severity,
                            routeloom_model::DiagnosticSeverity::Error
                                | routeloom_model::DiagnosticSeverity::Warning
                        ) && item
                            .entity_id
                            .as_ref()
                            .and_then(|eid| eid.as_str().parse::<SurfaceId>().ok())
                            .and_then(|sid| surface_zone.get(&sid))
                            .is_some_and(|z| z == &r.zone)
                    })
                    .count();
                let summary = if r.is_sandbox {
                    format!(
                        "Zone sandbox ({} écran(s)) — informatif pur, 0 blocage CI.",
                        r.surface_count
                    )
                } else {
                    format!(
                        "Maturité {}/100 · Incertitude {}% · Blast {}% · {} alerte(s).",
                        r.readiness_score,
                        r.product_uncertainty,
                        r.blast_radius_score,
                        critical_findings
                    )
                };
                WaveDigestItem {
                    zone: r.zone,
                    risk_tier: r.risk_tier,
                    surface_count: r.surface_count,
                    sandbox_count: r.sandbox_count,
                    readiness_score: r.readiness_score,
                    product_uncertainty: r.product_uncertainty,
                    blast_radius_score: r.blast_radius_score,
                    pending_proposals,
                    critical_findings,
                    summary,
                }
            })
            .collect();

        digests.sort_by_key(|d| {
            let tier = match d.risk_tier.as_str() {
                "high" => 0_u8,
                "medium" => 1,
                "low" => 2,
                _ => 3,
            };
            (
                tier,
                std::cmp::Reverse(d.blast_radius_score),
                d.zone.clone(),
            )
        });
        digests
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use routeloom_model::{
        BindingConfidence, BindingOrigin, CanvasLayout, CodeBinding, DomainObject, EdgeKind,
        ErrorCost, Fidelity, Manifest, Persona, PersonaId, RevHash, RlsPermissions, RuleId,
        RuleSeverity, SurfaceEdge, SurfaceKind, SurfaceStates, TechComfort, TrackerLinksFile,
        UsageFrequency, WireframeSpec,
    };
    use routeloom_store::RepoSnapshot;

    fn make_surface(id: &str, title: &str, route: &str, zone: Option<&str>) -> Surface {
        let ts = Utc.with_ymd_and_hms(2026, 12, 24, 8, 0, 0).unwrap();
        let mut s = Surface {
            id: id.parse::<SurfaceId>().unwrap(),
            title: title.to_owned(),
            summary: format!("Discovered route {route}"),
            kind: SurfaceKind::Page,
            channel: None,
            fidelity: Fidelity::Intention,
            status: SurfaceStatus::Existing,
            archetype: None,
            zone: zone.map(str::to_owned),
            external_entry: false,
            object_refs: Vec::new(),
            direct_object_refs: Vec::new(),
            replaces_surface_id: None,
            code_binding: Some(CodeBinding {
                route_pattern: route.to_owned(),
                entry_file: format!("app{route}/page.tsx").parse().unwrap(),
                fingerprint: "00000000".to_owned(),
                origin: BindingOrigin::ScannerNextjs,
                confidence: BindingConfidence::Exact,
            }),
            states: SurfaceStates::default(),
            edges: Vec::new(),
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

    #[allow(clippy::too_many_lines)]
    fn seed_snapshot() -> RepoSnapshot {
        let ts = Utc.with_ymd_and_hms(2026, 12, 24, 8, 0, 0).unwrap();
        let pers_id: PersonaId = "pers_01j9fc00000000000000000001".parse().unwrap();
        let mut persona = Persona {
            id: pers_id.clone(),
            name: "Member".to_owned(),
            role: "member".to_owned(),
            plan: "pro".to_owned(),
            context: "Daily user".to_owned(),
            frequency: UsageFrequency::Daily,
            tech_comfort: TechComfort::Medium,
            error_cost: ErrorCost::Low,
            created_at: ts,
            updated_at: ts,
            rev_hash: "00000000".parse::<RevHash>().unwrap(),
            surface_access: BTreeMap::new(),
            validated_refs: BTreeMap::new(),
            field_constraints: None,
        };
        persona.refresh_rev_hash().unwrap();

        let obj_id: ObjectId = "obj_01j9fc00000000000000000001".parse().unwrap();
        let mut obj = DomainObject {
            id: obj_id.clone(),
            name: "Invoice".to_owned(),
            description: "Customer invoice".to_owned(),
            table_name: Some("invoices".to_owned()),
            rls_enabled: Some(true),
            created_at: ts,
            updated_at: ts,
            rev_hash: "00000000".parse::<RevHash>().unwrap(),
            endpoints: vec!["GET /api/invoices".to_owned()],
            fields: Vec::new(),
            raw_policies: Vec::new(),
            endpoint_audits: Vec::new(),
            rls_matrix: BTreeMap::from([(
                pers_id.clone(),
                RlsPermissions {
                    read: true,
                    create: true,
                    update: false,
                    delete: false,
                },
            )]),
            validated_refs: BTreeMap::new(),
            lifecycle: None,
        };
        obj.refresh_rev_hash().unwrap();

        let s1_id: SurfaceId = "surf_01j9fc00000000000000000001".parse().unwrap();
        let s2_id: SurfaceId = "surf_01j9fc00000000000000000002".parse().unwrap();
        let s3_id: SurfaceId = "surf_01j9fc00000000000000000003".parse().unwrap();
        let s4_id: SurfaceId = "surf_01j9fc00000000000000000004".parse().unwrap();

        let mut s1 = make_surface(s1_id.as_str(), "Invoices V1", "/app/invoices", Some("app"));
        s1.summary = "Manage billing invoices".to_owned();
        s1.direct_object_refs = vec![obj_id.clone()];
        s1.states = SurfaceStates {
            normal: StateCoverage::Covered,
            empty: StateCoverage::Covered,
            loading: StateCoverage::Covered,
            error: StateCoverage::Covered,
            unauthorized: StateCoverage::Na,
        };
        s1.wireframe = Some(WireframeSpec {
            blocks: vec![WireframeBlock {
                block_type: "data_table".to_owned(),
                label: "Invoices grid".to_owned(),
                intent: "List invoices".to_owned(),
                priority: ReadingPriority::P1,
                constraint: None,
                placement: Some("main".to_owned()),
                target_surface_id: None,
                graph_refs: Vec::new(),
                hidden_for_personas: Vec::new(),
            }],
        });
        s1.edges.push(SurfaceEdge {
            target_id: s3_id.clone(),
            kind: EdgeKind::Navigation,
            trigger: Some("Open settings".to_owned()),
            from_state: None,
            to_state: None,
            preserves_context: None,
        });
        s1.refresh_rev_hash().unwrap();

        let mut s2 = make_surface(
            s2_id.as_str(),
            "Invoices V2",
            "/app/v2/invoices",
            Some("app/v2"),
        );
        s2.replaces_surface_id = Some(s1_id.clone());
        s2.direct_object_refs = vec![obj_id.clone()];
        s2.states = SurfaceStates {
            normal: StateCoverage::Covered,
            empty: StateCoverage::Missing,
            loading: StateCoverage::Missing,
            error: StateCoverage::Covered,
            unauthorized: StateCoverage::Na,
        };
        s2.refresh_rev_hash().unwrap();

        let s3 = make_surface(s3_id.as_str(), "Unclassified", "/misc", None);
        let mut s4 = make_surface(s4_id.as_str(), "Legacy", "/legacy", Some("app"));
        s4.status = SurfaceStatus::Deprecated;
        s4.refresh_rev_hash().unwrap();

        let mut rule = BusinessRule {
            id: "rm_01j9fc00000000000000000001".parse::<RuleId>().unwrap(),
            code: "RM-101".to_owned(),
            title: "Positive total".to_owned(),
            statement: "Invoice total must be positive.".to_owned(),
            severity: RuleSeverity::Must,
            object_id: Some(obj_id.clone()),
            created_at: ts,
            updated_at: ts,
            rev_hash: "00000000".parse::<RevHash>().unwrap(),
            surface_ids: vec![s1_id.clone()],
            validated_refs: BTreeMap::new(),
        };
        rule.refresh_rev_hash().unwrap();

        RepoSnapshot {
            manifest: Manifest::new("Feature Contract Test", ""),
            decisions: BTreeMap::new(),
            surfaces: BTreeMap::from([(s1_id, s1), (s2_id, s2), (s3_id, s3), (s4_id, s4)]),
            personas: BTreeMap::from([(pers_id, persona)]),
            scenarios: BTreeMap::new(),
            rules: BTreeMap::from([(rule.id.clone(), rule)]),
            objects: BTreeMap::from([(obj_id, obj)]),
            design: None,
            tracker_links: TrackerLinksFile::default(),
            layout: CanvasLayout::default(),
            proposals: BTreeMap::new(),
            parse_errors: Vec::new(),
        }
    }

    #[test]
    fn computes_feature_readiness_per_zone_with_parity_and_unclassified() {
        let graph = ProductGraph::from_snapshot(seed_snapshot());
        let summary = graph.compute_feature_readiness();
        assert_eq!(summary.len(), 3);

        let app = summary.iter().find(|z| z.zone == "app").expect("app zone");
        assert_eq!(app.surface_count, 1); // deprecated excluded
        assert_eq!(app.intent_covered, 1);
        assert_eq!(app.states_covered_pct, 100);
        assert_eq!(app.wireframe_count, 1);
        assert_eq!(app.rls_protected_objects, 1);
        assert_eq!(app.total_objects, 1);
        assert_eq!(app.readiness_score, 100);
        assert!(app.parity_avg.is_some());

        let app_v2 = summary
            .iter()
            .find(|z| z.zone == "app/v2")
            .expect("app/v2 zone");
        assert_eq!(app_v2.surface_count, 1);
        assert_eq!(app_v2.intent_covered, 0); // still "Discovered route ..."
        assert_eq!(app_v2.wireframe_count, 0);
        assert_eq!(app_v2.states_covered_pct, 60);
        assert!(app_v2.parity_avg.is_some());
        assert!(app_v2.readiness_score < 100);

        let unclass = summary
            .iter()
            .find(|z| z.zone == UNCLASSIFIED_ZONE)
            .expect("non-classé zone");
        assert_eq!(unclass.surface_count, 1);
        assert_eq!(unclass.total_objects, 0);
        assert_eq!(unclass.parity_avg, None);
        // 0% intent, 20% states (default normal? no, default Missing), 0% wireframe, 100% RLS (no objects) => 25
        assert_eq!(unclass.readiness_score, 25);
    }

    #[test]
    fn compiles_feature_contract_markdown_and_rejects_unknown_zone() {
        let graph = ProductGraph::from_snapshot(seed_snapshot());
        assert!(graph.compile_feature_contract("does-not-exist").is_err());

        let contract = graph.compile_feature_contract("app").expect("app contract");
        assert_eq!(contract.zone, "app");
        assert_eq!(contract.surface_count, 1);
        assert!(contract.estimated_tokens > 0);
        assert!(contract
            .markdown
            .contains("# Contrat de Fonctionnalité — app"));
        assert!(contract.markdown.contains("Invoices V1"));
        assert!(contract.markdown.contains("Manage billing invoices"));
        assert!(contract.markdown.contains("Invoices grid"));
        assert!(contract.markdown.contains("Invoice"));
        assert!(contract.markdown.contains("RM-101"));
        assert!(contract.markdown.contains("hors zone"));
        assert!(contract.markdown.contains("Invoices V2"));

        // Zones with `/` work seamlessly.
        let v2_contract = graph
            .compile_feature_contract("app/v2")
            .expect("app/v2 contract");
        assert_eq!(v2_contract.zone, "app/v2");
        assert!(v2_contract.markdown.contains("Blocs proposés (archétype)"));
        assert!(v2_contract.markdown.contains("Empty"));
    }
}
