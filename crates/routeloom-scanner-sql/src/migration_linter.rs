//! Read-only static Expand/Contract linter for SQL migration files backed by the
//! `sqlparser` PostgreSQL AST engine (with statement-level fallback for PL/pgSQL blocks).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use routeloom_model::{DiagnosticSeverity, MigrationLintFinding};
use routeloom_ports::SqlScanOptions;
use sqlparser::ast::{
    AlterColumnOperation, AlterTableOperation, ColumnOption, CreateIndex, ObjectName, ObjectType,
    Spanned, Statement,
};
use sqlparser::dialect::PostgreSqlDialect;
use sqlparser::parser::Parser;

const DEFAULT_MIGRATION_DIRS: &[&str] = &[
    "supabase/migrations",
    "migrations",
    "prisma/migrations",
    "drizzle",
];
const MAX_FINDINGS: usize = 200;

/// Scans SQL migration files in read-only mode and reports destructive or locking
/// operations that violate zero-downtime Expand/Contract discipline.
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

/// Analyzes a single SQL migration file using the `sqlparser` PostgreSQL AST parser.
///
/// Falls back to per-statement AST parsing and line-based heuristics for files containing
/// Postgres-specific syntax (such as `DO $$ ... $$` PL/pgSQL blocks) that cannot be parsed
/// as a single batch.
#[must_use]
pub fn lint_sql_content(file: &str, content: &str) -> Vec<MigrationLintFinding> {
    let dialect = PostgreSqlDialect {};
    if let Ok(statements) = Parser::parse_sql(&dialect, content) {
        return lint_ast_statements(file, content, &statements);
    }

    // Statement-by-statement fallback so one PL/pgSQL block never blinds the rest of the file.
    let mut findings = Vec::new();
    for (start_line, stmt_text) in split_sql_statements(content) {
        if stmt_text.trim().is_empty() {
            continue;
        }
        if let Ok(statements) = Parser::parse_sql(&dialect, stmt_text) {
            for mut finding in lint_ast_statements(file, stmt_text, &statements) {
                finding.line = start_line + finding.line.saturating_sub(1);
                findings.push(finding);
            }
        } else {
            for mut finding in lint_sql_lines_fallback(file, stmt_text) {
                finding.line = start_line + finding.line.saturating_sub(1);
                findings.push(finding);
            }
        }
    }

    findings
}

fn lint_ast_statements(
    file: &str,
    source: &str,
    statements: &[Statement],
) -> Vec<MigrationLintFinding> {
    let mut findings = Vec::new();

    for stmt in statements {
        let base_line = line_from_span(source, stmt.span());
        match stmt {
            Statement::Drop {
                object_type: ObjectType::Table,
                names,
                temporary,
                ..
            } => {
                if *temporary {
                    continue;
                }
                for name in names {
                    let table = last_ident(name);
                    if is_temp_table(&table) {
                        continue;
                    }
                    findings.push(MigrationLintFinding {
                        file: file.to_owned(),
                        line: base_line,
                        kind: "drop_table".to_owned(),
                        table_name: Some(table.clone()),
                        column_name: None,
                        severity: DiagnosticSeverity::Warning,
                        message: format!("Suppression directe de la table `{table}` (`DROP TABLE`)."),
                        expand_contract_hint: "Expand/Contract : arrêter toute lecture/écriture applicative, renommer ou archiver en étape séparée, puis supprimer après déploiement complet.".to_owned(),
                        impacted_surface_ids: Vec::new(),
                    });
                }
            }
            Statement::AlterTable {
                name, operations, ..
            } => {
                let table = last_ident(name);
                for op in operations {
                    let op_line = {
                        let span_line = line_from_span(source, op.span());
                        if span_line > 1 {
                            span_line
                        } else {
                            base_line
                        }
                    };
                    inspect_alter_table_op(file, source, &table, op, op_line, &mut findings);
                }
            }
            Statement::CreateIndex(create_index) => {
                inspect_create_index(file, create_index, base_line, &mut findings);
            }
            _ => {}
        }
    }

    findings
}

