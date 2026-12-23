use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use chrono::Utc;
use routeloom_model::{
    BusinessRule, CompiledBundle, DecisionStatus, DiagnosticCode, DiagnosticReport,
    DiagnosticSeverity, DomainObject, EntityId, GeneratedTicket, RuleSeverity, StateCoverage,
    Surface, SurfaceStatus,
};

use crate::graph::{missing_states_for, DiagnosticScope, ProductGraph};

/// Options controlling offline specification and backlog compilation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompileOptions {
    /// When `true`, omit already-protected objects and already-complete existing surfaces.
    pub only_gaps: bool,
}

impl ProductGraph {
    /// Compiles the current semantic graph offline into a deterministic specification,
    /// 4-milestone roadmap, and layered ticket backlog (`front` / `back` / `tests` / `product`).
    #[must_use]
    pub fn compile_product_spec(&self) -> CompiledBundle {
        self.compile_product_spec_with_options(CompileOptions::default())
    }

    /// Compiles the current semantic graph offline with explicit [`CompileOptions`].
    #[must_use]
    pub fn compile_product_spec_with_options(&self, opts: CompileOptions) -> CompiledBundle {
        let project_name = self.snapshot().manifest.project.name.clone();
        let diagnostic_summary = self.run_diagnostics(DiagnosticScope::All);
        let flagged_entities = entities_with_warnings_or_errors(&diagnostic_summary);
        let tickets = self.compile_tickets(&diagnostic_summary, opts, &flagged_entities);
        let spec_markdown =
            self.compile_spec_markdown(&project_name, &diagnostic_summary, opts, &flagged_entities);
        let roadmap_markdown = self.compile_roadmap_markdown(&project_name, &tickets);

        CompiledBundle {
            project_name,
            generated_at: Utc::now(),
            spec_markdown,
            roadmap_markdown,
            tickets,
            diagnostic_summary,
        }
    }

    fn compile_spec_markdown(
        &self,
        project_name: &str,
        report: &DiagnosticReport,
        opts: CompileOptions,
        flagged_entities: &BTreeSet<EntityId>,
    ) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Spécification Produit — {project_name}\n");
        let desc = self.snapshot().manifest.project.description.trim();
        if !desc.is_empty() {
            let _ = writeln!(out, "{desc}\n");
        }

        let active_decisions = self
            .decisions()
            .values()
            .filter(|d| d.status == DecisionStatus::Active)
            .count();
        let active_surfaces = self
            .surfaces()
            .values()
            .filter(|s| s.status != SurfaceStatus::Deprecated)
            .count();

        let _ = writeln!(out, "## Synthèse du graphe\n");
        let _ = writeln!(out, "| Dimension | Volume |");
        let _ = writeln!(out, "| --- | ---: |");
        let _ = writeln!(out, "| Décisions actives | {active_decisions} |");
        let _ = writeln!(out, "| Surfaces actives | {active_surfaces} |");
        let _ = writeln!(out, "| Personas | {} |", self.personas().len());
        let _ = writeln!(out, "| Scénarios d'usage | {} |", self.scenarios().len());
        let _ = writeln!(out, "| Règles métier (RM) | {} |", self.rules().len());
        let _ = writeln!(out, "| Objets métier | {} |", self.objects().len());
        let _ = writeln!(
            out,
            "| Diagnostics | {} erreur(s), {} avertissement(s) |\n",
            report.error_count, report.warning_count
        );

