use std::fmt::Write as _;

use routeloom_model::{CompiledBundle, EntityId, GeneratedTicket};
use serde::Serialize;

use crate::error::PortError;

/// Framework-agnostic export port turning a [`CompiledBundle`] into Markdown or issue-tracker JSON.
pub trait TrackerPort: Send + Sync {
    /// Renders a consolidated Markdown specification, roadmap, and ticket backlog.
    fn export_markdown(&self, bundle: &CompiledBundle) -> String;

    /// Renders a Linear-compatible JSON backlog payload ready for offline import.
    fn export_linear_json(&self, bundle: &CompiledBundle) -> Result<String, PortError>;
}

/// Deterministic offline [`TrackerPort`] implementation shipped by default.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultTrackerExporter;

#[derive(Debug, Serialize)]
#[allow(clippy::struct_field_names)]
struct LinearBacklogSummary {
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
    summary: LinearBacklogSummary,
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
            summary: LinearBacklogSummary {
                ticket_count: issues.len(),
                error_count: bundle.diagnostic_summary.error_count,
                warning_count: bundle.diagnostic_summary.warning_count,
            },
            issues,
        };

        let mut json = serde_json::to_string_pretty(&payload)
            .map_err(|err| PortError::Serialization(err.to_string()))?;
        json.push('\n');
        Ok(json)
    }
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

#[cfg(test)]
mod tests {
    use routeloom_model::CompiledBundle;
    use serde_json::{json, Value};

    use super::{DefaultTrackerExporter, TrackerPort};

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
        assert_eq!(parsed["summary"]["ticket_count"], 1);
        assert_eq!(parsed["summary"]["warning_count"], 1);
        assert_eq!(parsed["issues"][0]["identifier"], "RL-001");
        assert_eq!(parsed["issues"][0]["priority"], 1);
        assert_eq!(parsed["issues"][0]["layer"], "back");
    }
}
