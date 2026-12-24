//! Universal SARIF 2.1.0 & specialized JSON audit ingestor (Lighthouse, Knip, `axe-core`)
//! with deterministic cross-layer graph correlation onto Surfaces, `DomainObject`s, and Zones.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use routeloom_model::{
    DiagnosticSeverity, ExternalAuditFinding, ExternalAuditFormat, ObjectId, SurfaceId,
    SurfaceStatus,
};
use serde_json::Value;

use crate::graph::ProductGraph;

type SarifRuleMeta = (Option<String>, Option<String>, Vec<String>);

/// Maximum number of deduplicated external findings retained per report.
pub const MAX_EXTERNAL_FINDINGS: usize = 300;

/// Maximum number of findings reserved per tool during priority truncation.
pub const PER_TOOL_RESERVE_LIMIT: usize = 40;

/// Returns `true` when `file_path` points inside ephemeral or generated directories
/// (`.routeloom/local/`, `supabase/.temp/`, build caches, `node_modules/`, `target/`).
#[must_use]
pub fn is_ephemeral_routeloom_path(file_path: &str) -> bool {
    const IGNORED_SEGMENTS: &[&str] = &[
        ".routeloom/local/",
        "supabase/.temp/",
        ".next/",
        ".nuxt/",
        ".svelte-kit/",
        ".vercel/",
        "node_modules/",
        "dist/",
        "build/",
        "target/",
        "coverage/",
    ];
    let norm = file_path.replace('\\', "/");
    let trimmed = norm.strip_prefix("./").unwrap_or(&norm);
    IGNORED_SEGMENTS
        .iter()
        .any(|seg| trimmed.starts_with(seg) || trimmed.contains(&format!("/{seg}")))
}

fn is_test_source_path(file_path: &str) -> bool {
    let low = file_path.replace('\\', "/").to_ascii_lowercase();
    let file_name = low.rsplit('/').next().unwrap_or(&low);
    low.contains("/__tests__/")
        || low.starts_with("__tests__/")
        || file_name.contains(".test.")
        || file_name.contains(".spec.")
}

/// Applies security-first, fair per-tool prioritization and caps findings at `limit`.
///
/// Filters out ephemeral `.routeloom/local/` files, reserves up to [`PER_TOOL_RESERVE_LIMIT`]
/// top-priority items per distinct tool so noisy linters never evict security findings, then
/// fills remaining slots globally in priority order.
#[must_use]
pub fn prioritize_and_cap_findings(
    findings: Vec<ExternalAuditFinding>,
    limit: usize,
) -> Vec<ExternalAuditFinding> {
    let mut filtered: Vec<ExternalAuditFinding> = findings
        .into_iter()
        .filter(|f| {
            f.file_path
                .as_deref()
                .is_none_or(|fp| !is_ephemeral_routeloom_path(fp))
        })
        .collect();

    let priority_cmp = |a: &ExternalAuditFinding, b: &ExternalAuditFinding| {
        severity_rank(a.severity)
            .cmp(&severity_rank(b.severity))
            .then_with(|| (a.axis != "security").cmp(&(b.axis != "security")))
            .then_with(|| {
                let a_unlinked = a.surface_ids.is_empty() && a.object_ids.is_empty();
                let b_unlinked = b.surface_ids.is_empty() && b.object_ids.is_empty();
                a_unlinked.cmp(&b_unlinked)
            })
            .then_with(|| a.tool.cmp(&b.tool))
            .then_with(|| a.file_path.cmp(&b.file_path))
            .then_with(|| a.url.cmp(&b.url))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
    };

    filtered.sort_by(priority_cmp);

    let mut per_tool_count: BTreeMap<String, usize> = BTreeMap::new();
    let mut reserved = Vec::with_capacity(filtered.len().min(limit));
    let mut overflow = Vec::new();

    for item in filtered {
        let count = per_tool_count.entry(item.tool.clone()).or_insert(0);
        if *count < PER_TOOL_RESERVE_LIMIT && reserved.len() < limit {
            *count += 1;
            reserved.push(item);
        } else {
            overflow.push(item);
        }
    }

    for item in overflow {
        if reserved.len() >= limit {
            break;
        }
        reserved.push(item);
    }

    reserved.sort_by(priority_cmp);
    reserved
}

