//! Multi-axis `SaaS` readiness and audit report builder.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use chrono::Utc;
use routeloom_model::{
    ApiEndpointSummary, AuditActionItem, AuditAxisScore, AuditReport, DecisionStatus,
    DiagnosticCode, DiagnosticSeverity, EntityId, ExternalAuditFinding, StateCoverage, SurfaceId,
    SurfaceStatus,
};

use crate::contrast::compute_design_contrasts;
use crate::graph::{
    is_e2e_target_surface, is_public_convention_api_path, state_coverage, DiagnosticScope,
    ProductGraph,
};

const MAX_ACTION_ITEMS: usize = 50;

impl ProductGraph {
    /// Computes the deterministic 6-axis product audit report (`security`, `states`,
    /// `ergonomics`, `e2e`, `design`, `truth`) along with API summaries, WCAG checks,
    /// prioritized actions, and a paste-ready agent Markdown brief.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn build_audit_report(&self) -> AuditReport {
        self.build_audit_report_with_migrations(Vec::new())
    }

    /// Computes the 6-axis product audit report enriched with SQL Expand/Contract lint findings.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn build_audit_report_with_migrations(
        &self,
        migration_lints: Vec<routeloom_model::MigrationLintFinding>,
    ) -> AuditReport {
        self.build_audit_report_full(migration_lints, Vec::new())
    }

    /// Computes the 6-axis product audit report enriched with SQL Expand/Contract lint findings
    /// and correlated external open-source audit findings (SARIF/Lighthouse/Knip/`axe-core`).
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn build_audit_report_full(
        &self,
        mut migration_lints: Vec<routeloom_model::MigrationLintFinding>,
        external_findings: Vec<ExternalAuditFinding>,
    ) -> AuditReport {
        let project_name = self.snapshot().manifest.project.name.clone();
        let diagnostics = self.run_diagnostics(DiagnosticScope::All);

        // Cross-reference SQL findings with active surfaces using those tables.
        for finding in &mut migration_lints {
            if let Some(table) = finding.table_name.as_deref() {
                let t_low = table.to_ascii_lowercase();
                let mut impacted = Vec::new();
                for surface in self.surfaces().values() {
                    if surface.status == SurfaceStatus::Deprecated {
                        continue;
                    }
                    let hits_obj = surface.object_refs.iter().any(|oid| {
                        self.object(oid).is_some_and(|obj| {
                            obj.table_name
                                .as_deref()
                                .is_some_and(|tn| tn.eq_ignore_ascii_case(&t_low))
                        })
                    });
                    if hits_obj {
                        impacted.push(surface.id.clone());
                    }
                }
                finding.impacted_surface_ids = impacted;
            }
        }

        let api_endpoints = self.collect_api_endpoint_summaries();
        let contrast_checks = self
            .snapshot()
            .design
            .as_ref()
            .map_or_else(Vec::new, compute_design_contrasts);

        let (e2e_covered_surfaces, e2e_target_surfaces, untested_surface_ids) =
            self.compute_e2e_coverage();

        let security_axis = self.score_security(&diagnostics, &api_endpoints);
        let states_axis = self.score_states();
        let ergonomics_axis = self.score_ergonomics(&diagnostics);
        let e2e_axis = self.score_e2e(e2e_covered_surfaces, e2e_target_surfaces);
        let design_axis = self.score_design(&contrast_checks);
        let truth_axis = self.score_truth();

        let mut axes = vec![
            security_axis,
            states_axis,
            ergonomics_axis,
            e2e_axis,
            design_axis,
            truth_axis,
        ];

        // Apply bounded penalties per axis for correlated external audit findings.
        let mut ext_tools_set: BTreeSet<String> = BTreeSet::new();
        for f in &external_findings {
            ext_tools_set.insert(f.tool.clone());
        }
        let external_tools_used: Vec<String> = ext_tools_set.into_iter().collect();

        if !external_findings.is_empty() {
            for axis in &mut axes {
                let mut penalty = 0_u32;
                let mut ext_issues = 0_usize;
                for f in external_findings.iter().filter(|f| f.axis == axis.key) {
                    match f.severity {
                        DiagnosticSeverity::Error => {
                            penalty += 5;
                            ext_issues += 1;
                        }
                        DiagnosticSeverity::Warning => {
                            penalty += 2;
                            ext_issues += 1;
                        }
                        DiagnosticSeverity::Info => {}
                    }
                }
                if penalty > 0 {
                    let bounded = penalty.min(20);
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        axis.score = axis.score.saturating_sub(bounded as u8);
                    }
                    axis.issues_count += ext_issues;
                    let _ = write!(axis.summary, " · +{ext_issues} extern.");
                }
            }
        }

        // Weighted score: security 25%, states 20%, ergonomics 20%, e2e 15%, design 10%, truth 10%.
        let weighted = u32::from(axes[0].score) * 25
            + u32::from(axes[1].score) * 20
            + u32::from(axes[2].score) * 20
            + u32::from(axes[3].score) * 15
            + u32::from(axes[4].score) * 10
            + u32::from(axes[5].score) * 10;
        #[allow(clippy::cast_possible_truncation)]
        let global_score = ((weighted + 50) / 100).min(100) as u8;

        let mut action_items = build_action_items(
            &diagnostics,
            &contrast_checks,
            &api_endpoints,
            &untested_surface_ids,
            self,
        );
        for (idx, lint) in migration_lints.iter().take(10).enumerate() {
            action_items.push(AuditActionItem {
                id: format!("sql:{idx}"),
                severity: lint.severity,
                axis: "security".to_owned(),
                title: format!("Migration SQL `{}` ({})", lint.kind, lint.file),
                detail: lint.message.clone(),
                entity_id: lint
                    .impacted_surface_ids
                    .first()
                    .cloned()
                    .map(EntityId::from),
                target_tab: "audit".to_owned(),
            });
        }
        for f in external_findings.iter().take(20) {
            let loc = f
                .file_path
                .as_deref()
                .map(|fp| {
                    f.line
                        .map_or_else(|| fp.to_owned(), |l| format!("{fp}:{l}"))
                })
                .or_else(|| f.url.clone())
                .unwrap_or_default();
            let detail = if loc.is_empty() {
                f.message.clone()
            } else {
                format!("{} ({loc})", f.message)
            };
            let entity_id = f
                .surface_ids
                .first()
                .cloned()
                .map(EntityId::from)
                .or_else(|| f.object_ids.first().cloned().map(EntityId::from));
            let target_tab = if f.surface_ids.is_empty() {
                "audit".to_owned()
            } else {
                "canvas".to_owned()
            };
            action_items.push(AuditActionItem {
                id: format!("ext:{}", f.id),
                severity: f.severity,
                axis: f.axis.clone(),
                title: format!("[{}] {}", f.tool, f.rule_id),
                detail,
                entity_id,
                target_tab,
            });
        }
        action_items.sort_by_key(|a| severity_rank(a.severity));
        action_items.truncate(MAX_ACTION_ITEMS);

        let markdown_brief = render_markdown_brief(
            &project_name,
            global_score,
            &axes,
            &api_endpoints,
            &contrast_checks,
            e2e_covered_surfaces,
            e2e_target_surfaces,
            &action_items,
            &external_findings,
            &external_tools_used,
        );

        AuditReport {
            project_name,
            generated_at: Utc::now(),
            global_score,
            axes,
            action_items,
            contrast_checks,
            api_endpoints,
            e2e_covered_surfaces,
            e2e_target_surfaces,
            untested_surface_ids,
            migration_lints,
            external_findings,
            external_tools_used,
            markdown_brief,
        }
    }

    fn collect_api_endpoint_summaries(&self) -> Vec<ApiEndpointSummary> {
        let mut map: BTreeMap<(String, String), ApiEndpointSummary> = BTreeMap::new();
        for obj in self.objects().values() {
            for ep in &obj.endpoint_audits {
                let key = (ep.path.clone(), ep.method.clone());
                let entry = map.entry(key).or_insert_with(|| ApiEndpointSummary {
                    method: ep.method.clone(),
                    path: ep.path.clone(),
                    source_file: ep.source_file.clone(),
                    auth_guard: ep.auth_guard.clone(),
                    uses_admin_client: ep.uses_admin_client,
                    is_public_webhook: ep.is_public_webhook,
                    object_ids: Vec::new(),
                    risk: "ok".to_owned(),
                });
                if entry.auth_guard.is_none() && ep.auth_guard.is_some() {
                    entry.auth_guard.clone_from(&ep.auth_guard);
                }
                entry.uses_admin_client |= ep.uses_admin_client;
                entry.is_public_webhook |= ep.is_public_webhook;
                if !entry.object_ids.contains(&obj.id) {
                    entry.object_ids.push(obj.id.clone());
                }
            }
        }

        let mut list: Vec<ApiEndpointSummary> = map
            .into_values()
            .map(|mut ep| {
                ep.risk = classify_api_risk(&ep).to_owned();
                ep
            })
            .collect();

        list.sort_by(|a, b| {
            risk_rank(&a.risk)
                .cmp(&risk_rank(&b.risk))
                .then_with(|| a.path.cmp(&b.path))
                .then_with(|| a.method.cmp(&b.method))
        });
        list
    }

    fn compute_e2e_coverage(&self) -> (usize, usize, Vec<SurfaceId>) {
        let covered_ids = self.e2e_covered_surface_ids();
        let mut target = 0_usize;
        let mut covered = 0_usize;
        let mut untested = Vec::new();
        for surface in self.surfaces().values() {
            if !is_e2e_target_surface(surface) {
                continue;
            }
            target += 1;
            if covered_ids.contains(&surface.id) {
                covered += 1;
            } else {
                untested.push(surface.id.clone());
            }
        }
        (covered, target, untested)
    }

    fn score_security(
        &self,
        diagnostics: &routeloom_model::DiagnosticReport,
        api_endpoints: &[ApiEndpointSummary],
    ) -> AuditAxisScore {
        let total_objects = self.objects().len();
        let rls_protected = self
            .objects()
            .values()
            .filter(|o| o.rls_enabled == Some(true) || !o.rls_matrix.is_empty())
            .count();
        let rls_pct = (rls_protected * 100)
            .checked_div(total_objects)
            .unwrap_or(100);

        let guarded_or_public = api_endpoints.iter().filter(|e| e.risk == "ok").count();
        let api_pct = if api_endpoints.is_empty() {
            100
        } else {
            (guarded_or_public * 100) / api_endpoints.len()
        };

        let asymmetries = diagnostics
            .items
            .iter()
            .filter(|i| i.code == DiagnosticCode::RlsUiAsymmetry)
            .count();
        let high_risk_api = api_endpoints.iter().filter(|e| e.risk == "high").count();
        let missing_rls = total_objects.saturating_sub(rls_protected);

        let base = if api_endpoints.is_empty() {
            rls_pct
        } else {
            (rls_pct * 65 + api_pct * 35) / 100
        };
        let penalty = asymmetries * 5 + high_risk_api * 8;
        let score = clamp_u8(base.saturating_sub(penalty));
        let issues_count =
            missing_rls + asymmetries + api_endpoints.iter().filter(|e| e.risk != "ok").count();

        let summary = format!(
            "{rls_protected}/{total_objects} tables RLS · {guarded_or_public}/{} API gardées",
            api_endpoints.len()
        );
        AuditAxisScore {
            key: "security".to_owned(),
            label: "Sécurité & RLS".to_owned(),
            score,
            summary,
            issues_count,
        }
    }

    fn score_states(&self) -> AuditAxisScore {
        let mut applicable = 0_usize;
        let mut covered = 0_usize;
        for surface in self.surfaces().values() {
            if matches!(
                surface.status,
                SurfaceStatus::Deprecated | SurfaceStatus::Ghost
            ) || surface.kind == routeloom_model::SurfaceKind::OffApp
            {
                continue;
            }
            for key in [
                routeloom_model::SurfaceStateKey::Normal,
                routeloom_model::SurfaceStateKey::Empty,
                routeloom_model::SurfaceStateKey::Loading,
                routeloom_model::SurfaceStateKey::Error,
                routeloom_model::SurfaceStateKey::Unauthorized,
            ] {
                let cov = state_coverage(surface, key);
                if cov == StateCoverage::Na {
                    continue;
                }
                applicable += 1;
                if matches!(cov, StateCoverage::Covered | StateCoverage::Draft) {
                    covered += 1;
                }
            }
        }
        let missing = applicable.saturating_sub(covered);
        let score = (covered * 100)
            .checked_div(applicable)
            .map_or(100, clamp_u8);
        AuditAxisScore {
            key: "states".to_owned(),
            label: "États UI".to_owned(),
            score,
            summary: format!("{covered}/{applicable} états couverts ({missing} manquants)"),
            issues_count: missing,
        }
    }

    fn score_e2e(&self, covered: usize, target: usize) -> AuditAxisScore {
        let score = if target == 0 {
            100
        } else if self.scenarios().is_empty() {
            0
        } else {
            clamp_u8((covered * 100) / target)
        };
        let missing = target.saturating_sub(covered);
        AuditAxisScore {
            key: "e2e".to_owned(),
            label: "Couverture E2E".to_owned(),
            score,
            summary: format!("{covered}/{target} routes interactives testées"),
            issues_count: missing,
        }
    }

    fn score_design(&self, contrasts: &[routeloom_model::ContrastCheckResult]) -> AuditAxisScore {
        let glossary_hits: usize = self
            .surfaces()
            .values()
            .filter(|s| s.status != SurfaceStatus::Deprecated)
            .map(|s| {
                s.signals
                    .iter()
                    .filter(|sig| sig.source == "design-glossary")
                    .count()
            })
            .sum();

        let mut axis = if let Some(design) = &self.snapshot().design {
            if contrasts.is_empty() {
                AuditAxisScore {
                    key: "design".to_owned(),
                    label: "Design & WCAG".to_owned(),
                    score: 75,
                    summary: format!(
                        "{} tokens · aucune paire fg/bg auto-appariée",
                        design.tokens.len()
                    ),
                    issues_count: 0,
                }
            } else {
                let passing = contrasts.iter().filter(|c| c.aa_normal).count();
                let failing = contrasts.len().saturating_sub(passing);
                let pct = (passing * 100) / contrasts.len();
                let score = clamp_u8(20 + (pct * 80) / 100);
                AuditAxisScore {
                    key: "design".to_owned(),
                    label: "Design & WCAG".to_owned(),
                    score,
                    summary: format!(
                        "{passing}/{} paires AA normal · {} tokens",
                        contrasts.len(),
                        design.tokens.len()
                    ),
                    issues_count: failing,
                }
            }
        } else {
            AuditAxisScore {
                key: "design".to_owned(),
                label: "Design & WCAG".to_owned(),
                score: 40,
                summary: "Aucun Contrat Design System détecté".to_owned(),
                issues_count: 1,
            }
        };

        if glossary_hits > 0 {
            let penalty = u8::try_from((glossary_hits * 3).min(15)).unwrap_or(15);
            axis.score = axis.score.saturating_sub(penalty);
            axis.issues_count += glossary_hits;
            let _ = write!(axis.summary, " · {glossary_hits} terme(s) banni(s)");
        }
        axis
    }

    fn score_truth(&self) -> AuditAxisScore {
        let active_surfaces: Vec<_> = self
            .surfaces()
            .values()
            .filter(|s| s.status != SurfaceStatus::Deprecated)
            .collect();
        let with_intent = active_surfaces
            .iter()
            .filter(|s| !s.summary.trim().is_empty() && !s.summary.starts_with("Discovered route "))
            .count();
        let intent_pct = if active_surfaces.is_empty() {
            100
        } else {
            (with_intent * 100) / active_surfaces.len()
        };

        let active_decisions = self
            .decisions()
            .values()
            .filter(|d| d.status == DecisionStatus::Active)
            .count();
        let rules_count = self.rules().len();
        let decision_bonus = if active_decisions > 0 { 25 } else { 0 };
        let rules_bonus = if rules_count > 0 { 20 } else { 0 };

        let parity_reports = self.compute_redesign_parity();
        let parity_score = if parity_reports.is_empty() {
            55
        } else {
            let sum: usize = parity_reports.iter().map(|p| p.parity_score).sum();
            sum / parity_reports.len()
        };

        let raw =
            (intent_pct * 40) / 100 + decision_bonus + rules_bonus + (parity_score * 15) / 100;
        let score = clamp_u8(raw);
        let missing_intents = active_surfaces.len().saturating_sub(with_intent);

        AuditAxisScore {
            key: "truth".to_owned(),
            label: "Vérité produit".to_owned(),
            score,
            summary: format!(
                "{with_intent}/{} intentions · {active_decisions} ADR · {rules_count} RM",
                active_surfaces.len()
            ),
            issues_count: missing_intents,
        }
    }

    fn score_ergonomics(&self, diagnostics: &routeloom_model::DiagnosticReport) -> AuditAxisScore {
        let active_surfaces = self
            .surfaces()
            .values()
            .filter(|s| s.status != SurfaceStatus::Deprecated)
            .count();
        let denom = active_surfaces.max(10);
        let overloaded = diagnostics
            .items
            .iter()
            .filter(|i| i.code == DiagnosticCode::SurfaceCognitiveOverload)
            .count();
        let orphans = diagnostics
            .items
            .iter()
            .filter(|i| i.code == DiagnosticCode::OrphanSurface)
            .count();
        let dead_ends = diagnostics
            .items
            .iter()
            .filter(|i| i.code == DiagnosticCode::DeadEndSurface)
            .count();
        let penalty = (overloaded * 120 + orphans * 150 + dead_ends * 100) / denom;
        let score = clamp_u8(100_usize.saturating_sub(penalty));
        let issues_count = overloaded + orphans + dead_ends;
        AuditAxisScore {
            key: "ergonomics".to_owned(),
            label: "Ergonomie & Graphe".to_owned(),
            score,
            summary: format!(
                "{overloaded} surchargées · {orphans} orphelines · {dead_ends} culs-de-sac"
            ),
            issues_count,
        }
    }
}

