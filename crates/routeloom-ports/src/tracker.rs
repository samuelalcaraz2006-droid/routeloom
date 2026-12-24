use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::str::FromStr;

use routeloom_model::{
    CompiledBundle, EntityId, GeneratedTicket, TrackerLink, TrackerProvider as ModelTrackerProvider,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::PortError;

/// Supported external tracker providers for multi-tracker synchronization plans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackerSyncProvider {
    Linear,
    Github,
    Jira,
}

impl TrackerSyncProvider {
    /// All providers supported by the offline multi-tracker sync engine.
    pub const ALL: [Self; 3] = [Self::Linear, Self::Github, Self::Jira];

    /// Stable machine identifier used in APIs and JSON payloads.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Github => "github",
            Self::Jira => "jira",
        }
    }

    /// Human-friendly display label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::Github => "GitHub Issues",
            Self::Jira => "Jira",
        }
    }

    /// Environment variable expected to carry the optional API token for live writes.
    #[must_use]
    pub const fn token_env_var(self) -> &'static str {
        match self {
            Self::Linear => "LINEAR_API_KEY",
            Self::Github => "GITHUB_TOKEN",
            Self::Jira => "JIRA_API_TOKEN",
        }
    }
}

impl FromStr for TrackerSyncProvider {
    type Err = PortError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "linear" => Ok(Self::Linear),
            "github" | "github_issues" | "github-issues" => Ok(Self::Github),
            "jira" => Ok(Self::Jira),
            other => Err(PortError::Serialization(format!(
                "unsupported tracker provider `{other}`; expected one of: linear, github, jira"
            ))),
        }
    }
}

/// Deterministic offline synchronization plan comparing compiled tickets with existing tracker links.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackerSyncPlan {
    pub provider: TrackerSyncProvider,
    pub dry_run: bool,
    pub to_create: Vec<GeneratedTicket>,
    pub to_update: Vec<TrackerLink>,
    pub markdown: String,
}

/// Framework-agnostic export port turning a [`CompiledBundle`] into Markdown or issue-tracker JSON.
pub trait TrackerPort: Send + Sync {
    /// Renders a consolidated Markdown specification, roadmap, and ticket backlog.
    fn export_markdown(&self, bundle: &CompiledBundle) -> String;

    /// Renders a Linear-compatible JSON backlog payload ready for offline import.
    fn export_linear_json(&self, bundle: &CompiledBundle) -> Result<String, PortError>;
}

/// Framework-agnostic multi-tracker sync adapter producing offline dry-run plans and payloads.
///
/// Built-in adapters perform zero network calls and default strictly to offline dry-run export.
pub trait TrackerAdapter: Send + Sync {
    /// Provider handled by this adapter.
    fn provider(&self) -> TrackerSyncProvider;

    /// Environment variable carrying the optional live API token.
    fn token_env_var(&self) -> &'static str {
        self.provider().token_env_var()
    }

    /// Builds a deterministic [`TrackerSyncPlan`] separating tickets to create from linked tickets to update.
    fn build_sync_plan(
        &self,
        bundle: &CompiledBundle,
        existing_links: &[TrackerLink],
        dry_run: bool,
    ) -> TrackerSyncPlan {
        build_sync_plan_for_provider(self.provider(), bundle, existing_links, dry_run)
    }

    /// Renders a clean provider-formatted JSON payload for offline import or dry-run inspection.
    fn export_payload(&self, bundle: &CompiledBundle) -> Result<Value, PortError>;

    /// Renders a pretty-printed JSON representation of [`Self::export_payload`].
    fn export_json(&self, bundle: &CompiledBundle) -> Result<String, PortError> {
        let payload = self.export_payload(bundle)?;
        let mut json = serde_json::to_string_pretty(&payload)
            .map_err(|err| PortError::Serialization(err.to_string()))?;
        json.push('\n');
        Ok(json)
    }
}

/// Deterministic offline [`TrackerPort`] implementation shipped by default.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultTrackerExporter;