/// Computes a deterministic 16-hex-char BLAKE3 identifier for an external finding.
#[must_use]
pub fn deterministic_external_finding_id(
    tool: &str,
    rule_id: &str,
    file_path: Option<&str>,
    url: Option<&str>,
    line: Option<usize>,
    message: &str,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(tool.trim().to_ascii_lowercase().as_bytes());
    hasher.update(b"\0");
    hasher.update(rule_id.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(file_path.unwrap_or("").trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(url.unwrap_or("").trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(line.unwrap_or(0).to_string().as_bytes());
    hasher.update(b"\0");
    hasher.update(message.trim().as_bytes());
    let hex = hasher.finalize().to_hex();
    format!("ef_{}", &hex.as_str()[..16])
}

/// Parses an external audit payload in the requested [`ExternalAuditFormat`].
pub fn parse_external_audit(
    format: ExternalAuditFormat,
    raw_json: &str,
    tool_override: Option<&str>,
    url_override: Option<&str>,
) -> Result<Vec<ExternalAuditFinding>, String> {
    match format {
        ExternalAuditFormat::Sarif => parse_sarif(raw_json, tool_override),
        ExternalAuditFormat::Lighthouse => parse_lighthouse_json(raw_json),
        ExternalAuditFormat::Knip => parse_knip_json(raw_json),
        ExternalAuditFormat::AxeCore => parse_axe_json(raw_json, url_override),
    }
}

/// Parses a SARIF 2.1.0 JSON report (Semgrep, Gitleaks, OSV-Scanner, Trivy, Oxlint, Biome,
/// `ESLint`, Squawk, `CodeQL`, etc.).
#[allow(clippy::too_many_lines)]
pub fn parse_sarif(
    raw_json: &str,
    tool_override: Option<&str>,
) -> Result<Vec<ExternalAuditFinding>, String> {
    let doc: Value =
        serde_json::from_str(raw_json).map_err(|err| format!("invalid SARIF JSON: {err}"))?;
    let runs = doc
        .get("runs")
        .and_then(Value::as_array)
        .ok_or_else(|| "SARIF JSON missing `runs` array".to_owned())?;

    let mut findings = Vec::new();
    for run in runs {
        let driver = run
            .get("tool")
            .and_then(|t| t.get("driver"))
            .unwrap_or(&Value::Null);
        let raw_tool = tool_override
            .filter(|s| !s.trim().is_empty())
            .or_else(|| driver.get("name").and_then(Value::as_str))
            .unwrap_or("sarif");
        let tool = normalize_tool_name(raw_tool);

        let mut rule_meta: BTreeMap<String, SarifRuleMeta> = BTreeMap::new();
        if let Some(rules) = driver.get("rules").and_then(Value::as_array) {
            for rule in rules {
                let Some(id) = rule.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let help_uri = rule
                    .get("helpUri")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let default_level = rule
                    .get("defaultConfiguration")
                    .and_then(|c| c.get("level"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let tags = rule
                    .get("properties")
                    .and_then(|p| p.get("tags"))
                    .and_then(Value::as_array)
                    .map_or_default(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_ascii_lowercase)
                            .collect()
                    });
                rule_meta.insert(id.to_owned(), (help_uri, default_level, tags));
            }
        }

        let Some(results) = run.get("results").and_then(Value::as_array) else {
            continue;
        };
        for result in results {
            let rule_id = result
                .get("ruleId")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let meta = rule_meta.get(&rule_id);
            let level_str = result
                .get("level")
                .and_then(Value::as_str)
                .or_else(|| meta.and_then(|m| m.1.as_deref()))
                .unwrap_or("warning");
            let mut severity = map_sarif_level(level_str);
            let message = result
                .get("message")
                .and_then(|m| {
                    m.get("text")
                        .and_then(Value::as_str)
                        .or_else(|| m.get("markdown").and_then(Value::as_str))
                })
                .unwrap_or(&rule_id)
                .trim()
                .to_owned();

            let location = result
                .get("locations")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|l| l.get("physicalLocation"));
            let file_path = location
                .and_then(|pl| pl.get("artifactLocation"))
                .and_then(|al| al.get("uri"))
                .and_then(Value::as_str)
                .map(normalize_relative_path)
                .filter(|s| !s.is_empty());
            if severity == DiagnosticSeverity::Warning
                && matches!(tool.as_str(), "oxlint" | "eslint" | "biome")
                && file_path.as_deref().is_some_and(is_test_source_path)
            {
                severity = DiagnosticSeverity::Info;
            }
            let line = location
                .and_then(|pl| pl.get("region"))
                .and_then(|r| r.get("startLine"))
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok());
            let help_url = result
                .get("helpUri")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| meta.and_then(|m| m.0.clone()));
            let tags = meta.map_or(&[][..], |m| m.2.as_slice());
            let axis = classify_axis(&tool, &rule_id, tags).to_owned();
            let id = deterministic_external_finding_id(
                &tool,
                &rule_id,
                file_path.as_deref(),
                None,
                line,
                &message,
            );

            findings.push(ExternalAuditFinding {
                id,
                tool: tool.clone(),
                format: ExternalAuditFormat::Sarif,
                rule_id,
                axis,
                severity,
                message,
                file_path,
                line,
                url: None,
                help_url,
                surface_ids: Vec::new(),
                object_ids: Vec::new(),
                zones: Vec::new(),
            });
        }
    }

    Ok(findings)
}