fn classify_api_risk(ep: &ApiEndpointSummary) -> &'static str {
    if ep.auth_guard.is_some() || ep.is_public_webhook || is_public_convention_api_path(&ep.path) {
        return "ok";
    }
    if ep.uses_admin_client {
        return "high";
    }
    if matches!(ep.method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE") {
        return "medium";
    }
    "low"
}

fn risk_rank(risk: &str) -> u8 {
    match risk {
        "high" => 0,
        "medium" => 1,
        "low" => 2,
        _ => 3,
    }
}

fn clamp_u8(v: usize) -> u8 {
    u8::try_from(v.min(100)).unwrap_or(100)
}

fn format_endpoint_label(method: &str, path: &str) -> String {
    let prefix = format!("{method} ");
    if path.starts_with(&prefix) {
        path.to_owned()
    } else {
        format!("{method} {path}")
    }
}

#[allow(clippy::too_many_lines)]
fn build_action_items(
    diagnostics: &routeloom_model::DiagnosticReport,
    contrasts: &[routeloom_model::ContrastCheckResult],
    api_endpoints: &[ApiEndpointSummary],
    untested_surfaces: &[SurfaceId],
    graph: &ProductGraph,
) -> Vec<AuditActionItem> {
    let mut items = Vec::new();
    let mut seen_ids: BTreeSet<String> = BTreeSet::new();

    for ep in api_endpoints {
        if ep.risk == "high" {
            let id = format!("api:{}:{}", ep.method, ep.path);
            if seen_ids.insert(id.clone()) {
                items.push(AuditActionItem {
                    id,
                    severity: DiagnosticSeverity::Error,
                    axis: "security".to_owned(),
                    title: format!(
                        "API privilégiée non gardée : {}",
                        format_endpoint_label(&ep.method, &ep.path)
                    ),
                    detail: format!(
                        "Utilise un client service_role/admin sans garde d'auth détectée ({}).",
                        ep.source_file
                    ),
                    entity_id: ep.object_ids.first().cloned().map(EntityId::from),
                    target_tab: "rules".to_owned(),
                });
            }
        }
    }

    for (idx, diag) in diagnostics.items.iter().enumerate() {
        if matches!(
            diag.code,
            DiagnosticCode::ApiEndpointUnauthenticated | DiagnosticCode::SurfaceWithoutE2e
        ) {
            continue;
        }
        let (axis, target_tab) = match diag.code {
            DiagnosticCode::ObjectMissingRls
            | DiagnosticCode::RlsUiAsymmetry
            | DiagnosticCode::ApiEndpointUnauthenticated
            | DiagnosticCode::SurfaceWithoutE2e
            | DiagnosticCode::DestructiveSqlMigration => ("security", "rules"),
            DiagnosticCode::LifecycleInvalidTransition => ("truth", "rules"),
            DiagnosticCode::MissingState => ("states", "matrix"),
            DiagnosticCode::SurfaceCognitiveOverload
            | DiagnosticCode::WireframeUnrepresentedRule
            | DiagnosticCode::WireframeOrphanBlock => ("ergonomics", "wireframe"),
            DiagnosticCode::OrphanSurface | DiagnosticCode::DeadEndSurface => {
                ("ergonomics", "canvas")
            }
            DiagnosticCode::ScenarioEmpty
            | DiagnosticCode::ScenarioBlockedStep
            | DiagnosticCode::ScenarioMissingStepState
            | DiagnosticCode::ScenarioBrokenTransition => ("e2e", "scenarios"),
            DiagnosticCode::DecisionCycle
            | DiagnosticCode::MissingRef
            | DiagnosticCode::DuplicateCode
            | DiagnosticCode::StaleElement
            | DiagnosticCode::StaleTrackerTicket
            | DiagnosticCode::RuleUnbound => ("truth", "cockpit"),
        };
        if diag.severity == DiagnosticSeverity::Info && diag.code == DiagnosticCode::MissingState {
            continue;
        }
        items.push(AuditActionItem {
            id: format!("diag:{idx}"),
            severity: diag.severity,
            axis: axis.to_owned(),
            title: format!("{:?}", diag.code),
            detail: diag.message.clone(),
            entity_id: diag.entity_id.clone(),
            target_tab: target_tab.to_owned(),
        });
    }

    for c in contrasts.iter().filter(|c| !c.aa_normal).take(8) {
        items.push(AuditActionItem {
            id: format!("wcag:{}:{}", c.fg_token, c.bg_token),
            severity: DiagnosticSeverity::Warning,
            axis: "design".to_owned(),
            title: format!(
                "Contraste WCAG insuffisant : {} / {}",
                c.fg_token, c.bg_token
            ),
            detail: format!(
                "Ratio {:.2}:1 (AA normal ≥ 4.50:1) — {} sur {}.",
                f64::from(c.ratio_x100) / 100.0,
                c.fg_value,
                c.bg_value
            ),
            entity_id: None,
            target_tab: "design".to_owned(),
        });
    }

    for surface in graph
        .surfaces()
        .values()
        .filter(|s| s.status != SurfaceStatus::Deprecated)
    {
        for sig in surface
            .signals
            .iter()
            .filter(|s| s.source == "design-glossary")
            .take(5)
        {
            items.push(AuditActionItem {
                id: format!("glossary:{}:{}", surface.id, sig.id),
                severity: DiagnosticSeverity::Warning,
                axis: "design".to_owned(),
                title: format!("Glossaire UI non conforme sur {}", surface.title),
                detail: sig.summary.clone(),
                entity_id: Some(EntityId::from(surface.id.clone())),
                target_tab: "canvas".to_owned(),
            });
        }
    }

    for sid in untested_surfaces.iter().take(10) {
        let label = graph
            .surface(sid)
            .map_or_else(|| sid.to_string(), |s| s.title.clone());
        items.push(AuditActionItem {
            id: format!("e2e:{sid}"),
            severity: DiagnosticSeverity::Info,
            axis: "e2e".to_owned(),
            title: format!("Route sans test E2E : {label}"),
            detail: "Aucun scénario Playwright ne visite cette surface interactive.".to_owned(),
            entity_id: Some(EntityId::from(sid.clone())),
            target_tab: "matrix".to_owned(),
        });
    }

    items.sort_by_key(|a| severity_rank(a.severity));
    items.truncate(MAX_ACTION_ITEMS);
    items
}