/// Offline dry-run [`TrackerAdapter`] producing Linear-compatible backlog payloads.
#[derive(Debug, Default, Clone, Copy)]
pub struct LinearTrackerAdapter;

/// Offline dry-run [`TrackerAdapter`] producing GitHub Issues-compatible payloads.
#[derive(Debug, Default, Clone, Copy)]
pub struct GithubIssuesTrackerAdapter;

/// Offline dry-run [`TrackerAdapter`] producing Jira REST v3-compatible payloads.
#[derive(Debug, Default, Clone, Copy)]
pub struct JiraTrackerAdapter;

/// Returns the built-in offline [`TrackerAdapter`] for the requested provider.
#[must_use]
pub fn tracker_adapter(provider: TrackerSyncProvider) -> Box<dyn TrackerAdapter> {
    match provider {
        TrackerSyncProvider::Linear => Box::new(LinearTrackerAdapter),
        TrackerSyncProvider::Github => Box::new(GithubIssuesTrackerAdapter),
        TrackerSyncProvider::Jira => Box::new(JiraTrackerAdapter),
    }
}

#[derive(Debug, Serialize)]
#[allow(clippy::struct_field_names)]
struct BacklogSummary {
    ticket_count: usize,
    error_count: usize,
    warning_count: usize,
}

#[derive(Debug, Serialize)]
struct LinearIssueExport<'a> {
    identifier: &'a str,
    title: &'a str,
    description: &'a str,
    priority: u8,
    priority_label: &'a str,
    layer: &'a str,
    labels: &'a [String],
    entity_ids: Vec<&'a str>,
}

#[derive(Debug, Serialize)]
struct LinearBacklogExport<'a> {
    schema_version: u32,
    provider: &'static str,
    project: &'a str,
    generated_at: String,
    summary: BacklogSummary,
    issues: Vec<LinearIssueExport<'a>>,
}

impl TrackerPort for DefaultTrackerExporter {
    fn export_markdown(&self, bundle: &CompiledBundle) -> String {
        let mut out = String::new();
        out.push_str(bundle.spec_markdown.trim_end());
        out.push_str("\n\n---\n\n");
        out.push_str(bundle.roadmap_markdown.trim_end());
        out.push_str("\n\n---\n\n## Backlog de tickets\n\n");

        if bundle.tickets.is_empty() {
            out.push_str("_Aucun ticket généré._\n");
            return out;
        }

        for ticket in &bundle.tickets {
            write_ticket_markdown(&mut out, ticket);
        }
        out
    }

    fn export_linear_json(&self, bundle: &CompiledBundle) -> Result<String, PortError> {
        LinearTrackerAdapter.export_json(bundle)
    }
}

impl TrackerAdapter for LinearTrackerAdapter {
    fn provider(&self) -> TrackerSyncProvider {
        TrackerSyncProvider::Linear
    }

    fn export_payload(&self, bundle: &CompiledBundle) -> Result<Value, PortError> {
        let issues: Vec<LinearIssueExport<'_>> = bundle
            .tickets
            .iter()
            .map(|t| LinearIssueExport {
                identifier: &t.code,
                title: &t.title,
                description: &t.description,
                priority: linear_priority_rank(&t.priority),
                priority_label: &t.priority,
                layer: &t.layer,
                labels: &t.labels,
                entity_ids: t.entity_ids.iter().map(EntityId::as_str).collect(),
            })
            .collect();

        let payload = LinearBacklogExport {
            schema_version: 1,
            provider: "linear",
            project: &bundle.project_name,
            generated_at: bundle.generated_at.to_rfc3339(),
            summary: backlog_summary(bundle, issues.len()),
            issues,
        };

        serde_json::to_value(payload).map_err(|err| PortError::Serialization(err.to_string()))
    }
}

impl TrackerAdapter for GithubIssuesTrackerAdapter {
    fn provider(&self) -> TrackerSyncProvider {
        TrackerSyncProvider::Github
    }

