//! Deterministic contract hashing, task tier classification, freshness verification,
//! and anti-regression ratchet gate for RouteLoom Phase 4.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use routeloom_model::{
    ApiEndpointAudit, ContractVerifyReport, DecisionStatus, DiagnosticSeverity, EdgeKind, EntityId,
    ObjectId, RatchetReport, RatchetViolation, Surface, SurfaceStatus, TaskTier,
};

use crate::graph::ProductGraph;

/// Length (in hex chars) of the truncated BLAKE3 contract hash prefix.
pub const CONTRACT_HASH_PREFIX_LEN: usize = 16;

/// Computes the deterministic 16-hex-character BLAKE3 prefix hash of a contract Markdown body.
#[must_use]
pub fn compute_contract_hash(markdown: &str) -> String {
    let digest = blake3::hash(markdown.as_bytes());
    let hex = digest.to_hex();
    hex.as_str()[..CONTRACT_HASH_PREFIX_LEN].to_owned()
}

/// Classifies the implementation complexity tier of a single [`Surface`] within `graph`.
///
/// - [`TaskTier::Tier3Architecture`]: `>= 6` direct objects, high blast radius
///   (`>= 5` other active surfaces sharing its direct objects or `>= 3` cross-zone edges),
///   or cross-zone business rules / active decisions (ADR).
/// - [`TaskTier::Tier1Scoped`]: `<= 2` direct objects and no lifecycle state machine.
/// - [`TaskTier::Tier2MultiLayer`]: everything else.
#[must_use]
pub fn classify_page_task_tier(surface: &Surface, graph: &ProductGraph) -> TaskTier {
    let direct_ids = effective_direct_objects(surface);
    let direct_count = direct_ids.len();
    let has_lifecycle = direct_ids
        .iter()
        .filter_map(|id| graph.object(id))
        .any(|obj| obj.lifecycle.is_some());

    let surface_zone = zone_label(surface);

    // Cross-zone outgoing business edges.
    let cross_zone_edges = surface
        .edges
        .iter()
        .filter(|e| e.kind != EdgeKind::NavigationChrome && e.target_id != surface.id)
        .filter_map(|e| graph.surface(&e.target_id))
        .filter(|target| target.status != SurfaceStatus::Deprecated)
        .filter(|target| zone_label(target) != surface_zone)
        .count();

    // Other active surfaces sharing at least one direct domain object.
    let sharing_surfaces = if direct_ids.is_empty() {
        0
    } else {
        graph
            .surfaces()
            .values()
            .filter(|other| other.id != surface.id && other.status != SurfaceStatus::Deprecated)
            .filter(|other| {
                effective_direct_objects(other)
                    .iter()
                    .any(|oid| direct_ids.contains(oid))
            })
            .count()
    };

    // Cross-zone business rules referencing this surface AND a surface in another zone.
    let has_cross_zone_rule = graph.rules().values().any(|rule| {
        rule.surface_ids.contains(&surface.id)
            && rule.surface_ids.iter().any(|sid| {
                sid != &surface.id
                    && graph
                        .surface(sid)
                        .is_some_and(|other| zone_label(other) != surface_zone)
            })
    });

    // Active decisions (ADR) validated on this surface AND on a surface in another zone.
    let has_cross_zone_adr = graph.decisions().values().any(|dec| {
        if dec.status != DecisionStatus::Active {
            return false;
        }
        let dec_entity = EntityId::from(dec.id.clone());
        if !surface.validated_refs.contains_key(&dec_entity) {
            return false;
        }
        graph.surfaces().values().any(|other| {
            other.id != surface.id
                && other.status != SurfaceStatus::Deprecated
                && zone_label(other) != surface_zone
                && other.validated_refs.contains_key(&dec_entity)
        })
    });

    let high_blast_radius = sharing_surfaces >= 5 || cross_zone_edges >= 3;
    if direct_count >= 6 || high_blast_radius || has_cross_zone_rule || has_cross_zone_adr {
        TaskTier::Tier3Architecture
    } else if direct_count <= 2 && !has_lifecycle {
        TaskTier::Tier1Scoped
    } else {
        TaskTier::Tier2MultiLayer
    }
}