const fn severity_rank(sev: DiagnosticSeverity) -> u8 {
    match sev {
        DiagnosticSeverity::Error => 0,
        DiagnosticSeverity::Warning => 1,
        DiagnosticSeverity::Info => 2,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_markdown_brief(
    project_name: &str,
    global_score: u8,
    axes: &[AuditAxisScore],
    api_endpoints: &[ApiEndpointSummary],
    contrasts: &[routeloom_model::ContrastCheckResult],
    e2e_covered: usize,
    e2e_target: usize,
    action_items: &[AuditActionItem],
    external_findings: &[ExternalAuditFinding],
    external_tools_used: &[String],
) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Audit RouteLoom — {project_name} ({global_score}/100)\n"
    );
    let _ = writeln!(out, "## Scores par axe\n");
    let _ = writeln!(out, "| Axe | Score | Synthèse |");
    let _ = writeln!(out, "| --- | ---: | --- |");
    for axis in axes {
        let _ = writeln!(
            out,
            "| {} | {}/100 | {} |",
            axis.label, axis.score, axis.summary
        );
    }
    out.push('\n');

    let risky_api: Vec<_> = api_endpoints.iter().filter(|e| e.risk != "ok").collect();
    if !risky_api.is_empty() {
        let _ = writeln!(out, "## Endpoints API à vérifier ({})\n", risky_api.len());
        for ep in risky_api.iter().take(20) {
            let admin = if ep.uses_admin_client {
                " · `service_role`"
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "- **[{}]** `{}`{admin} — `{}`",
                ep.risk.to_uppercase(),
                format_endpoint_label(&ep.method, &ep.path),
                ep.source_file
            );
        }
        out.push('\n');
    }

    let failing_wcag: Vec<_> = contrasts.iter().filter(|c| !c.aa_normal).collect();
    if !failing_wcag.is_empty() {
        let _ = writeln!(
            out,
            "## Contrastes WCAG AA en échec ({})\n",
            failing_wcag.len()
        );
        for c in failing_wcag.iter().take(10) {
            let _ = writeln!(
                out,
                "- `{}` sur `{}` : **{:.2}:1** (`{}` / `{}`)",
                c.fg_token,
                c.bg_token,
                f64::from(c.ratio_x100) / 100.0,
                c.fg_value,
                c.bg_value
            );
        }
        out.push('\n');
    }

    let _ = writeln!(
        out,
        "## Couverture E2E\n\n{e2e_covered}/{e2e_target} routes interactives couvertes.\n"
    );

    if !external_findings.is_empty() {
        let tools_label = external_tools_used.join(", ");
        let _ = writeln!(
            out,
            "## Moteurs Open Source Fédérés ({} constats · {tools_label})\n",
            external_findings.len()
        );
        for f in external_findings.iter().take(15) {
            let loc = f
                .file_path
                .as_deref()
                .map(|fp| {
                    f.line
                        .map_or_else(|| format!("`{fp}`"), |l| format!("`{fp}:{l}`"))
                })
                .or_else(|| f.url.as_deref().map(|u| format!("`{u}`")))
                .unwrap_or_else(|| "`global`".to_owned());
            let _ = writeln!(
                out,
                "- **[{} / {:?}]** `{}` ({loc}) — {}",
                f.tool, f.severity, f.rule_id, f.message
            );
        }
        out.push('\n');
    }

    if !action_items.is_empty() {
        let _ = writeln!(out, "## Actions prioritaires (top 15)\n");
        for item in action_items.iter().take(15) {
            let _ = writeln!(
                out,
                "- **[{:?}]** ({}) {} — {}",
                item.severity, item.axis, item.title, item.detail
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::format_endpoint_label;
    use crate::ProductGraph;
    use chrono::Utc;
    use routeloom_model::{
        DiagnosticCode, DiagnosticItem, DiagnosticReport, DiagnosticSeverity, Fidelity, Manifest,
        RevHash, Surface, SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus,
    };
    use routeloom_store::RepoSnapshot;
    use std::collections::BTreeMap;

    fn make_graph_with_surfaces(count: usize) -> ProductGraph {
        let now = Utc::now();
        let rev: RevHash = "00000000".parse().expect("rev");
        let mut surfaces = BTreeMap::new();
        for i in 0..count {
            let sid: SurfaceId = format!("surf_01j00000000000000000000{:03}", i + 1)
                .parse()
                .expect("sid");
            surfaces.insert(
                sid.clone(),
                Surface {
                    id: sid,
                    title: format!("Page {i}"),
                    summary: String::new(),
                    kind: SurfaceKind::Page,
                    channel: None,
                    fidelity: Fidelity::Intention,
                    status: SurfaceStatus::Existing,
                    archetype: None,
                    zone: None,
                    external_entry: false,
                    object_refs: Vec::new(),
                    direct_object_refs: Vec::new(),
                    replaces_surface_id: None,
                    code_binding: None,
                    states: SurfaceStates::default(),
                    edges: Vec::new(),
                    signals: Vec::new(),
                    dom_probe_findings: Vec::new(),
                    wireframe: None,
                    validated_refs: BTreeMap::new(),
                    created_at: now,
                    updated_at: now,
                    rev_hash: rev.clone(),
                },
            );
        }
        ProductGraph::from_snapshot(RepoSnapshot {
            manifest: Manifest::new("demo", "demo"),
            decisions: BTreeMap::new(),
            surfaces,
            personas: BTreeMap::new(),
            scenarios: BTreeMap::new(),
            rules: BTreeMap::new(),
            objects: BTreeMap::new(),
            design: None,
            proposals: BTreeMap::new(),
            layout: routeloom_model::CanvasLayout::default(),
            tracker_links: routeloom_model::TrackerLinksFile::default(),
            parse_errors: Vec::new(),
        })
    }

    fn diag_item(code: DiagnosticCode) -> DiagnosticItem {
        DiagnosticItem {
            code,
            severity: DiagnosticSeverity::Warning,
            entity_id: None,
            message: String::new(),
        }
    }

    #[test]
    fn avoids_duplicate_action_prefix_in_endpoint_label() {
        assert_eq!(
            format_endpoint_label("ACTION", "ACTION confirmEmailAction"),
            "ACTION confirmEmailAction"
        );
        assert_eq!(
            format_endpoint_label("POST", "/api/invoices"),
            "POST /api/invoices"
        );
    }

    #[test]
    fn ergonomics_score_scales_proportionally_with_surface_count() {
        let small = make_graph_with_surfaces(5);
        let clean = DiagnosticReport::default();
        assert_eq!(small.score_ergonomics(&clean).score, 100);

        let mut defects = Vec::new();
        for _ in 0..14 {
            defects.push(diag_item(DiagnosticCode::SurfaceCognitiveOverload));
        }
        for _ in 0..4 {
            defects.push(diag_item(DiagnosticCode::OrphanSurface));
        }
        for _ in 0..3 {
            defects.push(diag_item(DiagnosticCode::DeadEndSurface));
        }
        let report = DiagnosticReport {
            warning_count: defects.len(),
            error_count: 0,
            items: defects,
        };

        let large = make_graph_with_surfaces(81);
        let large_score = large.score_ergonomics(&report).score;
        assert_eq!(large_score, 69);
        assert!(large_score > 0);
        assert!(small.score_ergonomics(&report).score < large_score);
    }
}
