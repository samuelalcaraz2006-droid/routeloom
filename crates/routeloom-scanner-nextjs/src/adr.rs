use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use routeloom_model::DecisionStatus;
use routeloom_ports::PortError;

use crate::scanner::to_posix_string;
use crate::security::{confine_existing_path, is_denied_path, read_confined_file};

const MAX_STATEMENT_CHARS: usize = 1200;
const MAX_RATIONALE_CHARS: usize = 1200;
const MAX_ALTERNATIVES: usize = 10;

const IGNORED_FILENAMES: &[&str] = &[
    "readme.md",
    "registre.md",
    "register.md",
    "index.md",
    "template.md",
    "0000-template.md",
];

const ADR_DIRS: &[&str] = &[
    "docs/adr",
    "docs/adrs",
    "adr",
    "adrs",
    "docs/decisions",
    "decisions",
    "architecture/decisions",
];

/// Architecture/product decision extracted statically from an ADR Markdown file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredDecision {
    pub code: String,
    pub title: String,
    pub status: DecisionStatus,
    pub statement: String,
    pub rationale: String,
    pub alternatives_rejected: Vec<String>,
    pub depends_on_codes: Vec<String>,
    pub source_file: String,
}

/// Read-only static scanner discovering ADR Markdown files in standard repository locations.
pub fn scan_adr_decisions(
    repo_root: &Path,
    exclude: &[String],
    max_file_bytes: u64,
) -> Result<Vec<DiscoveredDecision>, PortError> {
    let canonical_root =
        fs::canonicalize(repo_root).map_err(|_| PortError::InvalidRoot(repo_root.to_path_buf()))?;
    if !canonical_root.is_dir() {
        return Err(PortError::InvalidRoot(canonical_root));
    }

    let dirs = collect_adr_dirs(&canonical_root, exclude);
    let mut files = BTreeSet::new();

    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("md") {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if IGNORED_FILENAMES.contains(&lower.as_str()) {
                continue;
            }
            let rel = path.strip_prefix(&canonical_root).unwrap_or(&path);
            if is_denied_path(rel) {
                continue;
            }
            if let Ok(confined) = confine_existing_path(&canonical_root, &path) {
                files.insert(confined);
            }
        }
    }

    let mut by_code: BTreeMap<String, DiscoveredDecision> = BTreeMap::new();
    for file in files {
        let Ok((confined, content)) = read_confined_file(&canonical_root, &file, max_file_bytes)
        else {
            continue;
        };
        let rel = to_posix_string(confined.strip_prefix(&canonical_root).unwrap_or(&confined));
        if let Some(decision) = parse_adr_markdown(&confined, &content, &rel) {
            by_code.entry(decision.code.clone()).or_insert(decision);
        }
    }

    Ok(by_code.into_values().collect())
}

fn collect_adr_dirs(canonical_root: &Path, exclude: &[String]) -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    for rel in ADR_DIRS {
        let p = canonical_root.join(rel);
        if p.is_dir() {
            if let Ok(confined) = confine_existing_path(canonical_root, &p) {
                dirs.insert(confined);
            }
        }
    }

    let apps_dir = canonical_root.join("apps");
    if apps_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&apps_dir) {
            for entry in entries.flatten() {
                let child = entry.path();
                if !child.is_dir() {
                    continue;
                }
                let Some(name) = child.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if name.starts_with('.') || exclude.iter().any(|ex| ex == name) {
                    continue;
                }
                for sub in ["docs/adr", "docs/decisions", "adr"] {
                    let target = child.join(sub);
                    if target.is_dir() {
                        if let Ok(confined) = confine_existing_path(canonical_root, &target) {
                            dirs.insert(confined);
                        }
                    }
                }
            }
        }
    }

    dirs.into_iter().collect()
}