/// Classifies the implementation complexity tier of a multi-surface feature zone.
#[must_use]
pub fn classify_feature_task_tier(zone_surfaces: &[&Surface], shared_objects: usize) -> TaskTier {
    let mut unique_objects: BTreeSet<ObjectId> = BTreeSet::new();
    for surface in zone_surfaces {
        unique_objects.extend(effective_direct_objects(surface));
    }

    if zone_surfaces.len() >= 6 || shared_objects >= 3 || unique_objects.len() >= 6 {
        TaskTier::Tier3Architecture
    } else if zone_surfaces.len() <= 2 && shared_objects == 0 && unique_objects.len() <= 2 {
        TaskTier::Tier1Scoped
    } else {
        TaskTier::Tier2MultiLayer
    }
}

/// Verifies a previously issued contract hash against the current contract state.
#[must_use]
pub fn verify_contract(
    target: &str,
    base_hash: &str,
    current_hash: &str,
    markdown: &str,
) -> ContractVerifyReport {
    let base_trimmed = base_hash.trim();
    let current_trimmed = current_hash.trim();
    let up_to_date = !base_trimmed.is_empty() && base_trimmed == current_trimmed;

    let mut delta_summary = Vec::new();
    let mut delta_markdown = String::new();

    if up_to_date {
        delta_summary.push(format!(
            "Contract `{target}` matches base hash `{current_trimmed}`."
        ));
        let _ = writeln!(
            delta_markdown,
            "## Contract Verification — `{target}`\n\n- Status: **UP TO DATE**\n- Hash: `{current_trimmed}`"
        );
    } else {
        let headings: Vec<&str> = markdown
            .lines()
            .filter(|line| line.starts_with("## "))
            .map(str::trim)
            .collect();
        let line_count = markdown.lines().count();

        delta_summary.push(format!(
            "Hash changed for `{target}`: `{base_trimmed}` -> `{current_trimmed}`."
        ));
        delta_summary.push(format!(
            "Current contract has {line_count} line(s) across {} section(s).",
            headings.len()
        ));

        let _ = writeln!(delta_markdown, "## Contract Verification — `{target}`\n");
        let _ = writeln!(delta_markdown, "- Status: **OUTDATED (hash mismatch)**");
        let _ = writeln!(delta_markdown, "- Base hash: `{base_trimmed}`");
        let _ = writeln!(delta_markdown, "- Current hash: `{current_trimmed}`");
        let _ = writeln!(delta_markdown, "- Lines: `{line_count}`");
        if !headings.is_empty() {
            let _ = writeln!(delta_markdown, "\n### Current Sections");
            for h in headings {
                let _ = writeln!(delta_markdown, "- {h}");
            }
        }
        let _ = writeln!(
            delta_markdown,
            "\nRe-read the latest contract before continuing implementation."
        );
    }

    ContractVerifyReport {
        target: target.to_owned(),
        base_hash: base_trimmed.to_owned(),
        current_hash: current_trimmed.to_owned(),
        up_to_date,
        delta_summary,
        delta_markdown,
    }
}

/// Evaluates the anti-regression ratchet gate comparing `base` against `head`,
/// optionally failing on `Error`-severity external security findings.
#[must_use]
pub fn evaluate_ratchet_with_external(
    base: &ProductGraph,
    head: &ProductGraph,
    base_ref: &str,
    repo_root: Option<&Path>,
    external_findings: &[routeloom_model::ExternalAuditFinding],
) -> RatchetReport {
    let mut report = evaluate_ratchet(base_ref, base, head, repo_root);
    for finding in external_findings {
        if finding.axis == "security" && finding.severity == DiagnosticSeverity::Error {
            report.violations.push(RatchetViolation {
                kind: "external_security_error".to_owned(),
                severity: DiagnosticSeverity::Error,
                message: format!(
                    "[{}] {}: {}",
                    finding.tool, finding.rule_id, finding.message
                ),
                file: finding.file_path.clone(),
            });
        }
    }
    report.passed = report
        .violations
        .iter()
        .all(|v| v.severity != DiagnosticSeverity::Error);
    report.markdown = format_ratchet_markdown(
        base_ref,
        report.passed,
        report.base_score,
        report.current_score,
        &report.violations,
    );
    report
}