    fn export_payload(&self, bundle: &CompiledBundle) -> Result<Value, PortError> {
        let issues: Vec<Value> = bundle
            .tickets
            .iter()
            .map(|t| {
                let mut labels: BTreeSet<String> = t.labels.iter().cloned().collect();
                if !t.priority.trim().is_empty() {
                    labels.insert(format!("priority:{}", t.priority.trim()));
                }
                if !t.layer.trim().is_empty() {
                    labels.insert(format!("layer:{}", t.layer.trim()));
                }
                let mut body = String::new();
                let _ = writeln!(body, "{}\n", t.description.trim_end());
                let _ = writeln!(body, "- **Code RouteLoom**: `{}`", t.code);
                let _ = writeln!(body, "- **Couche**: `{}`", t.layer);
                let _ = writeln!(body, "- **Priorité**: `{}`", t.priority);
                if !t.entity_ids.is_empty() {
                    let ids: Vec<&str> = t.entity_ids.iter().map(EntityId::as_str).collect();
                    let _ = writeln!(body, "- **Entités**: `{}`", ids.join("`, `"));
                }
                json!({
                    "external_key": t.code,
                    "title": format!("[{}] {}", t.code, t.title),
                    "body": body.trim_end(),
                    "labels": labels.into_iter().collect::<Vec<_>>(),
                })
            })
            .collect();

        Ok(json!({
            "schema_version": 1,
            "provider": "github",
            "project": bundle.project_name,
            "generated_at": bundle.generated_at.to_rfc3339(),
            "summary": backlog_summary(bundle, issues.len()),
            "issues": issues,
        }))
    }
}

impl TrackerAdapter for JiraTrackerAdapter {
    fn provider(&self) -> TrackerSyncProvider {
        TrackerSyncProvider::Jira
    }

    fn export_payload(&self, bundle: &CompiledBundle) -> Result<Value, PortError> {
        let issues: Vec<Value> = bundle
            .tickets
            .iter()
            .map(|t| {
                let mut description = String::new();
                let _ = writeln!(description, "{}\n", t.description.trim_end());
                let _ = writeln!(description, "RouteLoom Code: {}", t.code);
                let _ = writeln!(description, "Layer: {}", t.layer);
                if !t.entity_ids.is_empty() {
                    let ids: Vec<&str> = t.entity_ids.iter().map(EntityId::as_str).collect();
                    let _ = writeln!(description, "Entity IDs: {}", ids.join(", "));
                }
                let mut labels: BTreeSet<String> = t
                    .labels
                    .iter()
                    .map(|l| l.replace(' ', "-"))
                    .filter(|l| !l.is_empty())
                    .collect();
                if !t.layer.trim().is_empty() {
                    labels.insert(t.layer.trim().replace(' ', "-"));
                }
                json!({
                    "key": t.code,
                    "fields": {
                        "summary": format!("[{}] {}", t.code, t.title),
                        "description": description.trim_end(),
                        "issuetype": {
                            "name": jira_issue_type(&t.labels),
                        },
                        "priority": {
                            "name": jira_priority_name(&t.priority),
                        },
                        "labels": labels.into_iter().collect::<Vec<_>>(),
                    }
                })
            })
            .collect();

        Ok(json!({
            "schema_version": 1,
            "provider": "jira",
            "project": bundle.project_name,
            "generated_at": bundle.generated_at.to_rfc3339(),
            "summary": backlog_summary(bundle, issues.len()),
            "issues": issues,
        }))
    }
}

fn backlog_summary(bundle: &CompiledBundle, ticket_count: usize) -> BacklogSummary {
    BacklogSummary {
        ticket_count,
        error_count: bundle.diagnostic_summary.error_count,
        warning_count: bundle.diagnostic_summary.warning_count,
    }
}

fn build_sync_plan_for_provider(
    provider: TrackerSyncProvider,
    bundle: &CompiledBundle,
    existing_links: &[TrackerLink],
    dry_run: bool,
) -> TrackerSyncPlan {
    let mut to_create = Vec::new();
    let mut to_update = Vec::new();
    let mut seen_update_ids = BTreeSet::new();

    for ticket in &bundle.tickets {
        let matched: Vec<&TrackerLink> = existing_links
            .iter()
            .filter(|link| link_matches_ticket(provider, link, ticket))
            .collect();

        if matched.is_empty() {
            to_create.push(ticket.clone());
        } else {
            for link in matched {
                if seen_update_ids.insert(link.id.clone()) {
                    to_update.push(link.clone());
                }
            }
        }
    }

    let markdown = render_sync_plan_markdown(provider, bundle, &to_create, &to_update, dry_run);
    TrackerSyncPlan {
        provider,
        dry_run,
        to_create,
        to_update,
        markdown,
    }
}