fn parse_adr_markdown(path: &Path, content: &str, source_file: &str) -> Option<DiscoveredDecision> {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let h1 = content
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("# ").map(str::trim));

    let num_from_file = extract_leading_adr_number(stem);
    let num_from_h1 = h1.and_then(extract_adr_number_from_heading);
    let adr_num = num_from_file.or(num_from_h1)?;
    let code = format!("ADR-{adr_num:04}");

    let title = h1
        .map(strip_adr_heading_prefix)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| humanize_adr_stem(stem));

    let sections = split_h2_sections(content);
    let status = find_section(&sections, &["statut", "status"])
        .map_or(DecisionStatus::Active, |body| parse_decision_status(&body));

    let decision_body = find_section(
        &sections,
        &[
            "décision",
            "decision",
            "decision outcome",
            "choix",
            "solution",
        ],
    );
    let statement_raw = decision_body.unwrap_or_else(|| first_body_paragraph(content));
    let statement = truncate_cleanly(statement_raw.trim(), MAX_STATEMENT_CHARS);
    if statement.is_empty() {
        return None;
    }

    let mut rationale_parts = Vec::new();
    if let Some(ctx) = find_section(&sections, &["contexte", "context", "problème", "problem"]) {
        if !ctx.trim().is_empty() {
            rationale_parts.push(ctx.trim().to_owned());
        }
    }
    if let Some(cons) = find_section(&sections, &["conséquences", "consequences", "impacts"]) {
        if !cons.trim().is_empty() {
            rationale_parts.push(format!("Conséquences :\n{}", cons.trim()));
        }
    }
    let rationale = truncate_cleanly(&rationale_parts.join("\n\n"), MAX_RATIONALE_CHARS);

    let alternatives_rejected = find_section(
        &sections,
        &[
            "alternatives",
            "options rejetées",
            "alternatives rejected",
            "considered options",
            "options considérées",
        ],
    )
    .map_or_else(Vec::new, |body| {
        body.lines()
            .map(str::trim)
            .filter_map(|line| {
                line.strip_prefix("- ")
                    .or_else(|| line.strip_prefix("* "))
                    .map(str::trim)
            })
            .filter(|s| !s.is_empty())
            .take(MAX_ALTERNATIVES)
            .map(str::to_owned)
            .collect()
    });

    let mut depends_on_codes: BTreeSet<String> = extract_adr_references(content);
    depends_on_codes.remove(&code);

    Some(DiscoveredDecision {
        code,
        title,
        status,
        statement,
        rationale,
        alternatives_rejected,
        depends_on_codes: depends_on_codes.into_iter().collect(),
        source_file: source_file.to_owned(),
    })
}

fn extract_leading_adr_number(stem: &str) -> Option<u32> {
    let lower = stem.to_ascii_lowercase();
    let trimmed = lower.strip_prefix("adr-").unwrap_or(&lower);
    let digits: String = trimmed.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let num: u32 = digits.parse().ok()?;
    (num > 0).then_some(num)
}

fn extract_adr_number_from_heading(h1: &str) -> Option<u32> {
    let upper = h1.to_ascii_uppercase();
    let pos = upper.find("ADR")?;
    let after = upper[pos + 3..].trim_start_matches([' ', '-', '_', ':']);
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let num: u32 = digits.parse().ok()?;
    (num > 0).then_some(num)
}

fn strip_adr_heading_prefix(h1: &str) -> String {
    let trimmed = h1.trim();
    let upper = trimmed.to_ascii_uppercase();
    if upper.starts_with("ADR") {
        let mut rest = trimmed[3..].trim_start_matches([' ', '-', '_', ':']);
        let digit_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digit_len > 0 {
            rest = rest[digit_len..].trim_start();
            for sep in ["—", "–", "-", ":"] {
                if let Some(after) = rest.strip_prefix(sep) {
                    return after.trim().to_owned();
                }
            }
            if !rest.is_empty() {
                return rest.to_owned();
            }
        }
    }
    trimmed.to_owned()
}

fn humanize_adr_stem(stem: &str) -> String {
    let lower = stem.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("adr-")
        .unwrap_or(&lower)
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '_');
    let words: Vec<String> = rest
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .enumerate()
        .map(|(i, w)| {
            if i == 0 {
                let mut chars = w.chars();
                chars.next().map_or_else(String::new, |c| {
                    c.to_uppercase().collect::<String>() + chars.as_str()
                })
            } else {
                w.to_owned()
            }
        })
        .collect();
    if words.is_empty() {
        stem.to_owned()
    } else {
        words.join(" ")
    }
}

fn split_h2_sections(content: &str) -> Vec<(String, String)> {
    let mut sections: Vec<(String, String)> = Vec::new();
    let mut current_heading: Option<String> = None;
    let mut current_body = String::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            if let Some(prev) = current_heading.take() {
                sections.push((prev, current_body.trim().to_owned()));
            }
            current_heading = Some(heading.trim().to_ascii_lowercase());
            current_body.clear();
        } else if current_heading.is_some() {
            current_body.push_str(line);
            current_body.push('\n');
        }
    }
    if let Some(prev) = current_heading {
        sections.push((prev, current_body.trim().to_owned()));
    }
    sections
}

