//! Read-only static Expand/Contract linter for SQL migration files.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use routeloom_model::{DiagnosticSeverity, MigrationLintFinding};
use routeloom_ports::SqlScanOptions;

const DEFAULT_MIGRATION_DIRS: &[&str] = &[
    "supabase/migrations",
    "migrations",
    "prisma/migrations",
    "drizzle",
];
const MAX_FINDINGS: usize = 200;

/// Scans SQL migration files in read-only mode and reports destructive operations that
/// violate zero-downtime Expand/Contract discipline.
#[must_use]
pub fn lint_sql_migrations(
    repo_root: &Path,
    options: &SqlScanOptions,
) -> Vec<MigrationLintFinding> {
    let Ok(canonical_root) = fs::canonicalize(repo_root) else {
        return Vec::new();
    };
    if !canonical_root.is_dir() {
        return Vec::new();
    }

    let mut roots: BTreeSet<PathBuf> = BTreeSet::new();
    for dir in DEFAULT_MIGRATION_DIRS {
        let candidate = canonical_root.join(dir);
        if candidate.is_dir() {
            roots.insert(candidate);
        }
    }
    for rel in &options.migration_dirs {
        let candidate = canonical_root.join(rel);
        if candidate.is_dir() {
            roots.insert(candidate);
        }
    }

    let mut sql_files: BTreeSet<PathBuf> = BTreeSet::new();
    for root in roots {
        for entry in WalkBuilder::new(root)
            .follow_links(false)
            .max_depth(Some(4))
            .hidden(false)
            .build()
            .flatten()
        {
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("sql"))
            {
                if let Ok(canon) = fs::canonicalize(path) {
                    if canon.starts_with(&canonical_root) {
                        sql_files.insert(canon);
                    }
                }
            }
        }
    }

    let mut findings = Vec::new();
    let mut seen: BTreeSet<(String, String, String)> = BTreeSet::new();

    for file in sql_files {
        let Ok(content) = fs::read_to_string(&file) else {
            continue;
        };
        let rel = file
            .strip_prefix(&canonical_root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");

        for finding in lint_sql_content(&rel, &content) {
            let dedup_key = (
                finding.kind.clone(),
                finding.table_name.clone().unwrap_or_default(),
                finding.column_name.clone().unwrap_or_default(),
            );
            if seen.insert(dedup_key) {
                findings.push(finding);
                if findings.len() >= MAX_FINDINGS {
                    return findings;
                }
            }
        }
    }

    findings
}

/// Analyzes a single SQL migration file text for destructive Expand/Contract patterns.
#[must_use]
pub fn lint_sql_content(file: &str, content: &str) -> Vec<MigrationLintFinding> {
    let mut findings = Vec::new();
    let mut current_table: Option<String> = None;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_sql_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        let upper = line.to_ascii_uppercase();

        if upper.contains("ALTER TABLE ") {
            current_table = extract_table_after_keyword(line, "TABLE");
        }

        if let Some(table) = detect_drop_table(line, &upper) {
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line: line_no,
                kind: "drop_table".to_owned(),
                table_name: Some(table.clone()),
                column_name: None,
                severity: DiagnosticSeverity::Warning,
                message: format!("Suppression directe de la table `{table}` (`DROP TABLE`)."),
                expand_contract_hint:
                    "Expand/Contract : arrêter toute lecture/écriture applicative, renommer ou archiver en étape séparée, puis supprimer après déploiement complet."
                        .to_owned(),
                impacted_surface_ids: Vec::new(),
            });
            continue;
        }

        if let Some(col) = extract_token_after_phrase(line, "DROP COLUMN") {
            let table = current_table.clone();
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line: line_no,
                kind: "drop_column".to_owned(),
                table_name: table,
                column_name: Some(col.clone()),
                severity: DiagnosticSeverity::Warning,
                message: format!("Suppression de la colonne `{col}` (`DROP COLUMN`)."),
                expand_contract_hint:
                    "Expand/Contract : retirer d'abord les références code/API/RLS en prod, rendre la colonne nullable, puis la supprimer dans une migration ultérieure."
                        .to_owned(),
                impacted_surface_ids: Vec::new(),
            });
        }

        if upper.contains("RENAME COLUMN ") || upper.contains("RENAME TO ") {
            let kind = "rename_table_or_column".to_owned();
            let col = if upper.contains("RENAME COLUMN ") {
                extract_token_after_phrase(line, "RENAME COLUMN")
            } else {
                None
            };
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line: line_no,
                kind,
                table_name: current_table.clone(),
                column_name: col,
                severity: DiagnosticSeverity::Warning,
                message: format!("Renommage direct détecté : `{line}`."),
                expand_contract_hint:
                    "Expand/Contract : ajouter le nouveau nom, double-écrire temporairement, migrer les lecteurs, puis supprimer l'ancien nom."
                        .to_owned(),
                impacted_surface_ids: Vec::new(),
            });
        }

        if upper.contains("ADD COLUMN ") && upper.contains("NOT NULL") && !upper.contains("DEFAULT")
        {
            let col = extract_token_after_phrase(line, "ADD COLUMN");
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line: line_no,
                kind: "not_null_without_default".to_owned(),
                table_name: current_table.clone(),
                column_name: col,
                severity: DiagnosticSeverity::Warning,
                message: format!("`ADD COLUMN ... NOT NULL` sans `DEFAULT` : `{line}`."),
                expand_contract_hint:
                    "Expand/Contract : ajouter la colonne nullable (ou avec `DEFAULT`), backfiller les lignes existantes, puis poser `SET NOT NULL`."
                        .to_owned(),
                impacted_surface_ids: Vec::new(),
            });
        }

        if upper.contains("ALTER COLUMN ") && upper.contains(" TYPE ") {
            let col = extract_token_after_phrase(line, "ALTER COLUMN");
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line: line_no,
                kind: "alter_column_type".to_owned(),
                table_name: current_table.clone(),
                column_name: col,
                severity: DiagnosticSeverity::Info,
                message: format!("Changement de type de colonne (`ALTER COLUMN ... TYPE`) : `{line}`."),
                expand_contract_hint:
                    "Expand/Contract : créer une nouvelle colonne typée pour éviter un verrou ACCESS EXCLUSIVE long sur une table volumineuse."
                        .to_owned(),
                impacted_surface_ids: Vec::new(),
            });
        }
    }

    findings
}