/// Evaluates the anti-regression ratchet gate comparing `base` against `head`.
///
/// Hard errors (fail `passed`):
/// - `"score_regression"`: `head` global audit score dropped below `base`.
/// - `"rls_weakened"`: a table with `rls_enabled == Some(true)` in `base` lost RLS in `head`.
/// - `"api_guard_removed"`: a guarded API endpoint in `base` lost its auth guard in `head`.
///
/// Warnings (when `repo_root` is `Some`):
/// - `"permissive_rls_policy"`: SQL migration contains `USING (true)` on `FOR ALL/INSERT/UPDATE/DELETE`.
/// - `"skipped_e2e_test"`: Playwright spec contains `.skip(`.
#[must_use]
pub fn evaluate_ratchet(
    base_ref: &str,
    base: &ProductGraph,
    head: &ProductGraph,
    repo_root: Option<&Path>,
) -> RatchetReport {
    let base_score = i32::from(base.build_audit_report().global_score);
    let current_score = i32::from(head.build_audit_report().global_score);

    let mut violations = Vec::new();

    // 1. Score regression check.
    if current_score < base_score {
        violations.push(RatchetViolation {
            kind: "score_regression".to_owned(),
            severity: DiagnosticSeverity::Error,
            message: format!(
                "Audit global score regressed from {base_score}/100 to {current_score}/100 ({} delta).",
                current_score - base_score
            ),
            file: None,
        });
    }

    // 2. RLS weakened check (table present in both base and head).
    let head_objects_by_key: BTreeMap<String, _> = head
        .objects()
        .values()
        .map(|obj| (object_ratchet_key(obj), obj))
        .collect();
    for base_obj in base.objects().values() {
        if base_obj.rls_enabled != Some(true) {
            continue;
        }
        let key = object_ratchet_key(base_obj);
        if let Some(head_obj) = head_objects_by_key.get(&key) {
            if head_obj.rls_enabled != Some(true) {
                let table_label = base_obj
                    .table_name
                    .as_deref()
                    .unwrap_or(base_obj.name.as_str());
                violations.push(RatchetViolation {
                    kind: "rls_weakened".to_owned(),
                    severity: DiagnosticSeverity::Error,
                    message: format!(
                        "RLS was disabled or removed on table `{table_label}` (previously enabled at `{base_ref}`)."
                    ),
                    file: None,
                });
            }
        }
    }

    // 3. API auth guard removed check.
    let base_endpoints = collect_endpoint_audits(base);
    let head_endpoints = collect_endpoint_audits(head);
    for ((method, path), base_ep) in &base_endpoints {
        if base_ep.auth_guard.is_none() {
            continue;
        }
        if let Some(head_ep) = head_endpoints.get(&(method.clone(), path.clone())) {
            if head_ep.auth_guard.is_none() && !head_ep.is_public_webhook {
                let prev_guard = base_ep.auth_guard.as_deref().unwrap_or("unknown");
                violations.push(RatchetViolation {
                    kind: "api_guard_removed".to_owned(),
                    severity: DiagnosticSeverity::Error,
                    message: format!(
                        "Auth guard `{prev_guard}` was removed from `{method} {path}`."
                    ),
                    file: Some(head_ep.source_file.clone()),
                });
            }
        }
    }

    // 4. Optional repo-level static anti-cheating scans.
    if let Some(root) = repo_root {
        scan_permissive_rls_policies(root, &mut violations);
        scan_skipped_e2e_tests(root, &mut violations);
        scan_unauthorized_routeloom_edits(root, base_ref, &mut violations);
    }

    let passed = violations
        .iter()
        .all(|v| v.severity != DiagnosticSeverity::Error);
    let markdown =
        format_ratchet_markdown(base_ref, passed, base_score, current_score, &violations);

    RatchetReport {
        base_ref: base_ref.to_owned(),
        passed,
        base_score,
        current_score,
        violations,
        markdown,
    }
}

fn format_ratchet_markdown(
    base_ref: &str,
    passed: bool,
    base_score: i32,
    current_score: i32,
    violations: &[RatchetViolation],
) -> String {
    let mut md = String::new();
    let status = if passed { "PASS" } else { "FAIL" };
    let _ = writeln!(
        md,
        "## RouteLoom Ratchet Gate (`{base_ref}` -> working tree)"
    );
    let _ = writeln!(md);
    let _ = writeln!(md, "- **Status**: `{status}`");
    let _ = writeln!(
        md,
        "- **Score**: **{base_score}/100 -> {current_score}/100** ({:+})",
        current_score - base_score
    );
    let error_count = violations
        .iter()
        .filter(|v| v.severity == DiagnosticSeverity::Error)
        .count();
    let warning_count = violations
        .iter()
        .filter(|v| v.severity == DiagnosticSeverity::Warning)
        .count();
    let _ = writeln!(
        md,
        "- **Violations**: `{error_count}` error(s), `{warning_count}` warning(s)"
    );

    if violations.is_empty() {
        let _ = writeln!(md, "\nNo regressions or anti-cheating warnings detected.");
        return md;
    }

    let _ = writeln!(md, "\n### Violations");
    for v in violations {
        let sev = match v.severity {
            DiagnosticSeverity::Error => "ERROR",
            DiagnosticSeverity::Warning => "WARN",
            DiagnosticSeverity::Info => "INFO",
        };
        if let Some(file) = &v.file {
            let _ = writeln!(md, "- **[{sev}] `{}`** (`{file}`) — {}", v.kind, v.message);
        } else {
            let _ = writeln!(md, "- **[{sev}] `{}`** — {}", v.kind, v.message);
        }
    }
    md
}