        self.write_personas_section(&mut out);
        self.write_objects_section(&mut out, opts);
        self.write_rules_section(&mut out);
        self.write_decisions_section(&mut out);
        self.write_surfaces_section(&mut out, opts, flagged_entities);
        self.write_scenarios_section(&mut out);
        write_diagnostics_section(&mut out, report);
        out
    }

    fn write_personas_section(&self, out: &mut String) {
        let _ = writeln!(out, "## 1. Personas & Accès\n");
        if self.personas().is_empty() {
            let _ = writeln!(out, "_Aucun persona défini._\n");
            return;
        }
        let mut personas: Vec<_> = self.personas().values().collect();
        personas.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        for persona in personas {
            let _ = writeln!(
                out,
                "- **{}** (`{}` · rôle `{}` · plan `{}`)",
                persona.name, persona.id, persona.role, persona.plan
            );
            if !persona.context.is_empty() {
                let _ = writeln!(out, "  - Contexte : {}", persona.context);
            }
        }
        out.push('\n');
    }

    fn write_objects_section(&self, out: &mut String, opts: CompileOptions) {
        let _ = writeln!(out, "## 2. Objets métier & Matrice RLS\n");
        let mut objects: Vec<&DomainObject> = self
            .objects()
            .values()
            .filter(|o| should_include_object(o, opts))
            .collect();
        if objects.is_empty() {
            let _ = writeln!(out, "_Aucun objet métier défini._\n");
            return;
        }
        objects.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        for object in objects {
            let _ = writeln!(out, "### {} (`{}`)\n", object.name, object.id);
            if !object.description.is_empty() {
                let _ = writeln!(out, "{}\n", object.description);
            }
            if !object.fields.is_empty() {
                let _ = writeln!(out, "| Champ | Type | Requis | Notes |");
                let _ = writeln!(out, "| --- | --- | :---: | --- |");
                for f in &object.fields {
                    let req = if f.required { "oui" } else { "non" };
                    let _ = writeln!(
                        out,
                        "| `{}` | `{}` | {req} | {} |",
                        f.name, f.field_type, f.notes
                    );
                }
                out.push('\n');
            }
            if !object.endpoints.is_empty() {
                let _ = writeln!(out, "**Endpoints** : `{}`\n", object.endpoints.join("`, `"));
            }
            if !object.rls_matrix.is_empty() {
                let _ = writeln!(out, "| Persona | Read | Create | Update | Delete |");
                let _ = writeln!(out, "| --- | :---: | :---: | :---: | :---: |");
                for (pers_id, perms) in &object.rls_matrix {
                    let label = self
                        .persona(pers_id)
                        .map_or(pers_id.as_str(), |p| p.name.as_str());
                    let _ = writeln!(
                        out,
                        "| {label} | {} | {} | {} | {} |",
                        flag(perms.read),
                        flag(perms.create),
                        flag(perms.update),
                        flag(perms.delete),
                    );
                }
                out.push('\n');
            }
        }
    }

    fn write_rules_section(&self, out: &mut String) {
        let _ = writeln!(out, "## 3. Règles métier (RM)\n");
        if self.rules().is_empty() {
            let _ = writeln!(out, "_Aucune règle métier définie._\n");
            return;
        }
        let mut rules: Vec<&BusinessRule> = self.rules().values().collect();
        rules.sort_by(|a, b| a.code.cmp(&b.code).then_with(|| a.id.cmp(&b.id)));
        for rule in rules {
            let _ = writeln!(
                out,
                "- **[{}]** ({}) **{}** — {}",
                rule.code,
                rule_severity_label(rule.severity),
                rule.title,
                rule.statement
            );
            if let Some(obj_id) = &rule.object_id {
                let obj_name = self
                    .object(obj_id)
                    .map_or(obj_id.as_str(), |o| o.name.as_str());
                let _ = writeln!(out, "  - Objet lié : `{obj_name}` (`{obj_id}`)");
            }
            if !rule.surface_ids.is_empty() {
                let labels: Vec<&str> = rule
                    .surface_ids
                    .iter()
                    .map(|sid| self.surface(sid).map_or(sid.as_str(), |s| s.title.as_str()))
                    .collect();
                let _ = writeln!(out, "  - Surfaces liées : {}", labels.join(", "));
            }
        }
        out.push('\n');
    }

    fn write_decisions_section(&self, out: &mut String) {
        let _ = writeln!(out, "## 4. Décisions produit actives\n");
        let mut active: Vec<_> = self
            .decisions()
            .values()
            .filter(|d| d.status == DecisionStatus::Active)
            .collect();
        if active.is_empty() {
            let _ = writeln!(out, "_Aucune décision active._\n");
            return;
        }
        active.sort_by(|a, b| a.code.cmp(&b.code).then_with(|| a.id.cmp(&b.id)));
        for dec in active {
            let _ = writeln!(out, "### {} — {}\n", dec.code, dec.title);
            let _ = writeln!(out, "{}\n", dec.statement);
            if !dec.rationale.is_empty() {
                let _ = writeln!(out, "_Justification_ : {}\n", dec.rationale);
            }
        }
    }

    fn write_surfaces_section(
        &self,
        out: &mut String,
        opts: CompileOptions,
        flagged_entities: &BTreeSet<EntityId>,
    ) {
        let _ = writeln!(out, "## 5. Surfaces & Couverture d'états\n");
        let mut surfaces: Vec<&Surface> = self
            .surfaces()
            .values()
            .filter(|s| should_include_surface(s, opts, flagged_entities))
            .collect();
        if surfaces.is_empty() {
            let _ = writeln!(out, "_Aucune surface active._\n");
            return;
        }
        surfaces.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.id.cmp(&b.id)));
        let _ = writeln!(
            out,
            "| Surface | Route | Statut | Normal | Empty | Loading | Error | Unauthorized |"
        );
        let _ = writeln!(
            out,
            "| --- | --- | --- | :---: | :---: | :---: | :---: | :---: |"
        );
        for surf in surfaces {
            let route = surf
                .code_binding
                .as_ref()
                .map_or("—", |b| b.route_pattern.as_str());
            let _ = writeln!(
                out,
                "| {} | `{route}` | {:?} | {} | {} | {} | {} | {} |",
                surf.title,
                surf.status,
                cov(surf.states.normal),
                cov(surf.states.empty),
                cov(surf.states.loading),
                cov(surf.states.error),
                cov(surf.states.unauthorized),
            );
        }
        out.push('\n');
    }

    fn write_scenarios_section(&self, out: &mut String) {
        let _ = writeln!(out, "## 6. Scénarios d'usage\n");
        if self.scenarios().is_empty() {
            let _ = writeln!(out, "_Aucun scénario défini._\n");
            return;
        }
        let mut scenarios: Vec<_> = self.scenarios().values().collect();
        scenarios.sort_by(|a, b| a.code.cmp(&b.code).then_with(|| a.id.cmp(&b.id)));
        for scen in scenarios {
            let persona_label = scen
                .persona_id
                .as_ref()
                .and_then(|pid| self.persona(pid))
                .map_or("Non assigné", |p| p.name.as_str());
            let _ = writeln!(
                out,
                "### {} — {} (Persona : {persona_label})\n",
                scen.code, scen.title
            );
            if !scen.goal.is_empty() {
                let _ = writeln!(out, "Objectif : {}\n", scen.goal);
            }
            for (i, step) in scen.steps.iter().enumerate() {
                let surf_title = self
                    .surface(&step.surface_id)
                    .map_or(step.surface_id.as_str(), |s| s.title.as_str());
                let _ = writeln!(
                    out,
                    "{}. **{}** (`{:?}`) — {} -> _{}_",
                    i + 1,
                    surf_title,
                    step.state,
                    step.action,
                    step.expected_outcome
                );
            }
            out.push('\n');
        }
    }

    fn compile_tickets(
        &self,
        report: &DiagnosticReport,
        opts: CompileOptions,
        flagged_entities: &BTreeSet<EntityId>,
    ) -> Vec<GeneratedTicket> {
        let mut tickets = Vec::new();
        let mut seq = 1_usize;

        self.push_backend_tickets(&mut tickets, &mut seq, opts);
        self.push_frontend_tickets(&mut tickets, &mut seq, opts, flagged_entities);
        self.push_test_tickets(report, &mut tickets, &mut seq);
        self.push_product_tickets(report, &mut tickets, &mut seq);

        tickets
    }

    fn push_backend_tickets(
        &self,
        tickets: &mut Vec<GeneratedTicket>,
        seq: &mut usize,
        opts: CompileOptions,
    ) {
        let mut objects: Vec<&DomainObject> = self
            .objects()
            .values()
            .filter(|o| should_include_object(o, opts))
            .collect();
        objects.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));

        for object in objects {
            let mut entity_ids = vec![EntityId::from(object.id.clone())];
            let linked_rules: Vec<&BusinessRule> = self
                .rules()
                .values()
                .filter(|r| r.object_id.as_ref() == Some(&object.id))
                .collect();
            for r in &linked_rules {
                entity_ids.push(EntityId::from(r.id.clone()));
            }
            let priority = if object.rls_matrix.is_empty()
                || linked_rules
                    .iter()
                    .any(|r| r.severity == RuleSeverity::Must)
            {
                "urgent"
            } else {
                "high"
            };
            let description = format!(
                "Implémenter le modèle `{}` ({} champ(s), {} endpoint(s)) et la matrice RLS ({} persona(s)).",
                object.name,
                object.fields.len(),
                object.endpoints.len(),
                object.rls_matrix.len()
            );
            tickets.push(GeneratedTicket {
                code: next_code(seq),
                title: format!("Modèle & RLS : {}", object.name),
                description,
                layer: "back".to_owned(),
                priority: priority.to_owned(),
                entity_ids,
                labels: vec![
                    "back".to_owned(),
                    "domain-object".to_owned(),
                    "rls".to_owned(),
                ],
            });
        }

        let mut rules: Vec<&BusinessRule> = self.rules().values().collect();
        rules.sort_by(|a, b| a.code.cmp(&b.code).then_with(|| a.id.cmp(&b.id)));
        for rule in rules {
            let mut entity_ids = vec![EntityId::from(rule.id.clone())];
            if let Some(obj_id) = &rule.object_id {
                entity_ids.push(EntityId::from(obj_id.clone()));
            }
            for sid in &rule.surface_ids {
                entity_ids.push(EntityId::from(sid.clone()));
            }
            let priority = match rule.severity {
                RuleSeverity::Must => "urgent",
                RuleSeverity::Should => "high",
                RuleSeverity::Info => "low",
            };
            tickets.push(GeneratedTicket {
                code: next_code(seq),
                title: format!("[{}] {}", rule.code, rule.title),
                description: rule.statement.clone(),
                layer: "back".to_owned(),
                priority: priority.to_owned(),
                entity_ids,
                labels: vec![
                    "back".to_owned(),
                    "business-rule".to_owned(),
                    rule_severity_label(rule.severity).to_owned(),
                ],
            });
        }
    }

    fn push_frontend_tickets(
        &self,
        tickets: &mut Vec<GeneratedTicket>,
        seq: &mut usize,
        opts: CompileOptions,
        flagged_entities: &BTreeSet<EntityId>,
    ) {
        let mut surfaces: Vec<&Surface> = self
            .surfaces()
            .values()
            .filter(|s| should_include_surface(s, opts, flagged_entities))
            .collect();
        surfaces.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.id.cmp(&b.id)));

        for surface in surfaces {
            let missing = missing_states_for(surface);
            let mut entity_ids = vec![EntityId::from(surface.id.clone())];
            for rule in self.rules().values() {
                if rule.surface_ids.contains(&surface.id) {
                    entity_ids.push(EntityId::from(rule.id.clone()));
                }
            }
            let priority = if surface.status == SurfaceStatus::Ghost || missing.len() >= 3 {
                "high"
            } else {
                "medium"
            };
            let route = surface
                .code_binding
                .as_ref()
                .map_or("non liée", |b| b.route_pattern.as_str());
            let description = format!(
                "Surface `{}` (route : {route}, statut : {:?}, fidélité : {:?}). États manquants : {}.",
                surface.title,
                surface.status,
                surface.fidelity,
                missing.len()
            );
            let mut labels = vec!["front".to_owned(), "surface".to_owned()];
            if let Some(zone) = surface
                .zone
                .as_deref()
                .map(str::trim)
                .filter(|z| !z.is_empty())
            {
                labels.push(format!("zone:{zone}"));
            }
            tickets.push(GeneratedTicket {
                code: next_code(seq),
                title: format!("Surface : {}", surface.title),
                description,
                layer: "front".to_owned(),
                priority: priority.to_owned(),
                entity_ids,
                labels,
            });
        }
    }

    fn push_test_tickets(
        &self,
        report: &DiagnosticReport,
        tickets: &mut Vec<GeneratedTicket>,
        seq: &mut usize,
    ) {
        let mut scenarios: Vec<_> = self.scenarios().values().collect();
        scenarios.sort_by(|a, b| a.code.cmp(&b.code).then_with(|| a.id.cmp(&b.id)));

        for scenario in scenarios {
            let mut entity_ids = vec![EntityId::from(scenario.id.clone())];
            if let Some(pid) = &scenario.persona_id {
                entity_ids.push(EntityId::from(pid.clone()));
            }
            for step in &scenario.steps {
                let eid = EntityId::from(step.surface_id.clone());
                if !entity_ids.contains(&eid) {
                    entity_ids.push(eid);
                }
            }
            let diags = self.diagnostics_for_scenario(scenario);
            let priority = if diags.is_empty() { "medium" } else { "high" };
            let description = format!(
                "Automatiser le parcours `{}` ({} étape(s)). Objectif : {}.",
                scenario.code,
                scenario.steps.len(),
                scenario.goal
            );
            tickets.push(GeneratedTicket {
                code: next_code(seq),
                title: format!("Test E2E [{}] : {}", scenario.code, scenario.title),
                description,
                layer: "tests".to_owned(),
                priority: priority.to_owned(),
                entity_ids,
                labels: vec!["tests".to_owned(), "scenario".to_owned(), "e2e".to_owned()],
            });
        }

        let mut rls_by_surface: BTreeMap<Option<EntityId>, Vec<&str>> = BTreeMap::new();
        for item in &report.items {
            if item.code == DiagnosticCode::RlsUiAsymmetry {
                rls_by_surface
                    .entry(item.entity_id.clone())
                    .or_default()
                    .push(item.message.as_str());
            }
        }
        for (entity_id, messages) in rls_by_surface {
            let count = messages.len();
            let surface_label = entity_id
                .as_ref()
                .and_then(|eid| self.find_surface_by_entity(eid))
                .map(|s| s.title.as_str());
            let title = surface_label.map_or_else(
                || format!("Test sécurité : corriger {count} asymétrie(s) RLS/UI"),
                |name| format!("Test sécurité : {count} asymétrie(s) RLS/UI sur {name}"),
            );
            let mut description = messages
                .iter()
                .take(5)
                .map(|m| format!("- {m}"))
                .collect::<Vec<_>>()
                .join("\n");
            if count > 5 {
                let _ = write!(description, "\n- … (+{} autre(s))", count - 5);
            }
            tickets.push(GeneratedTicket {
                code: next_code(seq),
                title,
                description,
                layer: "tests".to_owned(),
                priority: "urgent".to_owned(),
                entity_ids: entity_id.into_iter().collect(),
                labels: vec!["tests".to_owned(), "security".to_owned(), "rls".to_owned()],
            });
        }
    }

    fn push_product_tickets(
        &self,
        report: &DiagnosticReport,
        tickets: &mut Vec<GeneratedTicket>,
        seq: &mut usize,
    ) {
        for item in &report.items {
            if matches!(
                item.code,
                DiagnosticCode::StaleElement
                    | DiagnosticCode::StaleTrackerTicket
                    | DiagnosticCode::MissingRef
                    | DiagnosticCode::DecisionCycle
                    | DiagnosticCode::DuplicateCode
                    | DiagnosticCode::ObjectMissingRls
            ) {
                let priority = if item.severity == DiagnosticSeverity::Error {
                    "urgent"
                } else {
                    "medium"
                };
                tickets.push(GeneratedTicket {
                    code: next_code(seq),
                    title: format!("Gouvernance produit : {:?}", item.code),
                    description: item.message.clone(),
                    layer: "product".to_owned(),
                    priority: priority.to_owned(),
                    entity_ids: item.entity_id.iter().cloned().collect(),
                    labels: vec!["product".to_owned(), "governance".to_owned()],
                });
            }
        }

        let mut active_decisions: Vec<_> = self
            .decisions()
            .values()
            .filter(|d| d.status == DecisionStatus::Active)
            .collect();
        active_decisions.sort_by(|a, b| a.code.cmp(&b.code).then_with(|| a.id.cmp(&b.id)));
        if !active_decisions.is_empty() {
            let codes: Vec<&str> = active_decisions.iter().map(|d| d.code.as_str()).collect();
            let entity_ids = active_decisions
                .iter()
                .map(|d| EntityId::from(d.id.clone()))
                .collect();
            tickets.push(GeneratedTicket {
                code: next_code(seq),
                title: "Revue de conformité des décisions actives".to_owned(),
                description: format!(
                    "Valider l'alignement produit/code sur {} décision(s) active(s) : {}.",
                    active_decisions.len(),
                    codes.join(", ")
                ),
                layer: "product".to_owned(),
                priority: "medium".to_owned(),
                entity_ids,
                labels: vec!["product".to_owned(), "decisions".to_owned()],
            });
        }
    }

    fn compile_roadmap_markdown(&self, project_name: &str, tickets: &[GeneratedTicket]) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Feuille de route — {project_name}\n");
        let _ = writeln!(
            out,
            "_Générée de façon déterministe à partir de {} entité(s) et {} ticket(s)._\n",
            self.decisions().len()
                + self.surfaces().len()
                + self.personas().len()
                + self.scenarios().len()
                + self.rules().len()
                + self.objects().len(),
            tickets.len()
        );

        let milestones: [(&str, &str, &str); 4] = [
            (
                "Jalon 1 — Fondations, Modèle de données & Sécurité",
                "back",
                "Objets métier, politiques RLS et règles métier côté serveur.",
            ),
            (
                "Jalon 2 — Surfaces & Parcours cœur",
                "front",
                "Écrans, états UI et navigation principale de l'application.",
            ),
            (
                "Jalon 3 — Scénarios d'usage, Cas limites & Résilience",
                "tests",
                "Tests E2E de parcours, vérifications d'accès et non-régression sécurité.",
            ),
            (
                "Jalon 4 — Gouvernance, Réconciliation & Mise en production",
                "product",
                "Réconciliation des éléments obsolètes et validation des décisions actives.",
            ),
        ];

        for (title, layer, subtitle) in milestones {
            let _ = writeln!(out, "## {title}\n");
            let _ = writeln!(out, "_{subtitle}_\n");
            let layer_tickets: Vec<&GeneratedTicket> =
                tickets.iter().filter(|t| t.layer == layer).collect();
            if layer_tickets.is_empty() {
                let _ = writeln!(out, "_Aucun ticket planifié pour ce jalon._");
            } else if layer == "front" {
                let mut by_zone: BTreeMap<&str, Vec<&GeneratedTicket>> = BTreeMap::new();
                for ticket in layer_tickets {
                    let zone = ticket
                        .labels
                        .iter()
                        .find_map(|label| label.strip_prefix("zone:"))
                        .filter(|z| !z.is_empty())
                        .unwrap_or("Non classé");
                    by_zone.entry(zone).or_default().push(ticket);
                }
                for (zone, zone_tickets) in by_zone {
                    let _ = writeln!(out, "### Zone : {zone}\n");
                    for ticket in zone_tickets {
                        let _ = writeln!(
                            out,
                            "- **[{}]** (`{}` · `{}`) {}",
                            ticket.code, ticket.layer, ticket.priority, ticket.title
                        );
                    }
                    out.push('\n');
                }
                continue;
            } else {
                for ticket in layer_tickets {
                    let _ = writeln!(
                        out,
                        "- **[{}]** (`{}` · `{}`) {}",
                        ticket.code, ticket.layer, ticket.priority, ticket.title
                    );
                }
            }
            out.push('\n');
        }

        out
    }
}