fn strip_sql_comment(line: &str) -> &str {
    line.split("--").next().unwrap_or(line)
}

fn detect_drop_table(line: &str, upper: &str) -> Option<String> {
    if !upper.contains("DROP TABLE ") || upper.contains("TEMP ") || upper.contains("TEMPORARY ") {
        return None;
    }
    let table = extract_table_after_keyword(line, "TABLE")?;
    let lower = table.to_ascii_lowercase();
    if lower.starts_with("tmp_") || lower.starts_with("temp_") {
        return None;
    }
    Some(table)
}

fn extract_table_after_keyword(line: &str, keyword: &str) -> Option<String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let idx = tokens
        .iter()
        .position(|t| t.eq_ignore_ascii_case(keyword))?;
    let mut cursor = idx + 1;
    for skip in ["IF", "EXISTS", "ONLY"] {
        if tokens
            .get(cursor)
            .is_some_and(|t| t.eq_ignore_ascii_case(skip))
        {
            cursor += 1;
        }
    }
    let raw = tokens.get(cursor)?;
    clean_identifier(raw)
}

fn extract_token_after_phrase(line: &str, phrase: &str) -> Option<String> {
    let upper = line.to_ascii_uppercase();
    let phrase_upper = phrase.to_ascii_uppercase();
    let start = upper.find(&phrase_upper)? + phrase_upper.len();
    let rest = line[start..].trim_start();
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let mut cursor = 0_usize;
    for skip in ["IF", "NOT", "EXISTS"] {
        if tokens
            .get(cursor)
            .is_some_and(|t| t.eq_ignore_ascii_case(skip))
        {
            cursor += 1;
        }
    }
    let raw = tokens.get(cursor)?;
    clean_identifier(raw)
}

fn clean_identifier(raw: &str) -> Option<String> {
    let cleaned = raw
        .trim_matches(|c: char| matches!(c, ';' | ',' | '(' | ')' | '"' | '\''))
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_destructive_sql_patterns_and_ignores_safe_default() {
        let sql = r"
-- Safe add with default
ALTER TABLE public.invoices ADD COLUMN currency text NOT NULL DEFAULT 'EUR';
-- Destructive patterns
ALTER TABLE public.invoices ADD COLUMN due_date date NOT NULL;
ALTER TABLE public.invoices DROP COLUMN legacy_ref;
ALTER TABLE public.invoices RENAME COLUMN amount TO amount_cents;
ALTER TABLE public.invoices ALTER COLUMN notes TYPE text;
DROP TABLE IF EXISTS public.old_quotes;
DROP TABLE IF EXISTS tmp_staging;
";
        let findings = lint_sql_content("supabase/migrations/001.sql", sql);
        let kinds: Vec<&str> = findings.iter().map(|f| f.kind.as_str()).collect();
        assert_eq!(
            kinds,
            vec![
                "not_null_without_default",
                "drop_column",
                "rename_table_or_column",
                "alter_column_type",
                "drop_table",
            ]
        );
        assert_eq!(findings[4].table_name.as_deref(), Some("old_quotes"));
        assert_eq!(findings[1].column_name.as_deref(), Some("legacy_ref"));
    }
}