fn effective_direct_objects(surface: &Surface) -> BTreeSet<ObjectId> {
    let source = if surface.direct_object_refs.is_empty() {
        &surface.object_refs
    } else {
        &surface.direct_object_refs
    };
    source.iter().cloned().collect()
}

fn zone_label(surface: &Surface) -> &str {
    crate::feature_contract::zone_key_of(surface)
}

fn object_ratchet_key(obj: &routeloom_model::DomainObject) -> String {
    obj.table_name
        .as_deref()
        .map_or_else(|| obj.id.to_string(), |t| t.trim().to_ascii_lowercase())
}

fn collect_endpoint_audits(graph: &ProductGraph) -> BTreeMap<(String, String), ApiEndpointAudit> {
    let mut map: BTreeMap<(String, String), ApiEndpointAudit> = BTreeMap::new();
    for obj in graph.objects().values() {
        for ep in &obj.endpoint_audits {
            let key = (ep.method.to_ascii_uppercase(), ep.path.clone());
            map.entry(key)
                .and_modify(|existing| {
                    if existing.auth_guard.is_none() && ep.auth_guard.is_some() {
                        existing.auth_guard.clone_from(&ep.auth_guard);
                    }
                    existing.is_public_webhook |= ep.is_public_webhook;
                })
                .or_insert_with(|| ep.clone());
        }
    }
    map
}

fn scan_permissive_rls_policies(root: &Path, violations: &mut Vec<RatchetViolation>) {
    let mut sql_files = Vec::new();
    collect_files_recursive(root, &mut sql_files, &|path| {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("sql"))
            && path.components().any(|c| {
                c.as_os_str()
                    .to_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case("migrations"))
            })
    });
    sql_files.sort();

    for path in sql_files {
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let rel = relative_display(root, &path);
        for statement in content.split(';') {
            if is_permissive_mutation_policy(statement) {
                violations.push(RatchetViolation {
                    kind: "permissive_rls_policy".to_owned(),
                    severity: DiagnosticSeverity::Warning,
                    message: "SQL RLS policy uses permissive `USING (true)` on a write/all policy."
                        .to_owned(),
                    file: Some(rel.clone()),
                });
            }
        }
    }
}

fn is_permissive_mutation_policy(raw_statement: &str) -> bool {
    let normalized = raw_statement
        .lines()
        .map(|line| line.split("--").next().unwrap_or("").trim())
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let tokens = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    if !tokens.contains("create policy") {
        return false;
    }
    let is_mutation_or_all = tokens.contains(" for all ")
        || tokens.contains(" for insert ")
        || tokens.contains(" for update ")
        || tokens.contains(" for delete ");
    if !is_mutation_or_all {
        return false;
    }
    let compact: String = tokens.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("using(true)")
}

fn scan_skipped_e2e_tests(root: &Path, violations: &mut Vec<RatchetViolation>) {
    let mut spec_files = Vec::new();
    collect_files_recursive(root, &mut spec_files, &|path| {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        name.ends_with(".spec.ts")
            || name.ends_with(".spec.tsx")
            || name.ends_with(".spec.js")
            || name.ends_with(".spec.mjs")
            || name.ends_with(".spec.cjs")
    });
    spec_files.sort();

    for path in spec_files {
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let rel = relative_display(root, &path);
        for (idx, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*") {
                continue;
            }
            if trimmed.contains(".skip(") {
                violations.push(RatchetViolation {
                    kind: "skipped_e2e_test".to_owned(),
                    severity: DiagnosticSeverity::Warning,
                    message: format!(
                        "Playwright spec skips a test at line {} (`.skip(`).",
                        idx + 1
                    ),
                    file: Some(rel.clone()),
                });
            }
        }
    }
}