fn entities_with_warnings_or_errors(report: &DiagnosticReport) -> BTreeSet<EntityId> {
    report
        .items
        .iter()
        .filter(|item| {
            matches!(
                item.severity,
                DiagnosticSeverity::Warning | DiagnosticSeverity::Error
            )
        })
        .filter_map(|item| item.entity_id.clone())
        .collect()
}

fn should_include_object(object: &DomainObject, opts: CompileOptions) -> bool {
    if !opts.only_gaps {
        return true;
    }
    object.rls_matrix.is_empty() || object.rls_enabled == Some(false)
}

fn should_include_surface(
    surface: &Surface,
    opts: CompileOptions,
    flagged_entities: &BTreeSet<EntityId>,
) -> bool {
    if surface.status == SurfaceStatus::Deprecated {
        return false;
    }
    if !opts.only_gaps {
        return true;
    }
    if surface.status != SurfaceStatus::Existing {
        return true;
    }
    !missing_states_for(surface).is_empty()
        || flagged_entities.contains(&EntityId::from(surface.id.clone()))
}

fn write_diagnostics_section(out: &mut String, report: &DiagnosticReport) {
    let _ = writeln!(out, "## 7. Diagnostics déterministes\n");
    if report.items.is_empty() {
        let _ = writeln!(out, "_Aucun problème détecté._\n");
        return;
    }
    for item in &report.items {
        let _ = writeln!(
            out,
            "- **[{:?}]** `{:?}` : {}",
            item.severity, item.code, item.message
        );
    }
    out.push('\n');
}

fn next_code(seq: &mut usize) -> String {
    let code = format!("RL-{:03}", *seq);
    *seq += 1;
    code
}

const fn flag(v: bool) -> &'static str {
    if v {
        "✓"
    } else {
        "—"
    }
}

const fn cov(c: StateCoverage) -> &'static str {
    match c {
        StateCoverage::Covered => "✓",
        StateCoverage::Draft => "◐",
        StateCoverage::Missing => "✗",
        StateCoverage::Na => "n/a",
    }
}

const fn rule_severity_label(severity: RuleSeverity) -> &'static str {
    match severity {
        RuleSeverity::Must => "must",
        RuleSeverity::Should => "should",
        RuleSeverity::Info => "info",
    }
}