fn link_matches_ticket(
    provider: TrackerSyncProvider,
    link: &TrackerLink,
    ticket: &GeneratedTicket,
) -> bool {
    if link.ticket_key.eq_ignore_ascii_case(&ticket.code) {
        return true;
    }
    if link.title.trim() == ticket.title.trim() {
        return true;
    }
    let provider_aligned = match provider {
        TrackerSyncProvider::Linear => link.provider == ModelTrackerProvider::Linear,
        TrackerSyncProvider::Github | TrackerSyncProvider::Jira => true,
    };
    provider_aligned
        && !ticket.entity_ids.is_empty()
        && ticket.entity_ids.contains(&link.entity_id)
        && (link.layer.trim().is_empty() || link.layer.trim() == ticket.layer.trim())
}

fn render_sync_plan_markdown(
    provider: TrackerSyncProvider,
    bundle: &CompiledBundle,
    to_create: &[GeneratedTicket],
    to_update: &[TrackerLink],
    dry_run: bool,
) -> String {
    let mut out = String::new();
    let mode = if dry_run { "dry-run" } else { "plan" };
    let _ = writeln!(
        out,
        "# Plan de synchronisation {} — {} ({mode})\n",
        provider.display_name(),
        bundle.project_name
    );
    let _ = writeln!(
        out,
        "- À créer : **{}**\n- À mettre à jour : **{}**\n- Erreurs / alertes graphe : `{}` / `{}`\n",
        to_create.len(),
        to_update.len(),
        bundle.diagnostic_summary.error_count,
        bundle.diagnostic_summary.warning_count
    );

    out.push_str("## Tickets à créer\n\n");
    if to_create.is_empty() {
        out.push_str("_Aucun ticket à créer._\n\n");
    } else {
        for ticket in to_create {
            write_ticket_markdown(&mut out, ticket);
        }
    }

    out.push_str("## Liens existants à mettre à jour\n\n");
    if to_update.is_empty() {
        out.push_str("_Aucun lien existant à mettre à jour._\n");
    } else {
        for link in to_update {
            let _ = writeln!(
                out,
                "- `{}` — {} (entité : `{}`, couche : `{}`)",
                link.ticket_key,
                link.title,
                link.entity_id.as_str(),
                if link.layer.trim().is_empty() {
                    "n/a"
                } else {
                    link.layer.trim()
                }
            );
        }
    }

    out
}

fn write_ticket_markdown(out: &mut String, ticket: &GeneratedTicket) {
    let _ = writeln!(
        out,
        "### [{}] {} (`{}` · `{}`)\n",
        ticket.code, ticket.title, ticket.layer, ticket.priority
    );
    let _ = writeln!(out, "{}\n", ticket.description);
    if !ticket.labels.is_empty() {
        let _ = writeln!(out, "- Labels : `{}`", ticket.labels.join("`, `"));
    }
    if !ticket.entity_ids.is_empty() {
        let ids: Vec<&str> = ticket.entity_ids.iter().map(EntityId::as_str).collect();
        let _ = writeln!(out, "- Entités : `{}`", ids.join("`, `"));
    }
    out.push('\n');
}

fn linear_priority_rank(priority: &str) -> u8 {
    match priority {
        "urgent" => 1,
        "high" => 2,
        "medium" => 3,
        "low" => 4,
        _ => 0,
    }
}

fn jira_priority_name(priority: &str) -> &'static str {
    match priority {
        "urgent" => "Highest",
        "high" => "High",
        "low" => "Low",
        _ => "Medium",
    }
}