/// Parses a Lighthouse JSON report (`--output=json`).
#[allow(clippy::too_many_lines)]
pub fn parse_lighthouse_json(raw_json: &str) -> Result<Vec<ExternalAuditFinding>, String> {
    let doc: Value =
        serde_json::from_str(raw_json).map_err(|err| format!("invalid Lighthouse JSON: {err}"))?;
    let url = doc
        .get("finalDisplayedUrl")
        .or_else(|| doc.get("finalUrl"))
        .or_else(|| doc.get("requestedUrl"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    let key_audits: &[(&str, &str)] = &[
        ("largest-contentful-paint", "ergonomics"),
        ("cumulative-layout-shift", "ergonomics"),
        ("total-blocking-time", "ergonomics"),
        ("first-contentful-paint", "ergonomics"),
        ("color-contrast", "design"),
        ("button-name", "design"),
        ("label", "design"),
        ("document-title", "design"),
        ("meta-viewport", "ergonomics"),
        ("tap-targets", "ergonomics"),
        ("image-alt", "design"),
    ];

    let mut findings = Vec::new();
    let audits = doc.get("audits").and_then(Value::as_object);

    if let Some(audits_map) = audits {
        for &(audit_id, axis) in key_audits {
            let Some(audit) = audits_map.get(audit_id) else {
                continue;
            };
            let Some(score) = audit.get("score").and_then(Value::as_f64) else {
                continue;
            };
            if score >= 0.9 {
                continue;
            }
            let severity = if score < 0.5 {
                DiagnosticSeverity::Error
            } else {
                DiagnosticSeverity::Warning
            };
            let title = audit
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or(audit_id);
            let display_val = audit
                .get("displayValue")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty());
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let pct = (score * 100.0).round().clamp(0.0, 100.0) as u8;
            let message = display_val.map_or_else(
                || format!("{title} (score {pct}/100)"),
                |dv| format!("{title} — {dv} (score {pct}/100)"),
            );
            let id = deterministic_external_finding_id(
                "lighthouse",
                audit_id,
                None,
                url.as_deref(),
                None,
                &message,
            );
            findings.push(ExternalAuditFinding {
                id,
                tool: "lighthouse".to_owned(),
                format: ExternalAuditFormat::Lighthouse,
                rule_id: audit_id.to_owned(),
                axis: axis.to_owned(),
                severity,
                message,
                file_path: None,
                line: None,
                url: url.clone(),
                help_url: None,
                surface_ids: Vec::new(),
                object_ids: Vec::new(),
                zones: Vec::new(),
            });
        }
    }

    if let Some(categories) = doc.get("categories").and_then(Value::as_object) {
        for (cat_key, axis) in [
            ("performance", "ergonomics"),
            ("accessibility", "design"),
            ("best-practices", "security"),
            ("seo", "truth"),
        ] {
            let Some(score) = categories
                .get(cat_key)
                .and_then(|c| c.get("score"))
                .and_then(Value::as_f64)
            else {
                continue;
            };
            if score >= 0.85 {
                continue;
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let pct = (score * 100.0).round().clamp(0.0, 100.0) as u8;
            let severity = if score < 0.6 {
                DiagnosticSeverity::Error
            } else {
                DiagnosticSeverity::Warning
            };
            let title = categories
                .get(cat_key)
                .and_then(|c| c.get("title"))
                .and_then(Value::as_str)
                .unwrap_or(cat_key);
            let rule_id = format!("category:{cat_key}");
            let message = format!("Catégorie Lighthouse {title} : {pct}/100.");
            let id = deterministic_external_finding_id(
                "lighthouse",
                &rule_id,
                None,
                url.as_deref(),
                None,
                &message,
            );
            findings.push(ExternalAuditFinding {
                id,
                tool: "lighthouse".to_owned(),
                format: ExternalAuditFormat::Lighthouse,
                rule_id,
                axis: axis.to_owned(),
                severity,
                message,
                file_path: None,
                line: None,
                url: url.clone(),
                help_url: None,
                surface_ids: Vec::new(),
                object_ids: Vec::new(),
                zones: Vec::new(),
            });
        }
    }

    Ok(findings)
}

/// Parses a Knip `--reporter json` report for unused files, exports, types, and dependencies.
#[allow(clippy::too_many_lines)]
pub fn parse_knip_json(raw_json: &str) -> Result<Vec<ExternalAuditFinding>, String> {
    let doc: Value =
        serde_json::from_str(raw_json).map_err(|err| format!("invalid Knip JSON: {err}"))?;
    let mut findings = Vec::new();

    if let Some(files) = doc.get("files").and_then(Value::as_array) {
        for f in files.iter().filter_map(Value::as_str) {
            let norm = normalize_relative_path(f);
            if norm.is_empty() || is_test_source_path(&norm) {
                continue;
            }
            let message = format!("Fichier potentiellement inutilisé : `{norm}`.");
            let id = deterministic_external_finding_id(
                "knip",
                "unused-file",
                Some(&norm),
                None,
                None,
                &message,
            );
            findings.push(ExternalAuditFinding {
                id,
                tool: "knip".to_owned(),
                format: ExternalAuditFormat::Knip,
                rule_id: "unused-file".to_owned(),
                axis: "ergonomics".to_owned(),
                severity: DiagnosticSeverity::Info,
                message,
                file_path: Some(norm),
                line: None,
                url: None,
                help_url: None,
                surface_ids: Vec::new(),
                object_ids: Vec::new(),
                zones: Vec::new(),
            });
        }
    }

    if let Some(issues) = doc.get("issues").and_then(Value::as_array) {
        for issue in issues {
            let file_path = issue
                .get("file")
                .and_then(Value::as_str)
                .map(normalize_relative_path)
                .filter(|s| !s.is_empty());

            for (field, rule_id, label) in [
                ("dependencies", "unused-dependency", "Dépendance inutilisée"),
                (
                    "devDependencies",
                    "unused-dev-dependency",
                    "DevDependency inutilisée",
                ),
                ("unlisted", "unlisted-dependency", "Dépendance non listée"),
                ("exports", "unused-export", "Export inutilisé"),
                ("types", "unused-type", "Type inutilisé"),
                ("files", "unused-file", "Fichier potentiellement inutilisé"),
            ] {
                let Some(arr) = issue.get(field).and_then(Value::as_array) else {
                    continue;
                };
                for item in arr {
                    let name = item
                        .get("name")
                        .and_then(Value::as_str)
                        .or_else(|| item.as_str())
                        .unwrap_or("unknown");
                    if field == "files"
                        && (is_test_source_path(name)
                            || file_path.as_deref().is_some_and(is_test_source_path))
                    {
                        continue;
                    }
                    let line = item
                        .get("line")
                        .and_then(Value::as_u64)
                        .and_then(|n| usize::try_from(n).ok());
                    let severity = if field == "unlisted" {
                        DiagnosticSeverity::Warning
                    } else {
                        DiagnosticSeverity::Info
                    };
                    let message = format!("{label} : `{name}`.");
                    let id = deterministic_external_finding_id(
                        "knip",
                        rule_id,
                        file_path.as_deref(),
                        None,
                        line,
                        &message,
                    );
                    findings.push(ExternalAuditFinding {
                        id,
                        tool: "knip".to_owned(),
                        format: ExternalAuditFormat::Knip,
                        rule_id: rule_id.to_owned(),
                        axis: "ergonomics".to_owned(),
                        severity,
                        message,
                        file_path: file_path.clone(),
                        line,
                        url: None,
                        help_url: None,
                        surface_ids: Vec::new(),
                        object_ids: Vec::new(),
                        zones: Vec::new(),
                    });
                }
            }
        }
    }

    Ok(findings)
}

/// Parses an `axe-core` JSON result (`violations[]`).
pub fn parse_axe_json(
    raw_json: &str,
    url_override: Option<&str>,
) -> Result<Vec<ExternalAuditFinding>, String> {
    let doc: Value =
        serde_json::from_str(raw_json).map_err(|err| format!("invalid axe-core JSON: {err}"))?;
    let url = url_override
        .filter(|s| !s.trim().is_empty())
        .or_else(|| doc.get("url").and_then(Value::as_str))
        .map(str::to_owned);
    let violations = doc
        .get("violations")
        .and_then(Value::as_array)
        .ok_or_else(|| "axe-core JSON missing `violations` array".to_owned())?;

    let mut findings = Vec::new();
    for v in violations {
        let rule_id = v
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("axe-violation")
            .to_owned();
        let impact = v
            .get("impact")
            .and_then(Value::as_str)
            .unwrap_or("moderate");
        let severity = match impact.to_ascii_lowercase().as_str() {
            "critical" | "serious" => DiagnosticSeverity::Error,
            "moderate" => DiagnosticSeverity::Warning,
            _ => DiagnosticSeverity::Info,
        };
        let help = v
            .get("help")
            .or_else(|| v.get("description"))
            .and_then(Value::as_str)
            .unwrap_or(&rule_id);
        let nodes_count = v.get("nodes").and_then(Value::as_array).map_or(0, Vec::len);
        let first_target = v
            .get("nodes")
            .and_then(Value::as_array)
            .and_then(|nodes| nodes.first())
            .and_then(|n| n.get("target"))
            .and_then(Value::as_array)
            .and_then(|t| t.first())
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let message = match (nodes_count > 0, first_target) {
            (true, Some(sel)) => format!("{help} ({impact}, {nodes_count} nœud(s), cible `{sel}`)"),
            (true, None) => format!("{help} ({impact}, {nodes_count} nœud(s))"),
            (false, _) => format!("{help} ({impact})"),
        };
        let help_url = v.get("helpUrl").and_then(Value::as_str).map(str::to_owned);
        let id = deterministic_external_finding_id(
            "axe-core",
            &rule_id,
            None,
            url.as_deref(),
            None,
            &message,
        );
        findings.push(ExternalAuditFinding {
            id,
            tool: "axe-core".to_owned(),
            format: ExternalAuditFormat::AxeCore,
            rule_id,
            axis: "design".to_owned(),
            severity,
            message,
            file_path: None,
            line: None,
            url: url.clone(),
            help_url,
            surface_ids: Vec::new(),
            object_ids: Vec::new(),
            zones: Vec::new(),
        });
    }

    Ok(findings)
}

/// Projects normalized external findings onto the current [`ProductGraph`] (`Surface`,
/// `DomainObject`, and `zone` references), deduplicates by ID, and caps at
/// [`MAX_EXTERNAL_FINDINGS`].
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn correlate_external_findings(
    graph: &ProductGraph,
    repo_root: Option<&Path>,
    findings: Vec<ExternalAuditFinding>,
) -> Vec<ExternalAuditFinding> {
    let norm_root = repo_root.map(|p| {
        p.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_owned()
    });

    // Pre-index surfaces by file, directory, and route pattern.
    let mut surfaces_by_file: BTreeMap<String, Vec<SurfaceId>> = BTreeMap::new();
    let mut surfaces_by_dir: BTreeMap<String, Vec<SurfaceId>> = BTreeMap::new();
    let mut route_patterns: Vec<(String, SurfaceId)> = Vec::new();
    let mut surface_zones: BTreeMap<SurfaceId, String> = BTreeMap::new();
    let mut surfaces_by_object: BTreeMap<ObjectId, Vec<SurfaceId>> = BTreeMap::new();

    for surface in graph.surfaces().values() {
        if surface.status == SurfaceStatus::Deprecated {
            continue;
        }
        if let Some(zone) = surface
            .zone
            .as_deref()
            .map(str::trim)
            .filter(|z| !z.is_empty())
        {
            surface_zones.insert(surface.id.clone(), zone.to_owned());
        }
        if let Some(binding) = &surface.code_binding {
            route_patterns.push((
                normalize_url_path(&binding.route_pattern),
                surface.id.clone(),
            ));
            let norm = normalize_relative_path(binding.entry_file.as_str());
            surfaces_by_file
                .entry(norm.clone())
                .or_default()
                .push(surface.id.clone());
            if let Some((dir, _)) = norm.rsplit_once('/') {
                if dir.len() > 3 {
                    surfaces_by_dir
                        .entry(dir.to_owned())
                        .or_default()
                        .push(surface.id.clone());
                }
            }
        }
        for oid in &surface.object_refs {
            surfaces_by_object
                .entry(oid.clone())
                .or_default()
                .push(surface.id.clone());
        }
    }

    // Pre-index domain objects by endpoint audit source files and table name.
    let mut objects_by_file: BTreeMap<String, Vec<ObjectId>> = BTreeMap::new();
    let mut objects_by_table: Vec<(String, ObjectId)> = Vec::new();
    for obj in graph.objects().values() {
        for ep in &obj.endpoint_audits {
            objects_by_file
                .entry(normalize_relative_path(&ep.source_file))
                .or_default()
                .push(obj.id.clone());
        }
        if let Some(table) = obj
            .table_name
            .as_deref()
            .map(str::trim)
            .filter(|t| t.len() >= 3)
        {
            objects_by_table.push((table.to_ascii_lowercase(), obj.id.clone()));
        }
    }

    let mut dedup: BTreeMap<String, ExternalAuditFinding> = BTreeMap::new();
    for mut finding in findings {
        if let Some(fp) = &finding.file_path {
            let norm = strip_repo_root(&normalize_relative_path(fp), norm_root.as_deref());
            if is_ephemeral_routeloom_path(&norm) {
                continue;
            }
            finding.file_path = Some(norm);
        }

        let has_locator = finding.file_path.is_some() || finding.url.is_some();
        let mut matched_surfaces: BTreeSet<SurfaceId> = if has_locator {
            BTreeSet::new()
        } else {
            finding.surface_ids.iter().cloned().collect()
        };
        let mut direct_objects: BTreeSet<ObjectId> = BTreeSet::new();
        let mut matched_objects: BTreeSet<ObjectId> = if has_locator {
            BTreeSet::new()
        } else {
            finding.object_ids.iter().cloned().collect()
        };

        if let Some(fp) = finding.file_path.as_deref() {
            if let Some(sids) = surfaces_by_file.get(fp) {
                matched_surfaces.extend(sids.iter().cloned());
            } else {
                // Match only the most specific (longest) route folder prefixing `fp`.
                let mut best_len = 0_usize;
                let mut best_sids: Vec<&SurfaceId> = Vec::new();
                for (dir, sids) in &surfaces_by_dir {
                    if fp.starts_with(&format!("{dir}/")) {
                        if dir.len() > best_len {
                            best_len = dir.len();
                            best_sids.clear();
                            best_sids.extend(sids.iter());
                        } else if dir.len() == best_len {
                            best_sids.extend(sids.iter());
                        }
                    }
                }
                matched_surfaces.extend(best_sids.into_iter().cloned());
            }
            if let Some(oids) = objects_by_file.get(fp) {
                direct_objects.extend(oids.iter().cloned());
            }
            // SQL migration filename heuristic matching known table names.
            if fp.to_ascii_lowercase().ends_with(".sql") {
                let fp_low = fp.to_ascii_lowercase();
                for (table, oid) in &objects_by_table {
                    if fp_low.contains(table) {
                        direct_objects.insert(oid.clone());
                    }
                }
            }
        }

        if let Some(url) = finding.url.as_deref() {
            let path = extract_url_path(url);
            let norm_path = normalize_url_path(&path);
            for (pattern, sid) in &route_patterns {
                if route_matches_pattern(&norm_path, pattern) {
                    matched_surfaces.insert(sid.clone());
                }
            }
        }

        // Only expand `object -> surfaces` from directly matched objects (API/SQL),
        // never from objects merely inherited via `surface.object_refs` (guarantees idempotency).
        matched_objects.extend(direct_objects.iter().cloned());
        for oid in &direct_objects {
            if let Some(sids) = surfaces_by_object.get(oid) {
                matched_surfaces.extend(sids.iter().cloned());
            }
        }
        for sid in &matched_surfaces {
            if let Some(surface) = graph.surface(sid) {
                matched_objects.extend(surface.object_refs.iter().cloned());
            }
        }

        let mut matched_zones: BTreeSet<String> = if has_locator {
            BTreeSet::new()
        } else {
            finding.zones.iter().cloned().collect()
        };
        for sid in &matched_surfaces {
            if let Some(zone) = surface_zones.get(sid) {
                matched_zones.insert(zone.clone());
            }
        }

        finding.surface_ids = matched_surfaces.into_iter().collect();
        finding.object_ids = matched_objects.into_iter().collect();
        finding.zones = matched_zones.into_iter().collect();

        if let Some(existing) = dedup.get_mut(&finding.id) {
            let s_set: BTreeSet<_> = existing
                .surface_ids
                .iter()
                .cloned()
                .chain(finding.surface_ids)
                .collect();
            let o_set: BTreeSet<_> = existing
                .object_ids
                .iter()
                .cloned()
                .chain(finding.object_ids)
                .collect();
            let z_set: BTreeSet<_> = existing
                .zones
                .iter()
                .cloned()
                .chain(finding.zones)
                .collect();
            existing.surface_ids = s_set.into_iter().collect();
            existing.object_ids = o_set.into_iter().collect();
            existing.zones = z_set.into_iter().collect();
        } else {
            dedup.insert(finding.id.clone(), finding);
        }
    }

    let out: Vec<ExternalAuditFinding> = dedup.into_values().collect();
    prioritize_and_cap_findings(out, MAX_EXTERNAL_FINDINGS)
}

/// Appends correlated external audit findings for `surface_id` to a Page Contract Markdown string.
#[must_use]
pub fn append_external_findings_to_markdown(
    mut markdown: String,
    surface_id: &SurfaceId,
    findings: &[ExternalAuditFinding],
) -> String {
    let matched: Vec<_> = findings
        .iter()
        .filter(|f| f.surface_ids.contains(surface_id))
        .take(20)
        .collect();
    if matched.is_empty() {
        return markdown;
    }

    let _ = writeln!(
        markdown,
        "\n## Constats d'outils open source fédérés ({})\n",
        matched.len()
    );
    for f in matched {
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
            markdown,
            "- **[{} / {:?}]** `{}` ({loc}) — {}",
            f.tool, f.severity, f.rule_id, f.message
        );
    }
    markdown
}

fn normalize_tool_name(raw: &str) -> String {
    let low = raw.trim().to_ascii_lowercase();
    if low.contains("semgrep") {
        "semgrep".to_owned()
    } else if low.contains("gitleaks") {
        "gitleaks".to_owned()
    } else if low.contains("osv") {
        "osv-scanner".to_owned()
    } else if low.contains("trivy") {
        "trivy".to_owned()
    } else if low.contains("squawk") {
        "squawk".to_owned()
    } else if low.contains("oxlint") {
        "oxlint".to_owned()
    } else if low.contains("biome") {
        "biome".to_owned()
    } else if low.contains("eslint") {
        "eslint".to_owned()
    } else if low.contains("codeql") {
        "codeql".to_owned()
    } else if low.contains("axe") || low.contains("pa11y") {
        "axe-core".to_owned()
    } else if low.contains("lighthouse") {
        "lighthouse".to_owned()
    } else if low.contains("knip") {
        "knip".to_owned()
    } else {
        low.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .trim_matches('-')
            .to_owned()
    }
}

fn map_sarif_level(level: &str) -> DiagnosticSeverity {
    match level.trim().to_ascii_lowercase().as_str() {
        "error" => DiagnosticSeverity::Error,
        "note" | "none" => DiagnosticSeverity::Info,
        _ => DiagnosticSeverity::Warning,
    }
}

fn classify_axis(tool: &str, rule_id: &str, tags: &[String]) -> &'static str {
    let rule_low = rule_id.to_ascii_lowercase();
    if matches!(
        tool,
        "semgrep" | "gitleaks" | "osv-scanner" | "trivy" | "squawk" | "codeql"
    ) || tags
        .iter()
        .any(|t| t.contains("security") || t.contains("cwe"))
        || rule_low.contains("security")
        || rule_low.contains("secret")
        || rule_low.contains("xss")
        || rule_low.contains("sql-injection")
    {
        "security"
    } else if matches!(tool, "axe-core" | "pa11y")
        || tags
            .iter()
            .any(|t| t.contains("a11y") || t.contains("accessibility") || t.contains("wcag"))
        || rule_low.contains("jsx-a11y")
        || rule_low.contains("a11y")
    {
        "design"
    } else if tool == "lighthouse" {
        if rule_low.contains("a11y") || rule_low.contains("contrast") || rule_low.contains("aria") {
            "design"
        } else {
            "ergonomics"
        }
    } else if matches!(tool, "oxlint" | "eslint" | "biome" | "knip") {
        "ergonomics"
    } else {
        "truth"
    }
}