#[allow(clippy::too_many_lines)]
fn inspect_alter_table_op(
    file: &str,
    source: &str,
    table: &str,
    op: &AlterTableOperation,
    line: usize,
    findings: &mut Vec<MigrationLintFinding>,
) {
    match op {
        AlterTableOperation::DropColumn { column_name, .. } => {
            let col = clean_ident_str(&column_name.value);
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line,
                kind: "drop_column".to_owned(),
                table_name: Some(table.to_owned()),
                column_name: Some(col.clone()),
                severity: DiagnosticSeverity::Warning,
                message: format!("Suppression de la colonne `{col}` (`DROP COLUMN`)."),
                expand_contract_hint: "Expand/Contract : retirer d'abord les références code/API/RLS en prod, rendre la colonne nullable, puis la supprimer dans une migration ultérieure.".to_owned(),
                impacted_surface_ids: Vec::new(),
            });
        }
        AlterTableOperation::RenameColumn {
            old_column_name,
            new_column_name,
        } => {
            let col = clean_ident_str(&old_column_name.value);
            let new_col = clean_ident_str(&new_column_name.value);
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line,
                kind: "rename_table_or_column".to_owned(),
                table_name: Some(table.to_owned()),
                column_name: Some(col.clone()),
                severity: DiagnosticSeverity::Warning,
                message: format!(
                    "Renommage direct de la colonne `{table}.{col}` vers `{new_col}`."
                ),
                expand_contract_hint: "Expand/Contract : ajouter le nouveau nom, double-écrire temporairement, migrer les lecteurs, puis supprimer l'ancien nom.".to_owned(),
                impacted_surface_ids: Vec::new(),
            });
        }
        AlterTableOperation::RenameTable { table_name } => {
            let new_name = format!("{table_name}");
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line,
                kind: "rename_table_or_column".to_owned(),
                table_name: Some(table.to_owned()),
                column_name: None,
                severity: DiagnosticSeverity::Warning,
                message: format!("Renommage direct de la table `{table}` vers `{new_name}`."),
                expand_contract_hint: "Expand/Contract : ajouter le nouveau nom, double-écrire temporairement, migrer les lecteurs, puis supprimer l'ancien nom.".to_owned(),
                impacted_surface_ids: Vec::new(),
            });
        }
        AlterTableOperation::AddColumn { column_def, .. } => {
            let has_not_null = column_def
                .options
                .iter()
                .any(|o| matches!(o.option, ColumnOption::NotNull));
            let has_default = column_def
                .options
                .iter()
                .any(|o| matches!(o.option, ColumnOption::Default(_)));
            if has_not_null && !has_default {
                let col = clean_ident_str(&column_def.name.value);
                findings.push(MigrationLintFinding {
                    file: file.to_owned(),
                    line,
                    kind: "not_null_without_default".to_owned(),
                    table_name: Some(table.to_owned()),
                    column_name: Some(col.clone()),
                    severity: DiagnosticSeverity::Warning,
                    message: format!(
                        "`ADD COLUMN {col} ... NOT NULL` sans `DEFAULT` sur `{table}`."
                    ),
                    expand_contract_hint: "Expand/Contract : ajouter la colonne nullable (ou avec `DEFAULT`), backfiller les lignes existantes, puis poser `SET NOT NULL`.".to_owned(),
                    impacted_surface_ids: Vec::new(),
                });
            }
        }
        AlterTableOperation::AlterColumn {
            column_name,
            op: AlterColumnOperation::SetDataType { data_type, .. },
        } => {
            let col = clean_ident_str(&column_name.value);
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line,
                kind: "alter_column_type".to_owned(),
                table_name: Some(table.to_owned()),
                column_name: Some(col.clone()),
                severity: DiagnosticSeverity::Info,
                message: format!(
                    "Changement de type de colonne (`{table}.{col}` → `{data_type}`)."
                ),
                expand_contract_hint: "Expand/Contract : créer une nouvelle colonne typée pour éviter un verrou ACCESS EXCLUSIVE long sur une table volumineuse.".to_owned(),
                impacted_surface_ids: Vec::new(),
            });
        }
        AlterTableOperation::AddConstraint(constraint) => {
            let rendered = constraint.to_string();
            let upper = rendered.to_ascii_uppercase();
            let is_not_valid = upper.contains("NOT VALID")
                || source
                    .lines()
                    .skip(line.saturating_sub(1))
                    .take(4)
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_ascii_uppercase()
                    .contains("NOT VALID");
            if !is_not_valid {
                findings.push(MigrationLintFinding {
                        file: file.to_owned(),
                        line,
                        kind: "add_constraint_without_not_valid".to_owned(),
                        table_name: Some(table.to_owned()),
                        column_name: None,
                        severity: DiagnosticSeverity::Info,
                        message: format!(
                            "Contrainte ajoutée sans `NOT VALID` sur `{table}` (`{rendered}`)."
                        ),
                        expand_contract_hint: "Expand/Contract : utiliser `ADD CONSTRAINT ... NOT VALID` puis `VALIDATE CONSTRAINT` pour éviter un verrou long pendant le scan complet.".to_owned(),
                        impacted_surface_ids: Vec::new(),
                    });
            }
        }
        _ => {}
    }
}