fn collect_files_recursive(
    dir: &Path,
    out: &mut Vec<std::path::PathBuf>,
    predicate: &dyn Fn(&Path) -> bool,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if path.is_dir() {
            if matches!(
                name.as_ref(),
                ".git" | "node_modules" | "target" | ".routeloom" | ".next" | "dist"
            ) {
                continue;
            }
            collect_files_recursive(&path, out, predicate);
        } else if path.is_file() && predicate(&path) {
            out.push(path);
        }
    }
}

fn is_safe_git_ref(base_ref: &str) -> bool {
    let trimmed = base_ref.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 128
        && !trimmed.starts_with('-')
        && !trimmed.contains("..")
        && !trimmed
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\0')
}

/// Flags direct modifications to canonical `.routeloom/` files outside `staged-proposals/`
/// and `local/` when comparing against `base_ref`, plus missing `CODEOWNERS` protection.
fn scan_unauthorized_routeloom_edits(
    root: &Path,
    base_ref: &str,
    violations: &mut Vec<RatchetViolation>,
) {
    if !is_safe_git_ref(base_ref) {
        return;
    }
    let output = std::process::Command::new("git")
        .args(["diff", "--name-only", base_ref, "--", ".routeloom"])
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    let Ok(out) = output else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut found_direct = false;
    for raw_line in stdout.lines() {
        let rel = raw_line.trim().replace('\\', "/");
        if rel.is_empty()
            || !rel.starts_with(".routeloom/")
            || rel.starts_with(".routeloom/staged-proposals/")
            || rel.starts_with(".routeloom/local/")
        {
            continue;
        }
        found_direct = true;
        violations.push(RatchetViolation {
            kind: "direct_routeloom_edit".to_owned(),
            severity: DiagnosticSeverity::Warning,
            message: "Direct edit to canonical `.routeloom/` file outside `staged-proposals/` (requires human review / CODEOWNERS).".to_owned(),
            file: Some(rel),
        });
    }

    if found_direct && !has_routeloom_codeowners(root) {
        violations.push(RatchetViolation {
            kind: "missing_routeloom_codeowners".to_owned(),
            severity: DiagnosticSeverity::Warning,
            message: "No `CODEOWNERS` rule protects `.routeloom/` from unreviewed direct edits."
                .to_owned(),
            file: None,
        });
    }
}

fn has_routeloom_codeowners(root: &Path) -> bool {
    for rel in [".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"] {
        let path = root.join(rel);
        if let Ok(content) = fs::read_to_string(path) {
            if content.lines().any(|line| {
                let t = line.trim();
                !t.starts_with('#') && t.contains(".routeloom")
            }) {
                return true;
            }
        }
    }
    false
}