fn normalize_relative_path(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("file://")
        .unwrap_or(trimmed)
        .replace('\\', "/");
    let stripped = stripped.strip_prefix("./").unwrap_or(&stripped);
    stripped.to_owned()
}

fn strip_repo_root(path: &str, norm_root: Option<&str>) -> String {
    if let Some(root) = norm_root {
        let prefix = format!("{root}/");
        if let Some(rest) = path.strip_prefix(&prefix) {
            return rest.to_owned();
        }
    }
    path.to_owned()
}

fn extract_url_path(raw: &str) -> String {
    let trimmed = raw.trim();
    let after_scheme = trimmed.split_once("://").map_or(trimmed, |(_, rest)| rest);
    let path_start = after_scheme.find('/').unwrap_or(after_scheme.len());
    let path = if trimmed.contains("://") {
        &after_scheme[path_start..]
    } else {
        trimmed
    };
    let path = path.split(['?', '#']).next().unwrap_or(path);
    if path.is_empty() {
        "/".to_owned()
    } else {
        path.to_owned()
    }
}

fn normalize_url_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "/" {
        "/".to_owned()
    } else {
        let with_slash = if trimmed.starts_with('/') {
            trimmed.to_owned()
        } else {
            format!("/{trimmed}")
        };
        with_slash.trim_end_matches('/').to_owned()
    }
}