fn inspect_create_index(
    file: &str,
    create_index: &CreateIndex,
    line: usize,
    findings: &mut Vec<MigrationLintFinding>,
) {
    if create_index.concurrently {
        return;
    }
    let table = last_ident(&create_index.table_name);
    if is_temp_table(&table) {
        return;
    }
    let index_name = create_index
        .name
        .as_ref()
        .map_or_else(|| "(anonyme)".to_owned(), last_ident);
    findings.push(MigrationLintFinding {
        file: file.to_owned(),
        line,
        kind: "create_index_not_concurrently".to_owned(),
        table_name: Some(table.clone()),
        column_name: None,
        severity: DiagnosticSeverity::Info,
        message: format!(
            "Index `{index_name}` créé sans `CONCURRENTLY` sur `{table}` (bloque les écritures)."
        ),
        expand_contract_hint: "Expand/Contract : préférer `CREATE INDEX CONCURRENTLY` hors transaction pour ne pas bloquer les écritures en production.".to_owned(),
        impacted_surface_ids: Vec::new(),
    });
}

fn line_from_span(_source: &str, span: sqlparser::tokenizer::Span) -> usize {
    if span.start.line > 0 {
        usize::try_from(span.start.line).unwrap_or(1)
    } else {
        1
    }
}

fn last_ident(name: &ObjectName) -> String {
    name.0.last().and_then(|part| part.as_ident()).map_or_else(
        || clean_ident_str(&name.to_string()),
        |id| clean_ident_str(&id.value),
    )
}

