//! Deterministic PII/RGPD classification, compliance checklist reporting,
//! Git-friendly immutable Audit Trail export, and deterministic signal IDs.

use std::fmt::Write as _;

use routeloom_model::{DecisionStatus, DomainObject, ObjectId};
use serde::{Deserialize, Serialize};

use crate::graph::ProductGraph;

/// Classification result for a single `DomainObject` field suspected of holding PII.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PiiFieldFinding {
    pub object_id: ObjectId,
    pub object_name: String,
    pub table_name: Option<String>,
    pub field_name: String,
    pub category: String,
    pub legal_basis_hint: String,
    pub rls_enabled: bool,
}

/// Aggregated compliance & RGPD readiness snapshot compiled from the product graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplianceReport {
    pub project_name: String,
    pub pii_fields: Vec<PiiFieldFinding>,
    pub pii_without_rls_count: usize,
    pub total_objects: usize,
    pub rls_coverage_pct: u8,
    pub active_decisions: usize,
    pub rule_count: usize,
    pub frameworks: Vec<String>,
    pub audit_trail_markdown: String,
}

/// Classifies a single field name as PII/RGPD-relevant using deterministic token rules.
///
/// Returns `(category, legal_basis_hint)` when the field matches a known sensitive pattern.
#[must_use]
pub fn classify_pii_field(field_name: &str) -> Option<(&'static str, &'static str)> {
    let tokens = tokenize_identifier(field_name);
    if tokens.is_empty() {
        return None;
    }

    let joined = tokens.join("_");
    let has_token = |t: &str| tokens.iter().any(|tok| tok == t);
    let has_phrase = |p: &str| joined == p || joined.contains(p);

    // Email contact data
    if has_token("email") || has_token("courriel") || has_phrase("e_mail") {
        return Some(("contact", "contract"));
    }

    // Phone contact data
    if has_token("phone") || has_token("telephone") || has_token("tel") || has_token("mobile") {
        return Some(("contact", "contract"));
    }

    // Stripe / billing identifier (check before generic `customer_id`)
    if has_phrase("stripe_customer_id") || has_phrase("stripe_account_id") {
        return Some(("billing_identifier", "contract"));
    }

    // Financial / banking identifiers
    if has_token("iban") || has_token("bic") || has_token("rib") || has_phrase("bank_account") {
        return Some(("financial", "contract"));
    }

    // National identity numbers
    if has_token("ssn") || has_token("nir") || has_token("insee") || has_phrase("social_security") {
        return Some(("national_id", "legal_obligation"));
    }

    // Business registration identifiers
    if has_token("siret") || has_token("siren") {
        return Some(("business_identifier", "legal_obligation"));
    }

    // Credentials and secrets
    if has_token("password")
        || has_token("passwd")
        || has_token("pwd")
        || has_token("token")
        || has_token("secret")
        || has_phrase("api_key")
        || has_phrase("mot_de_passe")
    {
        return Some(("credential", "security_essential"));
    }

    // Network technical identifier (check before physical `address` so `ip_address` matches here)
    if has_phrase("ip_address")
        || has_phrase("client_ip")
        || has_phrase("remote_ip")
        || has_token("ip")
    {
        return Some(("technical_identifier", "legitimate_interest"));
    }

    // Physical address
    if has_token("address")
        || has_token("adresse")
        || has_token("street")
        || has_token("rue")
        || has_phrase("postal_code")
        || has_phrase("zip_code")
        || has_phrase("code_postal")
    {
        return Some(("location", "contract"));
    }

    // Date of birth
    if has_token("birth")
        || has_token("birthdate")
        || has_token("dob")
        || has_token("naissance")
        || has_phrase("birth_date")
        || has_phrase("date_naissance")
        || has_phrase("date_de_naissance")
    {
        return Some(("identity", "contract"));
    }

    // Personal names
    if has_phrase("first_name")
        || has_phrase("last_name")
        || has_phrase("full_name")
        || has_phrase("given_name")
        || has_phrase("family_name")
        || has_token("prenom")
        || has_token("nom")
    {
        return Some(("identity", "contract"));
    }

    // Account / customer identifiers
    if has_phrase("user_id") || has_phrase("customer_id") || has_phrase("client_id") {
        return Some(("identifier", "contract"));
    }

    None
}