fn route_matches_pattern(path: &str, pattern: &str) -> bool {
    if path == pattern {
        return true;
    }
    let p_segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let pat_segs: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    if p_segs.len() != pat_segs.len() {
        return false;
    }
    pat_segs.iter().zip(p_segs.iter()).all(|(pat, seg)| {
        *pat == *seg || (pat.starts_with('[') && pat.ends_with(']')) || pat.starts_with(':')
    })
}

const fn severity_rank(sev: DiagnosticSeverity) -> u8 {
    match sev {
        DiagnosticSeverity::Error => 0,
        DiagnosticSeverity::Warning => 1,
        DiagnosticSeverity::Info => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use routeloom_model::{
        BindingConfidence, BindingOrigin, CodeBinding, DomainObject, Fidelity, Manifest,
        ObjectField, ObjectId, RevHash, Surface, SurfaceId, SurfaceKind, SurfaceStates,
        SurfaceStatus,
    };
    use routeloom_store::RepoSnapshot;

    fn sample_graph() -> ProductGraph {
        let now = Utc::now();
        let rev: RevHash = "00000000".parse().expect("rev");
        let obj_id: ObjectId = "obj_01j00000000000000000000001".parse().expect("obj id");
        let surf_id: SurfaceId = "surf_01j00000000000000000000001".parse().expect("surf id");

        let obj = DomainObject {
            id: obj_id.clone(),
            name: "Invoice".to_owned(),
            description: String::new(),
            table_name: Some("invoices".to_owned()),
            rls_enabled: Some(true),
            created_at: now,
            updated_at: now,
            rev_hash: rev.clone(),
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
        };

        let surface = Surface {
            id: surf_id.clone(),
            title: "Factures".to_owned(),
            summary: "Gestion des factures".to_owned(),
            kind: SurfaceKind::Page,
            channel: None,
            fidelity: Fidelity::Intention,
            status: SurfaceStatus::Existing,
            archetype: None,
            zone: Some("billing".to_owned()),
            external_entry: false,
            object_refs: vec![obj_id.clone()],
            direct_object_refs: vec![obj_id.clone()],
            replaces_surface_id: None,
            code_binding: Some(CodeBinding {
                route_pattern: "/factures/[id]".to_owned(),
                entry_file: "apps/web/src/app/(dashboard)/factures/[id]/page.tsx"
                    .parse()
                    .expect("rel path"),
                fingerprint: "abc12345".to_owned(),
                origin: BindingOrigin::ScannerNextjs,
                confidence: BindingConfidence::Exact,
            }),
            states: SurfaceStates::default(),
            edges: Vec::new(),
            signals: Vec::new(),
            dom_probe_findings: Vec::new(),
            wireframe: None,
            validated_refs: BTreeMap::new(),
            created_at: now,
            updated_at: now,
            rev_hash: rev,
        };

        let mut objects = BTreeMap::new();
        objects.insert(obj_id, obj);
        let mut surfaces = BTreeMap::new();
        surfaces.insert(surf_id, surface);

        ProductGraph::from_snapshot(RepoSnapshot {
            manifest: Manifest::new("demo", "demo"),
            decisions: BTreeMap::new(),
            surfaces,
            personas: BTreeMap::new(),
            scenarios: BTreeMap::new(),
            rules: BTreeMap::new(),
            objects,
            design: None,
            proposals: BTreeMap::new(),
            layout: routeloom_model::CanvasLayout::default(),
            tracker_links: routeloom_model::TrackerLinksFile::default(),
            parse_errors: Vec::new(),
        })
    }

    #[test]
    fn parses_sarif_and_correlates_surface_object_and_zone() {
        let sarif = r#"{
            "version": "2.1.0",
            "runs": [{
                "tool": {
                    "driver": {
                        "name": "Semgrep OSS",
                        "rules": [{
                            "id": "ts.security.danger",
                            "helpUri": "https://semgrep.dev/r/ts.security.danger",
                            "properties": { "tags": ["security"] }
                        }]
                    }
                },
                "results": [{
                    "ruleId": "ts.security.danger",
                    "level": "error",
                    "message": { "text": "Potential XSS sink detected" },
                    "locations": [{
                        "physicalLocation": {
                            "artifactLocation": { "uri": "apps/web/src/app/(dashboard)/factures/[id]/components/Header.tsx" },
                            "region": { "startLine": 42 }
                        }
                    }]
                }]
            }]
        }"#;

        let parsed = parse_sarif(sarif, None).expect("parse sarif");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].tool, "semgrep");
        assert_eq!(parsed[0].axis, "security");
        assert_eq!(parsed[0].severity, DiagnosticSeverity::Error);

        let graph = sample_graph();
        let correlated = correlate_external_findings(&graph, None, parsed);
        assert_eq!(correlated.len(), 1);
        assert_eq!(correlated[0].surface_ids.len(), 1);
        assert_eq!(correlated[0].object_ids.len(), 1);
        assert_eq!(correlated[0].zones, vec!["billing"]);
    }

    #[test]
    fn parses_lighthouse_knip_and_axe_and_correlates_dynamic_routes() {
        let lh = r#"{
            "finalDisplayedUrl": "http://127.0.0.1:3000/factures/inv_42",
            "categories": {
                "performance": { "title": "Performance", "score": 0.55 },
                "accessibility": { "title": "Accessibility", "score": 0.95 }
            },
            "audits": {
                "largest-contentful-paint": { "title": "LCP", "score": 0.4, "displayValue": "4.8 s" }
            }
        }"#;
        let lh_findings = parse_lighthouse_json(lh).expect("lh");
        assert_eq!(lh_findings.len(), 2);

        let knip = r#"{
            "files": [
                "apps/web/src/app/(dashboard)/factures/[id]/old.tsx",
                "apps/web/src/app/(dashboard)/factures/[id]/scanner.test.ts"
            ],
            "issues": [{
                "file": "package.json",
                "unused": [],
                "dependencies": [{ "name": "left-pad" }],
                "exports": [],
                "files": [
                    { "name": "apps/web/src/unused-v6.tsx" },
                    { "name": "apps/web/src/helper.spec.ts" }
                ]
            }]
        }"#;
        let knip_findings = parse_knip_json(knip).expect("knip");
        assert_eq!(knip_findings.len(), 3);
        assert!(knip_findings
            .iter()
            .any(|f| f.rule_id == "unused-file" && f.message.contains("unused-v6.tsx")));
        assert!(
            !knip_findings
                .iter()
                .any(|f| f.message.contains("scanner.test.ts")
                    || f.message.contains("helper.spec.ts"))
        );

        let axe = r#"{
            "url": "http://127.0.0.1:3000/factures/inv_99",
            "violations": [{
                "id": "color-contrast",
                "impact": "serious",
                "help": "Elements must meet minimum color contrast ratio thresholds",
                "helpUrl": "https://dequeuniversity.com/rules/axe/4.10/color-contrast",
                "nodes": [{}, {}]
            }]
        }"#;
        let axe_findings = parse_axe_json(axe, None).expect("axe");
        assert_eq!(axe_findings.len(), 1);
        assert_eq!(axe_findings[0].severity, DiagnosticSeverity::Error);

        let graph = sample_graph();
        let all = correlate_external_findings(
            &graph,
            None,
            [lh_findings, knip_findings, axe_findings].concat(),
        );
        let lh_matched = all
            .iter()
            .filter(|f| f.tool == "lighthouse")
            .all(|f| f.surface_ids.len() == 1);
        let axe_matched = all
            .iter()
            .filter(|f| f.tool == "axe-core")
            .all(|f| f.surface_ids.len() == 1);
        assert!(lh_matched);
        assert!(axe_matched);
    }

    #[test]
    fn audit_report_and_ratchet_reflect_external_findings() {
        let graph = sample_graph();
        let sarif = r#"{
            "version": "2.1.0",
            "runs": [{
                "tool": { "driver": { "name": "gitleaks" } },
                "results": [{
                    "ruleId": "generic-api-key",
                    "level": "error",
                    "message": { "text": "Hardcoded API key detected" },
                    "locations": [{
                        "physicalLocation": {
                            "artifactLocation": { "uri": "apps/web/src/lib/client.ts" },
                            "region": { "startLine": 7 }
                        }
                    }]
                }]
            }]
        }"#;
        let parsed = parse_sarif(sarif, None).expect("gitleaks sarif");
        let report_without = graph.build_audit_report();
        let report_with = graph.build_audit_report_full(Vec::new(), parsed.clone());
        assert_eq!(report_with.external_tools_used, vec!["gitleaks"]);
        assert_eq!(report_with.external_findings.len(), 1);
        assert!(report_with.axes[0].score < report_without.axes[0].score);
        assert!(report_with
            .markdown_brief
            .contains("Moteurs Open Source Fédérés"));

        let ratchet =
            crate::ratchet::evaluate_ratchet_with_external(&graph, &graph, "HEAD", None, &parsed);
        assert!(!ratchet.passed);
        assert!(ratchet
            .violations
            .iter()
            .any(|v| v.kind == "external_security_error"));
    }

    #[test]
    fn filters_ephemeral_routeloom_local_and_reserves_fair_slots_per_tool() {
        let graph = sample_graph();
        let make = |tool: &str, axis: &str, sev: DiagnosticSeverity, idx: usize, fp: &str| {
            ExternalAuditFinding {
                id: format!("ef_{tool}_{idx}"),
                tool: tool.to_owned(),
                format: ExternalAuditFormat::Sarif,
                rule_id: format!("rule-{idx}"),
                axis: axis.to_owned(),
                severity: sev,
                message: format!("finding {idx}"),
                file_path: Some(fp.to_owned()),
                line: Some(idx + 1),
                url: None,
                help_url: None,
                surface_ids: Vec::new(),
                object_ids: Vec::new(),
                zones: Vec::new(),
            }
        };

        let mut all = vec![
            make(
                "gitleaks",
                "security",
                DiagnosticSeverity::Error,
                999,
                ".routeloom/local/daemon.json",
            ),
            make(
                "gitleaks",
                "security",
                DiagnosticSeverity::Error,
                998,
                "supabase/.temp/start-secrets/env/docker.env",
            ),
        ];
        for i in 0..350 {
            all.push(make(
                "oxlint",
                "ergonomics",
                DiagnosticSeverity::Warning,
                i,
                "src/noisy.ts",
            ));
        }
        for i in 0..5 {
            all.push(make(
                "gitleaks",
                "security",
                DiagnosticSeverity::Warning,
                i,
                "scripts/deploy.sh",
            ));
        }
        for i in 0..26 {
            all.push(make(
                "osv-scanner",
                "security",
                DiagnosticSeverity::Warning,
                i,
                "pnpm-lock.yaml",
            ));
        }

        let res = correlate_external_findings(&graph, None, all);
        assert_eq!(res.len(), MAX_EXTERNAL_FINDINGS);
        assert!(!res
            .iter()
            .any(|f| f.file_path.as_deref() == Some(".routeloom/local/daemon.json")));
        assert!(
            !res.iter()
                .any(|f| f.file_path.as_deref()
                    == Some("supabase/.temp/start-secrets/env/docker.env"))
        );
        assert_eq!(res.iter().filter(|f| f.tool == "gitleaks").count(), 5);
        assert_eq!(res.iter().filter(|f| f.tool == "osv-scanner").count(), 26);
        assert_eq!(res.iter().filter(|f| f.tool == "oxlint").count(), 269);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn correlate_external_findings_is_idempotent_and_uses_longest_dir_prefix() {
        let now = Utc::now();
        let rev: RevHash = "00000000".parse().expect("rev");
        let obj_id: ObjectId = "obj_01j00000000000000000000010".parse().expect("obj id");
        let obj = DomainObject {
            id: obj_id.clone(),
            name: "Affaire".to_owned(),
            description: String::new(),
            table_name: Some("affaires".to_owned()),
            rls_enabled: Some(true),
            created_at: now,
            updated_at: now,
            rev_hash: rev.clone(),
            endpoints: Vec::new(),
            fields: Vec::new(),
            raw_policies: Vec::new(),
            endpoint_audits: Vec::new(),
            rls_matrix: BTreeMap::new(),
            validated_refs: BTreeMap::new(),
            lifecycle: None,
        };
        let make_surface = |id_str: &str, route: &str, entry: &str, zone: &str| {
            let sid: SurfaceId = id_str.parse().expect("surf id");
            Surface {
                id: sid,
                title: route.to_owned(),
                summary: String::new(),
                kind: SurfaceKind::Page,
                channel: None,
                fidelity: Fidelity::Intention,
                status: SurfaceStatus::Existing,
                archetype: None,
                zone: Some(zone.to_owned()),
                external_entry: false,
                object_refs: vec![obj_id.clone()],
                direct_object_refs: vec![obj_id.clone()],
                replaces_surface_id: None,
                code_binding: Some(CodeBinding {
                    route_pattern: route.to_owned(),
                    entry_file: entry.parse().expect("rel path"),
                    fingerprint: "abc12345".to_owned(),
                    origin: BindingOrigin::ScannerNextjs,
                    confidence: BindingConfidence::Exact,
                }),
                states: SurfaceStates::default(),
                edges: Vec::new(),
                signals: Vec::new(),
                dom_probe_findings: Vec::new(),
                wireframe: None,
                validated_refs: BTreeMap::new(),
                created_at: now,
                updated_at: now,
                rev_hash: rev.clone(),
            }
        };
        let s_parent = make_surface(
            "surf_01j00000000000000000000011",
            "/espace/affaires",
            "apps/web/src/app/(espace-v2)/espace/affaires/page.tsx",
            "espace-v2",
        );
        let s_child = make_surface(
            "surf_01j00000000000000000000012",
            "/espace/affaires/[id]",
            "apps/web/src/app/(espace-v2)/espace/affaires/[id]/page.tsx",
            "espace-v2",
        );
        let s_unrelated = make_surface(
            "surf_01j00000000000000000000013",
            "/espace/clients",
            "apps/web/src/app/(espace-v2)/espace/clients/page.tsx",
            "other-zone",
        );
        let child_id = s_child.id.clone();

        let mut objects = BTreeMap::new();
        objects.insert(obj_id, obj);
        let mut surfaces = BTreeMap::new();
        for s in [s_parent, s_child, s_unrelated] {
            surfaces.insert(s.id.clone(), s);
        }
        let graph = ProductGraph::from_snapshot(RepoSnapshot {
            manifest: Manifest::new("demo", "demo"),
            decisions: BTreeMap::new(),
            surfaces,
            personas: BTreeMap::new(),
            scenarios: BTreeMap::new(),
            rules: BTreeMap::new(),
            objects,
            design: None,
            proposals: BTreeMap::new(),
            layout: routeloom_model::CanvasLayout::default(),
            tracker_links: routeloom_model::TrackerLinksFile::default(),
            parse_errors: Vec::new(),
        });

        let sarif = r#"{
            "version": "2.1.0",
            "runs": [{
                "tool": { "driver": { "name": "oxlint" } },
                "results": [{
                    "ruleId": "unicorn(no-thenable)",
                    "level": "warning",
                    "message": { "text": "Do not add then" },
                    "locations": [{
                        "physicalLocation": {
                            "artifactLocation": { "uri": "apps/web/src/app/(espace-v2)/espace/affaires/[id]/_lib/loader.test.ts" },
                            "region": { "startLine": 12 }
                        }
                    }]
                }]
            }]
        }"#;
        let parsed = parse_sarif(sarif, None).expect("parse oxlint sarif");
        assert_eq!(parsed[0].axis, "ergonomics");
        assert_eq!(parsed[0].severity, DiagnosticSeverity::Info);

        let pass1 = correlate_external_findings(&graph, None, parsed);
        assert_eq!(pass1[0].surface_ids, vec![child_id.clone()]);
        assert_eq!(pass1[0].zones, vec!["espace-v2"]);

        let pass2 = correlate_external_findings(&graph, None, pass1.clone());
        assert_eq!(pass2, pass1);
    }
}