fn clean_ident_str(raw: &str) -> String {
    raw.trim_matches(|c: char| matches!(c, '"' | '\'' | ';' | ',' | '(' | ')'))
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn is_temp_table(table: &str) -> bool {
    let lower = table.to_ascii_lowercase();
    lower.starts_with("tmp_") || lower.starts_with("temp_")
}

/// Splits a SQL document into `(1_indexed_start_line, slice)` top-level statements while
/// respecting single-quoted strings, double-quoted identifiers, comments, and Postgres
/// dollar-quoted blocks (`$$...$$`, `$tag$...$tag$`).
#[allow(clippy::too_many_lines)]
fn split_sql_statements(content: &str) -> Vec<(usize, &str)> {
    let bytes = content.as_bytes();
    let mut result = Vec::new();
    let mut stmt_start = 0_usize;
    let mut stmt_start_line = 1_usize;
    let mut line = 1_usize;
    let mut i = 0_usize;
    let mut in_single = false;
    let mut in_double = false;
    let mut in_line_comment = false;
    let mut block_comment_depth = 0_usize;
    let mut dollar_tag: Option<Vec<u8>> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            in_line_comment = false;
            i += 1;
            continue;
        }

        if in_line_comment {
            i += 1;
            continue;
        }

        if block_comment_depth > 0 {
            if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                block_comment_depth += 1;
                i += 2;
            } else if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                block_comment_depth -= 1;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        if let Some(tag) = &dollar_tag {
            if bytes[i..].starts_with(tag) {
                i += tag.len();
                dollar_tag = None;
            } else {
                i += 1;
            }
            continue;
        }

        if in_single {
            if b == b'\'' {
                if bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                } else {
                    in_single = false;
                    i += 1;
                }
            } else {
                i += 1;
            }
            continue;
        }

        if in_double {
            if b == b'"' {
                if bytes.get(i + 1) == Some(&b'"') {
                    i += 2;
                } else {
                    in_double = false;
                    i += 1;
                }
            } else {
                i += 1;
            }
            continue;
        }

        if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            block_comment_depth = 1;
            i += 2;
            continue;
        }
        if b == b'\'' {
            in_single = true;
            i += 1;
            continue;
        }
        if b == b'"' {
            in_double = true;
            i += 1;
            continue;
        }
        if b == b'$' {
            if let Some(end) = find_dollar_tag_end(bytes, i) {
                dollar_tag = Some(bytes[i..=end].to_vec());
                i = end + 1;
                continue;
            }
        }
        if b == b';' {
            let slice = &content[stmt_start..i];
            if !slice.trim().is_empty() {
                result.push((stmt_start_line, slice));
            }
            stmt_start = i + 1;
            stmt_start_line = line;
            i += 1;
            continue;
        }
        i += 1;
    }

    if stmt_start < content.len() {
        let slice = &content[stmt_start..];
        if !slice.trim().is_empty() {
            result.push((stmt_start_line, slice));
        }
    }

    result
}

fn find_dollar_tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start) != Some(&b'$') {
        return None;
    }
    let mut j = start + 1;
    while j < bytes.len() {
        let c = bytes[j];
        if c == b'$' {
            return Some(j);
        }
        if j == start + 1 && !(c.is_ascii_alphabetic() || c == b'_') {
            return None;
        }
        if !(c.is_ascii_alphanumeric() || c == b'_') {
            return None;
        }
        j += 1;
    }
    None
}