fn find_section(sections: &[(String, String)], keywords: &[&str]) -> Option<String> {
    for (heading, body) in sections {
        if keywords.iter().any(|kw| heading.contains(kw)) && !body.trim().is_empty() {
            return Some(body.clone());
        }
    }
    None
}

fn parse_decision_status(body: &str) -> DecisionStatus {
    let lower = body.lines().next().unwrap_or(body).to_ascii_lowercase();
    if lower.contains("superseded") || lower.contains("remplacé") || lower.contains("remplace") {
        DecisionStatus::Superseded
    } else if lower.contains("deprecated")
        || lower.contains("déprécié")
        || lower.contains("deprecie")
        || lower.contains("obsolète")
        || lower.contains("obsolete")
        || lower.contains("rejected")
        || lower.contains("rejeté")
        || lower.contains("rejete")
    {
        DecisionStatus::Deprecated
    } else {
        DecisionStatus::Active
    }
}

fn first_body_paragraph(content: &str) -> String {
    let mut lines = Vec::new();
    for raw in content.lines() {
        let line = raw.trim();
        if line.starts_with('#') || line.starts_with("<!--") {
            continue;
        }
        if line.is_empty() {
            if !lines.is_empty() {
                break;
            }
            continue;
        }
        lines.push(line);
    }
    lines.join(" ")
}

fn extract_adr_references(content: &str) -> BTreeSet<String> {
    let mut refs = BTreeSet::new();
    let upper = content.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if &bytes[i..i + 3] == b"ADR" {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let mut j = i + 3;
            while j < bytes.len() && matches!(bytes[j], b' ' | b'-' | b'_' | b':') {
                j += 1;
            }
            let start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if prev_ok && j > start && (j - start) <= 5 {
                if let Ok(num) = upper[start..j].parse::<u32>() {
                    if num > 0 {
                        refs.insert(format!("ADR-{num:04}"));
                    }
                }
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    refs
}

fn truncate_cleanly(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_owned();
    }
    let prefix: String = input.chars().take(max_chars).collect();
    let cut = prefix
        .rfind('\n')
        .filter(|&i| i >= prefix.len() / 2)
        .or_else(|| prefix.rfind(' ').filter(|&i| i >= prefix.len() / 2))
        .unwrap_or(prefix.len());
    format!("{}…", prefix[..cut].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_french_and_english_adrs_and_skips_index_files() {
        let dir = tempdir().unwrap();
        let adr_dir = dir.path().join("docs/adr");
        fs::create_dir_all(&adr_dir).unwrap();

        fs::write(adr_dir.join("README.md"), "# ADR index").unwrap();
        fs::write(adr_dir.join("REGISTRE.md"), "# Registre").unwrap();
        fs::write(
            adr_dir.join("0001-domain-first.md"),
            r"# ADR 0001 — Domain-first approach

## Statut
**Accepté** — 2026-06-05

## Contexte
We need a single source of truth before creating tables.

## Décision
Model entities in `docs/domain/` first. See also ADR 0002.

## Conséquences
Cleaner migrations.
",
        )
        .unwrap();
        fs::write(
            adr_dir.join("0002-old-storage.md"),
            r"# ADR 0002: Legacy storage

## Status
Superseded by ADR-0001.

## Decision
Use flat JSON files.

## Alternatives
- SQLite embedded
- Remote Postgres
",
        )
        .unwrap();
        fs::write(adr_dir.join(".env.md"), "# ADR 0099 — Secret").unwrap();

        let found = scan_adr_decisions(dir.path(), &[], 512 * 1024).unwrap();
        assert_eq!(found.len(), 2);

        let a1 = &found[0];
        assert_eq!(a1.code, "ADR-0001");
        assert_eq!(a1.title, "Domain-first approach");
        assert_eq!(a1.status, DecisionStatus::Active);
        assert!(a1.statement.contains("docs/domain/"));
        assert!(a1.rationale.contains("single source of truth"));
        assert_eq!(a1.depends_on_codes, vec!["ADR-0002".to_owned()]);

        let a2 = &found[1];
        assert_eq!(a2.code, "ADR-0002");
        assert_eq!(a2.status, DecisionStatus::Superseded);
        assert_eq!(
            a2.alternatives_rejected,
            vec!["SQLite embedded".to_owned(), "Remote Postgres".to_owned()]
        );
    }
}