/// Computes a deterministic, platform-stable signal ID using `blake3`.
///
/// Re-ingesting the same logical signal produces the same ID so callers upsert
/// instead of creating duplicate entries on a `Surface`.
#[must_use]
pub fn deterministic_signal_id(
    source: &str,
    surface_id: &str,
    summary: &str,
    rule_code: Option<&str>,
    scenario_code: Option<&str>,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(source.trim().to_ascii_lowercase().as_bytes());
    hasher.update(b"\x1f");
    hasher.update(surface_id.trim().as_bytes());
    hasher.update(b"\x1f");
    hasher.update(rule_code.unwrap_or("").trim().as_bytes());
    hasher.update(b"\x1f");
    hasher.update(scenario_code.unwrap_or("").trim().as_bytes());
    hasher.update(b"\x1f");
    hasher.update(summary.trim().to_ascii_lowercase().as_bytes());
    let hex = hasher.finalize().to_hex();
    let short_source = source
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>();
    let prefix = if short_source.is_empty() {
        "signal"
    } else {
        short_source.as_str()
    };
    format!("sig_{prefix}_{}", &hex.as_str()[..12])
}

/// Splits `snake_case`, kebab-case, dot-separated, and camelCase field names into lowercase tokens.
fn tokenize_identifier(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = raw.trim().chars().collect();

    for (idx, ch) in chars.iter().enumerate() {
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            continue;
        }
        let is_camel_split = idx > 0
            && ch.is_ascii_uppercase()
            && chars[idx - 1].is_ascii_lowercase()
            && !current.is_empty();
        if is_camel_split {
            tokens.push(std::mem::take(&mut current));
        }
        current.push(ch.to_ascii_lowercase());
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn is_object_rls_protected(object: &DomainObject) -> bool {
    match object.rls_enabled {
        Some(true) => true,
        Some(false) => false,
        None => !object.rls_matrix.is_empty(),
    }
}

fn pct_u8(numerator: usize, denominator: usize) -> u8 {
    if denominator == 0 {
        return 100;
    }
    let raw = (numerator * 100) / denominator;
    u8::try_from(raw.min(100)).unwrap_or(100)
}

impl ProductGraph {
    /// Builds a deterministic PII/RGPD compliance report and Git-friendly Markdown audit trail.
    #[must_use]
    pub fn build_compliance_report(&self) -> ComplianceReport {
        let project_name = self.snapshot().manifest.project.name.clone();
        let total_objects = self.objects().len();
        let mut protected_objects = 0_usize;
        let mut pii_fields = Vec::new();

        for object in self.objects().values() {
            let rls_enabled = is_object_rls_protected(object);
            if rls_enabled {
                protected_objects += 1;
            }
            for field in &object.fields {
                if let Some((category, legal_basis_hint)) = classify_pii_field(&field.name) {
                    pii_fields.push(PiiFieldFinding {
                        object_id: object.id.clone(),
                        object_name: object.name.clone(),
                        table_name: object.table_name.clone(),
                        field_name: field.name.clone(),
                        category: category.to_owned(),
                        legal_basis_hint: legal_basis_hint.to_owned(),
                        rls_enabled,
                    });
                }
            }
        }

        let pii_without_rls_count = pii_fields.iter().filter(|f| !f.rls_enabled).count();
        let rls_coverage_pct = pct_u8(protected_objects, total_objects);
        let active_decisions = self
            .decisions()
            .values()
            .filter(|d| d.status == DecisionStatus::Active)
            .count();
        let rule_count = self.rules().len();
        let frameworks = vec![
            "RGPD".to_owned(),
            "SOC 2".to_owned(),
            "ISO 27001".to_owned(),
            "EAA".to_owned(),
        ];

        let audit_trail_markdown = self.render_audit_trail_markdown(
            &project_name,
            &pii_fields,
            pii_without_rls_count,
            total_objects,
            rls_coverage_pct,
            active_decisions,
            rule_count,
            &frameworks,
        );

        ComplianceReport {
            project_name,
            pii_fields,
            pii_without_rls_count,
            total_objects,
            rls_coverage_pct,
            active_decisions,
            rule_count,
            frameworks,
            audit_trail_markdown,
        }
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn render_audit_trail_markdown(
        &self,
        project_name: &str,
        pii_fields: &[PiiFieldFinding],
        pii_without_rls_count: usize,
        total_objects: usize,
        rls_coverage_pct: u8,
        active_decisions: usize,
        rule_count: usize,
        frameworks: &[String],
    ) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Compliance & Audit Trail — {project_name}\n");
        let _ = writeln!(
            out,
            "- **Domain objects**: {total_objects}\n\
             - **RLS coverage**: {rls_coverage_pct}%\n\
             - **PII fields detected**: {}\n\
             - **PII fields without RLS**: {pii_without_rls_count}\n\
             - **Active decisions**: {active_decisions}\n\
             - **Business rules**: {rule_count}\n",
            pii_fields.len()
        );

        out.push_str("## Frameworks Checklist\n\n");
        for framework in frameworks {
            let (checked, note) = match framework.as_str() {
                "RGPD" => (
                    pii_without_rls_count == 0,
                    if pii_without_rls_count == 0 {
                        "All detected PII fields sit on RLS-protected objects".to_owned()
                    } else {
                        format!("{pii_without_rls_count} PII field(s) lack RLS protection")
                    },
                ),
                "SOC 2" => (
                    rls_coverage_pct == 100 && active_decisions > 0,
                    format!(
                        "RLS coverage {rls_coverage_pct}%, {active_decisions} active normative decision(s)"
                    ),
                ),
                "ISO 27001" => (
                    rule_count > 0 && pii_without_rls_count == 0,
                    format!("{rule_count} documented rule(s), access matrix tracked in Git"),
                ),
                "EAA" => (
                    self.design().is_some(),
                    if self.design().is_some() {
                        "Design contract tokens tracked for contrast/accessibility audits".to_owned()
                    } else {
                        "No design contract captured yet".to_owned()
                    },
                ),
                _ => (false, "Manual review required".to_owned()),
            };
            let mark = if checked { "x" } else { " " };
            let _ = writeln!(out, "- [{mark}] **{framework}** — {note}");
        }

        out.push_str("\n## PII Field Inventory\n\n");
        if pii_fields.is_empty() {
            out.push_str("_No PII fields detected across domain objects._\n");
        } else {
            out.push_str("| Object | Table | Field | Category | Legal Basis Hint | RLS |\n");
            out.push_str("| --- | --- | --- | --- | --- | --- |\n");
            for finding in pii_fields {
                let table = finding.table_name.as_deref().unwrap_or("-");
                let rls = if finding.rls_enabled {
                    "enabled"
                } else {
                    "MISSING"
                };
                let _ = writeln!(
                    out,
                    "| {} | {} | `{}` | {} | {} | {} |",
                    finding.object_name,
                    table,
                    finding.field_name,
                    finding.category,
                    finding.legal_basis_hint,
                    rls
                );
            }
        }

        out.push_str("\n## Active Normative Decisions\n\n");
        let active: Vec<_> = self
            .decisions()
            .values()
            .filter(|d| d.status == DecisionStatus::Active)
            .collect();
        if active.is_empty() {
            out.push_str("_No active decisions recorded._\n");
        } else {
            out.push_str("| Code | Title | Hash |\n");
            out.push_str("| --- | --- | --- |\n");
            for decision in active {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | `{}` |",
                    decision.code, decision.title, decision.rev_hash
                );
            }
        }

        out.push_str("\n## Business Rules\n\n");
        if self.rules().is_empty() {
            out.push_str("_No business rules recorded._\n");
        } else {
            out.push_str("| Code | Title | Severity | Hash |\n");
            out.push_str("| --- | --- | --- | --- |\n");
            for rule in self.rules().values() {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {:?} | `{}` |",
                    rule.code, rule.title, rule.severity, rule.rev_hash
                );
            }
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::{TimeZone, Utc};
    use routeloom_model::{
        BusinessRule, Decision, DecisionId, DecisionStatus, DomainObject, Manifest, ObjectField,
        ObjectId, PersonaId, RevHash, RlsPermissions, RuleId, RuleSeverity,
    };
    use routeloom_store::RepoSnapshot;

    use super::*;

    fn fixed_ts() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 24, 12, 0, 0)
            .single()
            .expect("ts")
    }

    fn make_field(name: &str) -> ObjectField {
        ObjectField {
            name: name.to_owned(),
            field_type: "text".to_owned(),
            required: false,
            notes: String::new(),
        }
    }

    fn make_object(
        id: &str,
        name: &str,
        table: &str,
        fields: &[&str],
        rls_enabled: Option<bool>,
        with_rls_matrix: bool,
    ) -> DomainObject {
        let mut rls_matrix = BTreeMap::new();
        if with_rls_matrix {
            rls_matrix.insert(
                PersonaId::generate(),
                RlsPermissions {
                    read: true,
                    create: false,
                    update: false,
                    delete: false,
                },
            );
        }
        let mut obj = DomainObject {
            id: id.parse::<ObjectId>().expect("obj id"),
            name: name.to_owned(),
            description: String::new(),
            table_name: Some(table.to_owned()),
            rls_enabled,
            created_at: fixed_ts(),
            updated_at: fixed_ts(),
            rev_hash: "00000000".parse::<RevHash>().expect("hash"),
            endpoints: Vec::new(),
            fields: fields.iter().map(|f| make_field(f)).collect(),
            raw_policies: Vec::new(),
            endpoint_audits: Vec::new(),
            rls_matrix,
            validated_refs: BTreeMap::new(),
            lifecycle: None,
        };
        obj.refresh_rev_hash().expect("refresh");
        obj
    }

    fn sample_snapshot() -> RepoSnapshot {
        let manifest = Manifest::new("compliance-demo", "PII test repo");
        let mut objects = BTreeMap::new();
        let customer = make_object(
            "obj_01j00000000000000000000001",
            "Customer",
            "customers",
            &[
                "email",
                "phone_number",
                "adresse_postale",
                "iban",
                "bic",
                "nir",
                "ip_address",
                "date_naissance",
                "password_hash",
                "first_name",
                "lastName",
                "nom",
                "prenom",
                "user_id",
                "stripe_customer_id",
                "siret",
                "description",
                "nombre_items",
                "telemetry_enabled",
            ],
            Some(true),
            true,
        );
        let unprotected = make_object(
            "obj_01j00000000000000000000002",
            "AuditLead",
            "audit_leads",
            &["email", "siren", "api_secret", "status"],
            Some(false),
            false,
        );
        objects.insert(customer.id.clone(), customer);
        objects.insert(unprotected.id.clone(), unprotected);

        let mut decisions = BTreeMap::new();
        let mut dec = Decision {
            id: "dec_01j00000000000000000000001"
                .parse::<DecisionId>()
                .expect("dec id"),
            code: "DEC-001".to_owned(),
            title: "Enable RLS everywhere".to_owned(),
            status: DecisionStatus::Active,
            statement: "Every PII table must enable Postgres RLS.".to_owned(),
            rationale: "RGPD compliance".to_owned(),
            alternatives_rejected: Vec::new(),
            superseded_by: None,
            depends_on: Vec::new(),
            origin: "human".to_owned(),
            reviewed_by: Some("human".to_owned()),
            created_at: fixed_ts(),
            updated_at: fixed_ts(),
            rev_hash: "00000000".parse::<RevHash>().expect("hash"),
            validated_refs: BTreeMap::new(),
        };
        dec.refresh_rev_hash().expect("refresh");
        decisions.insert(dec.id.clone(), dec);

        let mut rules = BTreeMap::new();
        let mut rule = BusinessRule {
            id: "rm_01j00000000000000000000001"
                .parse::<RuleId>()
                .expect("rule id"),
            code: "RM-001".to_owned(),
            title: "No plaintext secrets".to_owned(),
            statement: "Secrets must be hashed or stored in a vault.".to_owned(),
            severity: RuleSeverity::Must,
            object_id: None,
            surface_ids: Vec::new(),
            created_at: fixed_ts(),
            updated_at: fixed_ts(),
            rev_hash: "00000000".parse::<RevHash>().expect("hash"),
            validated_refs: BTreeMap::new(),
        };
        rule.refresh_rev_hash().expect("refresh");
        rules.insert(rule.id.clone(), rule);

        RepoSnapshot {
            manifest,
            decisions,
            surfaces: BTreeMap::new(),
            personas: BTreeMap::new(),
            scenarios: BTreeMap::new(),
            rules,
            objects,
            design: None,
            tracker_links: routeloom_model::TrackerLinksFile::default(),
            layout: routeloom_model::CanvasLayout::default(),
            proposals: BTreeMap::new(),
            parse_errors: Vec::new(),
        }
    }

    #[test]
    fn classifies_pii_fields_and_avoids_false_positives() {
        assert_eq!(classify_pii_field("email"), Some(("contact", "contract")));
        assert_eq!(
            classify_pii_field("tel_mobile"),
            Some(("contact", "contract"))
        );
        assert_eq!(
            classify_pii_field("adresse"),
            Some(("location", "contract"))
        );
        assert_eq!(classify_pii_field("iban"), Some(("financial", "contract")));
        assert_eq!(classify_pii_field("bic"), Some(("financial", "contract")));
        assert_eq!(
            classify_pii_field("ssn"),
            Some(("national_id", "legal_obligation"))
        );
        assert_eq!(
            classify_pii_field("insee_code"),
            Some(("national_id", "legal_obligation"))
        );
        assert_eq!(
            classify_pii_field("ip_address"),
            Some(("technical_identifier", "legitimate_interest"))
        );
        assert_eq!(
            classify_pii_field("reset_token"),
            Some(("credential", "security_essential"))
        );
        assert_eq!(
            classify_pii_field("stripe_customer_id"),
            Some(("billing_identifier", "contract"))
        );
        assert_eq!(
            classify_pii_field("customer_id"),
            Some(("identifier", "contract"))
        );
        assert_eq!(
            classify_pii_field("siret"),
            Some(("business_identifier", "legal_obligation"))
        );
        assert_eq!(
            classify_pii_field("siren"),
            Some(("business_identifier", "legal_obligation"))
        );
        assert_eq!(classify_pii_field("public_flag"), None);
        assert_eq!(classify_pii_field("nombre_items"), None);
        assert_eq!(classify_pii_field("telemetry_enabled"), None);
        assert_eq!(classify_pii_field("description"), None);
    }

    #[test]
    fn computes_unprotected_pii_count_and_markdown_audit_trail() {
        let graph = ProductGraph::from_snapshot(sample_snapshot());
        let report = graph.build_compliance_report();

        assert_eq!(report.project_name, "compliance-demo");
        assert_eq!(report.total_objects, 2);
        assert_eq!(report.rls_coverage_pct, 50);
        assert_eq!(report.active_decisions, 1);
        assert_eq!(report.rule_count, 1);
        assert_eq!(report.frameworks, vec!["RGPD", "SOC 2", "ISO 27001", "EAA"]);
        // 16 PII fields on Customer (RLS enabled) + 3 PII fields on AuditLead (RLS disabled)
        assert_eq!(report.pii_fields.len(), 19);
        assert_eq!(report.pii_without_rls_count, 3);

        let md = &report.audit_trail_markdown;
        assert!(md.contains("# Compliance & Audit Trail — compliance-demo"));
        assert!(md.contains("- [ ] **RGPD**"));
        assert!(md.contains("**SOC 2**"));
        assert!(md.contains("**ISO 27001**"));
        assert!(md.contains("**EAA**"));
        assert!(md.contains("| AuditLead | audit_leads | `email` |"));
        assert!(md.contains("MISSING"));
        assert!(md.contains("`DEC-001`"));
        assert!(md.contains("`RM-001`"));

        // Deterministic export across repeated runs
        let second = graph.build_compliance_report();
        assert_eq!(report, second);
    }

    #[test]
    fn deterministic_signal_id_is_stable_and_normalized() {
        let a = deterministic_signal_id("Sentry", "surf_1", "Timeout on save", Some("RM-1"), None);
        let b = deterministic_signal_id("sentry", "surf_1", "timeout on save", Some("RM-1"), None);
        let c = deterministic_signal_id("sentry", "surf_2", "timeout on save", Some("RM-1"), None);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.starts_with("sig_sentry_"));
    }
}