fn relative_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::{TimeZone, Utc};
    use routeloom_model::{
        BusinessRule, Decision, DecisionId, DecisionStatus, DomainObject, EntityId, Fidelity,
        LifecycleTransition, Manifest, ObjectField, ObjectId, ObjectLifecycle, RevHash, RuleId,
        RuleSeverity, Surface, SurfaceEdge, SurfaceId, SurfaceKind, SurfaceStates, SurfaceStatus,
        TaskTier,
    };
    use routeloom_store::RepoSnapshot;
    use tempfile::TempDir;

    use super::*;

    fn ts() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 24, 12, 0, 0)
            .single()
            .expect("timestamp")
    }

    fn empty_snapshot() -> RepoSnapshot {
        RepoSnapshot {
            manifest: Manifest::new("ratchet-demo", "test"),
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
        }
    }

    fn make_object(id: &str, name: &str, table: &str, rls: Option<bool>) -> DomainObject {
        DomainObject {
            id: id.parse::<ObjectId>().expect("obj id"),
            name: name.to_owned(),
            description: String::new(),
            table_name: Some(table.to_owned()),
            rls_enabled: rls,
            created_at: ts(),
            updated_at: ts(),
            rev_hash: "00000000".parse::<RevHash>().expect("hash"),
            endpoints: Vec::new(),
            fields: vec![ObjectField {
                name: "id".to_owned(),
                field_type: "uuid".to_owned(),
                required: true,
                notes: String::new(),
            }],
            raw_policies: Vec::new(),
            endpoint_audits: Vec::new(),
            rls_matrix: BTreeMap::new(),
            validated_refs: BTreeMap::new(),
            lifecycle: None,
        }
    }

    fn make_surface(id: &str, title: &str, zone: &str, direct_objs: Vec<ObjectId>) -> Surface {
        Surface {
            id: id.parse::<SurfaceId>().expect("surf id"),
            title: title.to_owned(),
            summary: format!("{title} summary"),
            kind: SurfaceKind::Page,
            channel: None,
            fidelity: Fidelity::Intention,
            status: SurfaceStatus::Existing,
            archetype: None,
            zone: Some(zone.to_owned()),
            external_entry: false,
            object_refs: direct_objs.clone(),
            direct_object_refs: direct_objs,
            replaces_surface_id: None,
            code_binding: None,
            states: SurfaceStates::default(),
            edges: Vec::new(),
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
    fn compute_contract_hash_is_deterministic_16_hex_chars() {
        let h1 = compute_contract_hash("# Hello\n- item");
        let h2 = compute_contract_hash("# Hello\n- item");
        let h3 = compute_contract_hash("# Hello\n- changed");
        assert_eq!(h1.len(), 16);
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
        assert!(h1.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn classify_page_and_feature_task_tiers() {
        let o1 = make_object(
            "obj_01j9rtc0000000000000000001",
            "Order",
            "orders",
            Some(true),
        );
        let mut o2 = make_object(
            "obj_01j9rtc0000000000000000002",
            "Quote",
            "quotes",
            Some(true),
        );
        o2.lifecycle = Some(ObjectLifecycle {
            initial_state: "draft".to_owned(),
            states: vec!["draft".to_owned(), "sent".to_owned()],
            terminal_states: vec!["sent".to_owned()],
            transitions: vec![LifecycleTransition {
                from: "draft".to_owned(),
                to: "sent".to_owned(),
                trigger: "send".to_owned(),
                allowed_roles: Vec::new(),
                rule_codes: Vec::new(),
                side_effects: Vec::new(),
            }],
        });

        let s_simple = make_surface(
            "surf_01j9rtc0000000000000000001",
            "Order List",
            "orders",
            vec![o1.id.clone()],
        );
        let s_lifecycle = make_surface(
            "surf_01j9rtc0000000000000000002",
            "Quote Detail",
            "quotes",
            vec![o2.id.clone()],
        );
        let s_cross = make_surface(
            "surf_01j9rtc0000000000000000003",
            "Billing Bridge",
            "billing",
            vec![o1.id.clone()],
        );

        let mut snap = empty_snapshot();
        snap.objects.insert(o1.id.clone(), o1);
        snap.objects.insert(o2.id.clone(), o2);
        snap.surfaces.insert(s_simple.id.clone(), s_simple.clone());
        snap.surfaces
            .insert(s_lifecycle.id.clone(), s_lifecycle.clone());
        snap.surfaces.insert(s_cross.id.clone(), s_cross.clone());
        let graph = ProductGraph::from_snapshot(snap.clone());

        assert_eq!(
            classify_page_task_tier(&s_simple, &graph),
            TaskTier::Tier1Scoped
        );
        assert_eq!(
            classify_page_task_tier(&s_lifecycle, &graph),
            TaskTier::Tier2MultiLayer
        );

        // Adding a cross-zone rule escalates s_simple to Tier3Architecture.
        snap.rules.insert(
            "rm_01j9rtc0000000000000000001"
                .parse::<RuleId>()
                .expect("rule id"),
            BusinessRule {
                id: "rm_01j9rtc0000000000000000001"
                    .parse::<RuleId>()
                    .expect("rule id"),
                code: "RM-099".to_owned(),
                title: "Cross-zone rule".to_owned(),
                statement: "Sync order with billing".to_owned(),
                severity: RuleSeverity::Must,
                object_id: None,
                surface_ids: vec![s_simple.id.clone(), s_cross.id.clone()],
                created_at: ts(),
                updated_at: ts(),
                rev_hash: "00000000".parse::<RevHash>().expect("hash"),
                validated_refs: BTreeMap::new(),
            },
        );
        let graph_with_rule = ProductGraph::from_snapshot(snap.clone());
        assert_eq!(
            classify_page_task_tier(&s_simple, &graph_with_rule),
            TaskTier::Tier3Architecture
        );

        // Adding a cross-zone active ADR validated on both surfaces escalates s_lifecycle to Tier3Architecture.
        let dec_id = "dec_01j9rtc0000000000000000001"
            .parse::<DecisionId>()
            .expect("dec id");
        let dec_rev = "00000000".parse::<RevHash>().expect("hash");
        snap.decisions.insert(
            dec_id.clone(),
            Decision {
                id: dec_id.clone(),
                code: "DEC-001".to_owned(),
                title: "Unified billing".to_owned(),
                status: DecisionStatus::Active,
                statement: "Quotes tie directly into billing.".to_owned(),
                rationale: String::new(),
                alternatives_rejected: Vec::new(),
                superseded_by: None,
                depends_on: Vec::new(),
                origin: "human".to_owned(),
                reviewed_by: None,
                created_at: ts(),
                updated_at: ts(),
                rev_hash: dec_rev.clone(),
                validated_refs: BTreeMap::new(),
            },
        );
        let mut s_life_adr = s_lifecycle.clone();
        s_life_adr
            .validated_refs
            .insert(EntityId::from(dec_id.clone()), dec_rev.clone());
        let mut s_cross_adr = s_cross.clone();
        s_cross_adr
            .validated_refs
            .insert(EntityId::from(dec_id), dec_rev);
        snap.surfaces
            .insert(s_life_adr.id.clone(), s_life_adr.clone());
        snap.surfaces.insert(s_cross_adr.id.clone(), s_cross_adr);
        let graph_with_adr = ProductGraph::from_snapshot(snap);
        assert_eq!(
            classify_page_task_tier(&s_life_adr, &graph_with_adr),
            TaskTier::Tier3Architecture
        );

        // Feature tier helper.
        assert_eq!(
            classify_feature_task_tier(&[&s_simple], 0),
            TaskTier::Tier1Scoped
        );
        assert_eq!(
            classify_feature_task_tier(&[&s_simple, &s_lifecycle, &s_cross], 1),
            TaskTier::Tier2MultiLayer
        );
        assert_eq!(
            classify_feature_task_tier(&[&s_simple, &s_lifecycle], 3),
            TaskTier::Tier3Architecture
        );

        // Outgoing cross-zone edge check avoids dead imports.
        let mut s_edges = s_simple;
        s_edges.edges.push(SurfaceEdge {
            target_id: s_cross.id,
            trigger: None,
            kind: EdgeKind::Navigation,
            from_state: None,
            to_state: None,
            preserves_context: None,
        });
        assert_eq!(s_edges.edges.len(), 1);
    }

    #[test]
    fn evaluate_ratchet_detects_regressions_and_repo_warnings() {
        let mut base_snap = empty_snapshot();
        let mut base_obj = make_object(
            "obj_01j9rtc0000000000000000010",
            "Invoice",
            "invoices",
            Some(true),
        );
        base_obj.endpoint_audits.push(ApiEndpointAudit {
            method: "POST".to_owned(),
            path: "/api/invoices".to_owned(),
            source_file: "app/api/invoices/route.ts".to_owned(),
            auth_guard: Some("requireSession".to_owned()),
            uses_admin_client: false,
            is_public_webhook: false,
        });
        base_snap.objects.insert(base_obj.id.clone(), base_obj);
        let base_graph = ProductGraph::from_snapshot(base_snap);

        let mut head_snap = empty_snapshot();
        let mut head_obj = make_object(
            "obj_01j9rtc0000000000000000010",
            "Invoice",
            "invoices",
            Some(false),
        );
        head_obj.endpoint_audits.push(ApiEndpointAudit {
            method: "POST".to_owned(),
            path: "/api/invoices".to_owned(),
            source_file: "app/api/invoices/route.ts".to_owned(),
            auth_guard: None,
            uses_admin_client: false,
            is_public_webhook: false,
        });
        head_snap.objects.insert(head_obj.id.clone(), head_obj);
        let head_graph = ProductGraph::from_snapshot(head_snap);

        // Create temp repo with permissive RLS migration and skipped Playwright spec.
        let temp = TempDir::new().expect("tempdir");
        fs::create_dir_all(temp.path().join("supabase/migrations")).expect("mkdir migrations");
        fs::write(
            temp.path().join("supabase/migrations/001_bad.sql"),
            "CREATE POLICY open_write ON public.invoices\n  FOR ALL\n  USING (true);\n",
        )
        .expect("write sql");
        fs::create_dir_all(temp.path().join("e2e")).expect("mkdir e2e");
        fs::write(
            temp.path().join("e2e/invoices.spec.ts"),
            "// test.skip('commented')\ntest.skip('flaky invoice flow', async () => {});\n",
        )
        .expect("write spec");

        let report = evaluate_ratchet("origin/main", &base_graph, &head_graph, Some(temp.path()));
        assert!(!report.passed);
        assert!(report.current_score < report.base_score);

        let kinds: BTreeSet<&str> = report.violations.iter().map(|v| v.kind.as_str()).collect();
        assert!(kinds.contains("score_regression"));
        assert!(kinds.contains("rls_weakened"));
        assert!(kinds.contains("api_guard_removed"));
        assert!(kinds.contains("permissive_rls_policy"));
        assert!(kinds.contains("skipped_e2e_test"));

        // Verify skipped_e2e_test only fires once (commented line ignored).
        assert_eq!(
            report
                .violations
                .iter()
                .filter(|v| v.kind == "skipped_e2e_test")
                .count(),
            1
        );
        assert!(report.markdown.contains("FAIL"));
    }

    #[test]
    fn verify_contract_detects_up_to_date_and_drift() {
        let md = "# Contrat\n\n## 1. Architecture\n- header\n\n## 2. RLS\n- ok\n";
        let hash = compute_contract_hash(md);

        let ok = verify_contract("quotes", &hash, &hash, md);
        assert!(ok.up_to_date);
        assert!(ok.delta_markdown.contains("UP TO DATE"));

        let stale = verify_contract("quotes", "0000000000000000", &hash, md);
        assert!(!stale.up_to_date);
        assert!(stale.delta_markdown.contains("OUTDATED"));
        assert!(stale.delta_markdown.contains("## 1. Architecture"));
    }

    #[test]
    fn ratchet_flags_direct_routeloom_edits_outside_staged_proposals() {
        let temp = tempfile::TempDir::new().expect("temp dir");
        let root = temp.path();

        let run_git = |args: &[&str]| {
            let status = std::process::Command::new("git")
                .args(args)
                .current_dir(root)
                .env("GIT_AUTHOR_NAME", "test")
                .env("GIT_AUTHOR_EMAIL", "test@example.com")
                .env("GIT_COMMITTER_NAME", "test")
                .env("GIT_COMMITTER_EMAIL", "test@example.com")
                .status()
                .expect("git command");
            assert!(status.success(), "git {args:?} failed");
        };

        fs::create_dir_all(root.join(".routeloom/decisions")).expect("dec dir");
        fs::create_dir_all(root.join(".routeloom/staged-proposals")).expect("staged dir");
        fs::write(root.join(".routeloom/decisions/dec.toml"), "v = 1\n").expect("write dec");
        fs::write(
            root.join(".routeloom/staged-proposals/prop.toml"),
            "p = 1\n",
        )
        .expect("write prop");

        run_git(&["init", "-q"]);
        run_git(&["add", "."]);
        run_git(&["commit", "-q", "-m", "init"]);

        // Modify both canonical and staged proposal files.
        fs::write(root.join(".routeloom/decisions/dec.toml"), "v = 2\n").expect("edit dec");
        fs::write(
            root.join(".routeloom/staged-proposals/prop.toml"),
            "p = 2\n",
        )
        .expect("edit prop");

        let mut violations = Vec::new();
        scan_unauthorized_routeloom_edits(root, "HEAD", &mut violations);
        let direct: Vec<_> = violations
            .iter()
            .filter(|v| v.kind == "direct_routeloom_edit")
            .collect();
        assert_eq!(direct.len(), 1);
        assert_eq!(
            direct[0].file.as_deref(),
            Some(".routeloom/decisions/dec.toml")
        );
        assert!(violations
            .iter()
            .any(|v| v.kind == "missing_routeloom_codeowners"));

        // Adding CODEOWNERS silences missing_routeloom_codeowners while keeping direct_routeloom_edit.
        fs::create_dir_all(root.join(".github")).expect("gh dir");
        fs::write(root.join(".github/CODEOWNERS"), ".routeloom/ @owners\n").expect("codeowners");
        let mut violations2 = Vec::new();
        scan_unauthorized_routeloom_edits(root, "HEAD", &mut violations2);
        assert!(!violations2
            .iter()
            .any(|v| v.kind == "missing_routeloom_codeowners"));
        assert!(violations2
            .iter()
            .any(|v| v.kind == "direct_routeloom_edit"));
    }
}