fn jira_issue_type(labels: &[String]) -> &'static str {
    if labels
        .iter()
        .any(|l| l.eq_ignore_ascii_case("bug") || l.eq_ignore_ascii_case("security"))
    {
        "Bug"
    } else if labels.iter().any(|l| l.eq_ignore_ascii_case("story")) {
        "Story"
    } else {
        "Task"
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use routeloom_model::{CompiledBundle, TrackerLink};
    use serde_json::{json, Value};

    use super::{
        tracker_adapter, DefaultTrackerExporter, GithubIssuesTrackerAdapter, JiraTrackerAdapter,
        LinearTrackerAdapter, TrackerAdapter, TrackerPort, TrackerSyncProvider,
    };

    fn sample_bundle() -> CompiledBundle {
        serde_json::from_value(json!({
            "project_name": "demo-saas",
            "generated_at": "2026-12-23T12:00:00Z",
            "spec_markdown": "# Spécification Produit — demo-saas\n",
            "roadmap_markdown": "# Feuille de route — demo-saas\n",
            "tickets": [
                {
                    "code": "RL-001",
                    "title": "[RM-001] Montant positif",
                    "description": "Vérifier montant > 0",
                    "layer": "back",
                    "priority": "urgent",
                    "entity_ids": ["rm_01j9rm00000000000000000001"],
                    "labels": ["back", "business-rule", "must"]
                },
                {
                    "code": "RL-002",
                    "title": "Écran facturation",
                    "description": "Ajouter l'état vide et l'état erreur",
                    "layer": "front",
                    "priority": "high",
                    "entity_ids": ["surf_01j9srf0000000000000000001"],
                    "labels": ["front", "security"]
                }
            ],
            "diagnostic_summary": {
                "items": [],
                "error_count": 0,
                "warning_count": 1
            }
        }))
        .expect("valid sample bundle")
    }

    fn sample_existing_link() -> TrackerLink {
        serde_json::from_value(json!({
            "id": "trk_existing_1",
            "entity_id": "rm_01j9rm00000000000000000001",
            "provider": "linear",
            "ticket_key": "LIN-10",
            "title": "Existing rule ticket",
            "layer": "back",
            "status": "in_progress",
            "created_at": "2026-12-23T12:00:00Z",
            "updated_at": "2026-12-23T12:00:00Z"
        }))
        .expect("valid sample tracker link")
    }

    #[test]
    fn default_exporter_renders_markdown_and_linear_json() {
        let exporter = DefaultTrackerExporter;
        let bundle = sample_bundle();

        let md = exporter.export_markdown(&bundle);
        assert!(md.contains("Spécification Produit"));
        assert!(md.contains("Feuille de route"));
        assert!(md.contains("[RL-001]"));
        assert!(md.contains("rm_01j9rm00000000000000000001"));

        let linear_raw = exporter.export_linear_json(&bundle).expect("linear json");
        let parsed: Value = serde_json::from_str(&linear_raw).expect("parse linear json");
        assert_eq!(parsed["provider"], "linear");
        assert_eq!(parsed["project"], "demo-saas");
        assert_eq!(parsed["summary"]["ticket_count"], 2);
        assert_eq!(parsed["summary"]["warning_count"], 1);
        assert_eq!(parsed["issues"][0]["identifier"], "RL-001");
        assert_eq!(parsed["issues"][0]["priority"], 1);
        assert_eq!(parsed["issues"][0]["layer"], "back");
    }

    #[test]
    fn linear_adapter_builds_sync_plan_and_payload() {
        let bundle = sample_bundle();
        let existing = [sample_existing_link()];
        let adapter = LinearTrackerAdapter;

        let plan = adapter.build_sync_plan(&bundle, &existing, true);
        assert_eq!(plan.provider, TrackerSyncProvider::Linear);
        assert!(plan.dry_run);
        assert_eq!(plan.to_create.len(), 1);
        assert_eq!(plan.to_create[0].code, "RL-002");
        assert_eq!(plan.to_update.len(), 1);
        assert_eq!(plan.to_update[0].ticket_key, "LIN-10");
        assert!(plan.markdown.contains("Linear"));
        assert!(plan.markdown.contains("dry-run"));
        assert!(plan.markdown.contains("RL-002"));
        assert!(plan.markdown.contains("LIN-10"));

        let payload = adapter.export_payload(&bundle).expect("linear payload");
        assert_eq!(payload["provider"], "linear");
        assert_eq!(payload["issues"][0]["priority"], 1);
        assert_eq!(payload["issues"][1]["priority"], 2);
    }

    #[test]
    fn github_adapter_builds_sync_plan_and_payload() {
        let bundle = sample_bundle();
        let existing = [sample_existing_link()];
        let adapter = GithubIssuesTrackerAdapter;

        let plan = adapter.build_sync_plan(&bundle, &existing, true);
        assert_eq!(plan.provider, TrackerSyncProvider::Github);
        assert!(plan.dry_run);
        assert_eq!(plan.to_create.len(), 1);
        assert_eq!(plan.to_update.len(), 1);
        assert!(plan.markdown.contains("GitHub Issues"));

        let payload = adapter.export_payload(&bundle).expect("github payload");
        assert_eq!(payload["provider"], "github");
        assert_eq!(payload["issues"][0]["external_key"], "RL-001");
        assert_eq!(
            payload["issues"][0]["title"],
            "[RL-001] [RM-001] Montant positif"
        );
        let body = payload["issues"][0]["body"].as_str().expect("body");
        assert!(body.contains("Vérifier montant > 0"));
        assert!(body.contains("rm_01j9rm00000000000000000001"));
        let labels = payload["issues"][0]["labels"].as_array().expect("labels");
        assert!(labels.iter().any(|l| l == "priority:urgent"));
        assert!(labels.iter().any(|l| l == "layer:back"));
    }

    #[test]
    fn jira_adapter_builds_sync_plan_and_payload() {
        let bundle = sample_bundle();
        let existing = [sample_existing_link()];
        let adapter = JiraTrackerAdapter;

        let plan = adapter.build_sync_plan(&bundle, &existing, true);
        assert_eq!(plan.provider, TrackerSyncProvider::Jira);
        assert!(plan.dry_run);
        assert_eq!(plan.to_create.len(), 1);
        assert_eq!(plan.to_update.len(), 1);
        assert!(plan.markdown.contains("Jira"));

        let payload = adapter.export_payload(&bundle).expect("jira payload");
        assert_eq!(payload["provider"], "jira");
        assert_eq!(payload["issues"][0]["key"], "RL-001");
        assert_eq!(
            payload["issues"][0]["fields"]["priority"]["name"],
            "Highest"
        );
        assert_eq!(payload["issues"][0]["fields"]["issuetype"]["name"], "Task");
        assert_eq!(payload["issues"][1]["fields"]["priority"]["name"], "High");
        assert_eq!(payload["issues"][1]["fields"]["issuetype"]["name"], "Bug");
    }

    #[test]
    fn tracker_sync_provider_parsing_and_env_vars() {
        assert_eq!(
            TrackerSyncProvider::from_str("linear").expect("linear"),
            TrackerSyncProvider::Linear
        );
        assert_eq!(
            TrackerSyncProvider::from_str("github").expect("github"),
            TrackerSyncProvider::Github
        );
        assert_eq!(
            TrackerSyncProvider::from_str("github_issues").expect("github_issues"),
            TrackerSyncProvider::Github
        );
        assert_eq!(
            TrackerSyncProvider::from_str("Jira").expect("jira"),
            TrackerSyncProvider::Jira
        );
        assert!(TrackerSyncProvider::from_str("trello").is_err());

        assert_eq!(
            tracker_adapter(TrackerSyncProvider::Linear).token_env_var(),
            "LINEAR_API_KEY"
        );
        assert_eq!(
            tracker_adapter(TrackerSyncProvider::Github).token_env_var(),
            "GITHUB_TOKEN"
        );
        assert_eq!(
            tracker_adapter(TrackerSyncProvider::Jira).token_env_var(),
            "JIRA_API_TOKEN"
        );
    }
}