/// Line-based fallback used only for individual statements rejected by `sqlparser`.
fn lint_sql_lines_fallback(file: &str, content: &str) -> Vec<MigrationLintFinding> {
    let mut findings = Vec::new();
    let mut current_table: Option<String> = None;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.split("--").next().unwrap_or(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        let upper = line.to_ascii_uppercase();

        if upper.contains("ALTER TABLE ") {
            current_table = extract_table_after_keyword(line, "TABLE");
        }

        if upper.contains("DROP TABLE ")
            && !upper.contains("TEMP ")
            && !upper.contains("TEMPORARY ")
        {
            if let Some(table) = extract_table_after_keyword(line, "TABLE") {
                if !is_temp_table(&table) {
                    findings.push(MigrationLintFinding {
                        file: file.to_owned(),
                        line: line_no,
                        kind: "drop_table".to_owned(),
                        table_name: Some(table.clone()),
                        column_name: None,
                        severity: DiagnosticSeverity::Warning,
                        message: format!("Suppression directe de la table `{table}` (`DROP TABLE`)."),
                        expand_contract_hint: "Expand/Contract : arrêter toute lecture/écriture applicative, renommer ou archiver en étape séparée, puis supprimer après déploiement complet.".to_owned(),
                        impacted_surface_ids: Vec::new(),
                    });
                }
            }
            continue;
        }

        if let Some(col) = extract_token_after_phrase(line, "DROP COLUMN") {
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line: line_no,
                kind: "drop_column".to_owned(),
                table_name: current_table.clone(),
                column_name: Some(col.clone()),
                severity: DiagnosticSeverity::Warning,
                message: format!("Suppression de la colonne `{col}` (`DROP COLUMN`)."),
                expand_contract_hint: "Expand/Contract : retirer d'abord les références code/API/RLS en prod, rendre la colonne nullable, puis la supprimer dans une migration ultérieure.".to_owned(),
                impacted_surface_ids: Vec::new(),
            });
        }

        if upper.contains("RENAME COLUMN ") || upper.contains("RENAME TO ") {
            let col = if upper.contains("RENAME COLUMN ") {
                extract_token_after_phrase(line, "RENAME COLUMN")
            } else {
                None
            };
            findings.push(MigrationLintFinding {
                file: file.to_owned(),
                line: line_no,
                kind: "rename_table_or_column".to_owned(),
                table_name: current_table.clone(),
                column_name: col,
                severity: DiagnosticSeverity::Warning,
                message: format!("Renommage direct détecté : `{line}`."),
                expand_contract_hint: "Expand/Contract : ajouter le nouveau nom, double-écrire temporairement, migrer les lecteurs, puis supprimer l'ancien nom.".to_owned(),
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
                expand_contract_hint: "Expand/Contract : ajouter la colonne nullable (ou avec `DEFAULT`), backfiller les lignes existantes, puis poser `SET NOT NULL`.".to_owned(),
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
                expand_contract_hint: "Expand/Contract : créer une nouvelle colonne typée pour éviter un verrou ACCESS EXCLUSIVE long sur une table volumineuse.".to_owned(),
                impacted_surface_ids: Vec::new(),
            });
        }
    }

    findings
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
    let cleaned = clean_ident_str(raw);
    (!cleaned.is_empty()).then_some(cleaned)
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
    let cleaned = clean_ident_str(raw);
    (!cleaned.is_empty()).then_some(cleaned)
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

    #[test]
    fn ast_handles_multiline_quoted_identifiers_indexes_and_constraints() {
        let sql = r#"
ALTER TABLE "public"."invoices"
  ADD COLUMN "external_ref" text
  NOT NULL;

CREATE INDEX idx_invoices_status ON "public"."invoices" (status);
CREATE INDEX CONCURRENTLY idx_invoices_created ON "public"."invoices" (created_at);

ALTER TABLE "public"."invoices"
  ADD CONSTRAINT chk_positive CHECK (total_cents >= 0);

ALTER TABLE "public"."invoices"
  ADD CONSTRAINT chk_valid CHECK (total_cents >= 0) NOT VALID;
"#;
        let findings = lint_sql_content("migrations/002.sql", sql);
        let kinds: Vec<&str> = findings.iter().map(|f| f.kind.as_str()).collect();
        assert_eq!(
            kinds,
            vec![
                "not_null_without_default",
                "create_index_not_concurrently",
                "add_constraint_without_not_valid",
            ]
        );
        assert_eq!(findings[0].table_name.as_deref(), Some("invoices"));
        assert_eq!(findings[0].column_name.as_deref(), Some("external_ref"));
        assert_eq!(findings[1].table_name.as_deref(), Some("invoices"));
        assert_eq!(findings[2].table_name.as_deref(), Some("invoices"));
    }

    #[test]
    fn fallback_handles_plpgsql_blocks_without_hiding_later_statements() {
        let sql = r"
DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_tables WHERE tablename = 'invoices') THEN
    RAISE NOTICE 'missing';
  END IF;
END $$;

ALTER TABLE public.invoices DROP COLUMN obsolete_col;
CREATE INDEX idx_inv_due ON public.invoices (due_date);
";
        let findings = lint_sql_content("migrations/003.sql", sql);
        let kinds: Vec<&str> = findings.iter().map(|f| f.kind.as_str()).collect();
        assert!(kinds.contains(&"drop_column"));
        assert!(kinds.contains(&"create_index_not_concurrently"));
    }
}
