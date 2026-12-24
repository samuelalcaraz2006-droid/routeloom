use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use routeloom_model::{ObjectField, RelativePath, RlsPermissions};
use routeloom_ports::{DiscoveredObject, DiscoveredRlsPolicy, ScanWarning, SqlScanOptions};

use crate::security::{
    confine_existing_path, confine_optional_relative_dir, contains_role_word, humanize_identifier,
    is_denied_path, is_excluded_path, is_sql_builtin_role, is_valid_role_candidate,
    read_confined_file, to_forward_slash_rel,
};

const INTERNAL_SCHEMAS: &[&str] = &[
    "auth",
    "storage",
    "pg_catalog",
    "information_schema",
    "extensions",
    "vault",
    "realtime",
    "graphql",
    "graphql_public",
    "pgsodium",
    "supabase_functions",
    "supabase_migrations",
    "net",
    "cron",
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenKind {
    Word(String),
    QuotedIdent(String),
    StringLit(String),
    DollarLit(String),
    Symbol(char),
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokenKind,
    start: usize,
    end: usize,
}

impl Token {
    fn is_word(&self, expected_upper: &str) -> bool {
        matches!(&self.kind, TokenKind::Word(w) if w.eq_ignore_ascii_case(expected_upper))
    }

    fn is_symbol(&self, ch: char) -> bool {
        matches!(self.kind, TokenKind::Symbol(c) if c == ch)
    }

    fn ident_value(&self) -> Option<&str> {
        match &self.kind {
            TokenKind::Word(s) | TokenKind::QuotedIdent(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn string_value(&self) -> Option<&str> {
        match &self.kind {
            TokenKind::StringLit(s) | TokenKind::DollarLit(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
struct TableState {
    schema: String,
    table_name: String,
    rls_enabled: bool,
    revoked_public: bool,
    revoked_anon: bool,
    revoked_authenticated: bool,
    fields: Vec<ObjectField>,
    source_file: Option<RelativePath>,
}

#[derive(Debug, Clone)]
struct PolicyState {
    name: String,
    commands: RlsPermissions,
    sql_roles: Vec<String>,
    app_roles: Vec<String>,
    source_file: RelativePath,
}

/// Output produced by replaying SQL migration files chronologically.
#[derive(Debug, Default)]
pub struct SqlReplayOutput {
    pub objects: Vec<DiscoveredObject>,
    pub roles: BTreeMap<String, BTreeSet<String>>,
    pub warnings: Vec<ScanWarning>,
    pub scanned_files: usize,
    pub skipped_files: usize,
}

#[derive(Debug, Default)]
struct ReplayState {
    tables: BTreeMap<String, TableState>,
    policies: BTreeMap<(String, String), PolicyState>,
    roles: BTreeMap<String, BTreeSet<String>>,
}

/// Discovers and chronologically replays SQL migration files inside `canonical_root`.
#[must_use]
pub fn scan_sql_migrations(canonical_root: &Path, options: &SqlScanOptions) -> SqlReplayOutput {
    let mut output = SqlReplayOutput::default();
    let mut state = ReplayState::default();
    let mut seen_files: BTreeSet<PathBuf> = BTreeSet::new();

    for dir_rel in &options.migration_dirs {
        let dir_path = match confine_optional_relative_dir(canonical_root, dir_rel) {
            Ok(Some(path)) => path,
            Ok(None) => continue,
            Err(err) => {
                output.warnings.push(ScanWarning {
                    path: Some(dir_rel.clone()),
                    message: err,
                });
                output.skipped_files += 1;
                continue;
            }
        };

        let mut files = collect_migration_files(
            canonical_root,
            &dir_path,
            dir_rel,
            options,
            &mut seen_files,
            &mut output,
        );

        // Lexicographical chronological replay inside each migration directory.
        files.sort_by(|a, b| a.0.cmp(&b.0));

        for (rel_str, file_path) in files {
            let Ok((_, content)) =
                read_confined_file(canonical_root, &file_path, options.max_file_bytes)
            else {
                output.skipped_files += 1;
                output.warnings.push(ScanWarning {
                    path: Some(rel_str),
                    message: "skipped SQL file due to size limit, confinement, or UTF-8 error"
                        .to_owned(),
                });
                continue;
            };

            let Ok(rel_path) = RelativePath::try_from(rel_str.clone()) else {
                output.skipped_files += 1;
                output.warnings.push(ScanWarning {
                    path: Some(rel_str),
                    message: "invalid relative path".to_owned(),
                });
                continue;
            };

            replay_sql_source(&content, &rel_path, &mut state);
            output.scanned_files += 1;
        }
    }

    output.objects = build_discovered_objects(&state);
    output.roles = state.roles;
    output
}

fn collect_migration_files(
    canonical_root: &Path,
    dir_path: &Path,
    dir_rel: &str,
    options: &SqlScanOptions,
    seen_files: &mut BTreeSet<PathBuf>,
    output: &mut SqlReplayOutput,
) -> Vec<(String, PathBuf)> {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let walker = WalkBuilder::new(dir_path)
        .follow_links(false)
        .hidden(false)
        .max_depth(Some(options.max_depth))
        .build();

    for entry_res in walker {
        let entry = match entry_res {
            Ok(e) => e,
            Err(err) => {
                output.warnings.push(ScanWarning {
                    path: Some(dir_rel.to_owned()),
                    message: format!("walk error: {err}"),
                });
                continue;
            }
        };

        let path = entry.path();
        if entry.file_type().is_some_and(|ft| ft.is_dir()) {
            continue;
        }

        let raw_rel = path.strip_prefix(canonical_root).unwrap_or(path);
        if is_excluded_path(raw_rel, &options.exclude) {
            continue;
        }

        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower_name = file_name.to_ascii_lowercase();
        if lower_name == "seed.sql"
            || !Path::new(&lower_name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("sql"))
        {
            continue;
        }

        if is_denied_path(raw_rel) {
            output.skipped_files += 1;
            output.warnings.push(ScanWarning {
                path: Some(raw_rel.display().to_string()),
                message: "SQL path denied by security policy".to_owned(),
            });
            continue;
        }

        let canonical = match confine_existing_path(canonical_root, path) {
            Ok(c) => c,
            Err(err) => {
                output.skipped_files += 1;
                output.warnings.push(ScanWarning {
                    path: Some(raw_rel.display().to_string()),
                    message: err,
                });
                continue;
            }
        };

        let Some(rel_str) = to_forward_slash_rel(canonical_root, &canonical) else {
            output.skipped_files += 1;
            continue;
        };
        if is_denied_path(Path::new(&rel_str)) {
            output.skipped_files += 1;
            output.warnings.push(ScanWarning {
                path: Some(rel_str),
                message: "SQL path denied by security policy".to_owned(),
            });
            continue;
        }
        if seen_files.insert(canonical.clone()) {
            files.push((rel_str, canonical));
        }
    }

    files
}

/// Splits a SQL document into tokenized statements, safely ignoring line comments,
/// nested block comments, single-quoted strings, double-quoted identifiers, and
/// dollar-quoted PL/pgSQL blocks.
#[must_use]
pub fn split_sql_statements(sql: &str) -> Vec<String> {
    let tokens = tokenize_sql(sql);
    split_tokens_by_semicolon(&tokens)
        .into_iter()
        .filter_map(|stmt| {
            let first = stmt.first()?;
            let last = stmt.last()?;
            let slice = sql.get(first.start..last.end)?.trim();
            if slice.is_empty() {
                None
            } else {
                Some(slice.to_owned())
            }
        })
        .collect()
}

fn replay_sql_source(sql: &str, source_file: &RelativePath, state: &mut ReplayState) {
    let tokens = tokenize_sql(sql);
    for stmt in split_tokens_by_semicolon(&tokens) {
        if stmt.is_empty() {
            continue;
        }
        replay_statement(sql, stmt, source_file, state);
    }
}

fn replay_statement(
    sql: &str,
    stmt: &[Token],
    source_file: &RelativePath,
    state: &mut ReplayState,
) {
    if stmt[0].is_word("CREATE") {
        let mut idx = 1;
        if idx < stmt.len()
            && (stmt[idx].is_word("UNLOGGED")
                || stmt[idx].is_word("GLOBAL")
                || stmt[idx].is_word("LOCAL"))
        {
            idx += 1;
        }
        if idx < stmt.len() && (stmt[idx].is_word("TEMP") || stmt[idx].is_word("TEMPORARY")) {
            // Skip temporary tables.
            return;
        }
        if idx < stmt.len() && stmt[idx].is_word("TABLE") {
            handle_create_table(sql, &stmt[idx + 1..], source_file, state);
        } else if idx < stmt.len() && stmt[idx].is_word("POLICY") {
            handle_create_policy(&stmt[idx + 1..], source_file, state);
        } else if idx < stmt.len() && stmt[idx].is_word("TYPE") {
            handle_create_type(&stmt[idx + 1..], source_file, state);
        }
    } else if stmt[0].is_word("ALTER") {
        if stmt.get(1).is_some_and(|t| t.is_word("TABLE")) {
            handle_alter_table(sql, &stmt[2..], state);
        } else if stmt.get(1).is_some_and(|t| t.is_word("TYPE")) {
            handle_alter_type(&stmt[2..], source_file, state);
        }
    } else if stmt[0].is_word("DROP") {
        if stmt.get(1).is_some_and(|t| t.is_word("TABLE")) {
            handle_drop_table(&stmt[2..], state);
        } else if stmt.get(1).is_some_and(|t| t.is_word("POLICY")) {
            handle_drop_policy(&stmt[2..], state);
        }
    } else if stmt[0].is_word("DO") {
        handle_do_block(stmt, source_file, state);
    } else if stmt[0].is_word("REVOKE") {
        handle_revoke(stmt, source_file, state);
    }
}

fn handle_revoke(stmt: &[Token], source_file: &RelativePath, state: &mut ReplayState) {
    let Some(on_pos) = stmt.iter().position(|t| t.is_word("ON")) else {
        return;
    };
    let Some(from_pos) = stmt[on_pos + 1..].iter().position(|t| t.is_word("FROM")) else {
        return;
    };
    let from_idx = on_pos + 1 + from_pos;
    let mut target_idx = on_pos + 1;
    if stmt.get(target_idx).is_some_and(|t| t.is_word("TABLE")) {
        target_idx += 1;
    }
    if target_idx >= from_idx {
        return;
    }
    // Skip `REVOKE ... ON ALL TABLES IN SCHEMA ...` — only match explicit table targets.
    if stmt.get(target_idx).is_some_and(|t| t.is_word("ALL")) {
        return;
    }
    let Some((schema, table_name, _)) = parse_qualified_name(stmt, target_idx) else {
        return;
    };
    if is_internal_schema(&schema) {
        return;
    }
    let table_key = make_table_key(&schema, &table_name);
    let Some(table) = state.tables.get_mut(&table_key) else {
        return;
    };

    for role_tok in &stmt[from_idx + 1..] {
        let Some(role) = role_tok.ident_value() else {
            continue;
        };
        if role.eq_ignore_ascii_case("PUBLIC") {
            table.revoked_public = true;
        } else if role.eq_ignore_ascii_case("anon") {
            table.revoked_anon = true;
        } else if role.eq_ignore_ascii_case("authenticated") {
            table.revoked_authenticated = true;
        }
        if table.source_file.is_none() {
            table.source_file = Some(source_file.clone());
        }
    }
}

#[derive(Debug, Clone)]
struct ForeachTarget {
    schema: Option<String>,
    table_name: String,
}

fn handle_do_block(stmt: &[Token], source_file: &RelativePath, state: &mut ReplayState) {
    let mut idx = 1;
    if stmt.get(idx).is_some_and(|t| t.is_word("LANGUAGE")) {
        idx += 2;
    }
    let Some(body) = stmt.get(idx).and_then(Token::string_value) else {
        return;
    };

    let body_tokens = tokenize_sql(body);
    let mut i = 0;
    while i < body_tokens.len() {
        if let Some((loop_var, targets, loop_body, next_idx)) = parse_foreach_loop(&body_tokens, i)
        {
            replay_foreach_loop(body, &loop_var, &targets, loop_body, source_file, state);
            i = next_idx;
        } else {
            i += 1;
        }
    }
}

fn parse_foreach_loop(
    tokens: &[Token],
    start: usize,
) -> Option<(String, Vec<ForeachTarget>, &[Token], usize)> {
    if !tokens.get(start)?.is_word("FOREACH") {
        return None;
    }
    let loop_var = tokens.get(start + 1)?.ident_value()?;
    if !tokens.get(start + 2)?.is_word("IN") || !tokens.get(start + 3)?.is_word("ARRAY") {
        return None;
    }
    let mut idx = start + 4;
    if !tokens.get(idx)?.is_word("ARRAY") || !tokens.get(idx + 1)?.is_symbol('[') {
        return None;
    }
    let open_bracket = idx + 1;
    let close_bracket = find_matching_bracket(tokens, open_bracket)?;
    let mut targets = Vec::new();
    for item in split_top_level_commas(&tokens[open_bracket + 1..close_bracket]) {
        if let Some(target) = parse_foreach_target(item) {
            targets.push(target);
        }
    }
    idx = skip_optional_array_cast(tokens, close_bracket + 1);
    if !tokens.get(idx)?.is_word("LOOP") {
        return None;
    }
    let loop_body_start = idx + 1;
    let end_loop_idx = find_matching_end_loop(tokens, loop_body_start)?;
    Some((
        loop_var.to_owned(),
        targets,
        &tokens[loop_body_start..end_loop_idx],
        end_loop_idx + 2,
    ))
}

fn parse_foreach_target(item: &[Token]) -> Option<ForeachTarget> {
    let first = item.first()?;
    if let Some(raw) = first.string_value() {
        return split_schema_table(raw);
    }
    let first_ident = first.ident_value()?;
    if item.get(1).is_some_and(|t| t.is_symbol('.')) {
        let second_ident = item.get(2)?.ident_value()?;
        return Some(ForeachTarget {
            schema: (!first_ident.is_empty()).then(|| first_ident.to_owned()),
            table_name: second_ident.to_owned(),
        });
    }
    Some(ForeachTarget {
        schema: None,
        table_name: first_ident.to_owned(),
    })
}

fn split_schema_table(raw: &str) -> Option<ForeachTarget> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((schema_part, table_part)) = trimmed.split_once('.') {
        let schema = strip_ident_quotes(schema_part);
        let table_name = strip_ident_quotes(table_part);
        if table_name.is_empty() {
            return None;
        }
        Some(ForeachTarget {
            schema: (!schema.is_empty()).then_some(schema),
            table_name,
        })
    } else {
        let table_name = strip_ident_quotes(trimmed);
        if table_name.is_empty() {
            return None;
        }
        Some(ForeachTarget {
            schema: None,
            table_name,
        })
    }
}

fn strip_ident_quotes(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        inner.replace("\"\"", "\"")
    } else {
        trimmed.to_owned()
    }
}

fn skip_optional_array_cast(tokens: &[Token], start: usize) -> usize {
    let idx = skip_optional_type_cast(tokens, start);
    if tokens.get(idx).is_some_and(|t| t.is_symbol('['))
        && tokens.get(idx + 1).is_some_and(|t| t.is_symbol(']'))
    {
        idx + 2
    } else {
        idx
    }
}

fn find_matching_end_loop(tokens: &[Token], start: usize) -> Option<usize> {
    let mut depth = 1usize;
    let mut i = start;
    while i < tokens.len() {
        if tokens[i].is_word("END") && tokens.get(i + 1).is_some_and(|t| t.is_word("LOOP")) {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(i);
            }
            i += 2;
            continue;
        }
        if tokens[i].is_word("LOOP") {
            depth += 1;
        }
        i += 1;
    }
    None
}

fn replay_foreach_loop(
    body: &str,
    loop_var: &str,
    targets: &[ForeachTarget],
    loop_body: &[Token],
    source_file: &RelativePath,
    state: &mut ReplayState,
) {
    let loop_stmts = split_tokens_by_semicolon(loop_body);
    for target in targets {
        let mut dyn_pol_idx = 0usize;
        for inner_stmt in &loop_stmts {
            if inner_stmt.is_empty() {
                continue;
            }
            if let Some((template, fmt_args)) = parse_execute_format(inner_stmt) {
                let concrete =
                    format_sql_template(template, &fmt_args, loop_var, target, &mut dyn_pol_idx);
                replay_dynamic_sql(&concrete, source_file, state);
            } else if inner_stmt[0].is_word("ALTER")
                && inner_stmt.get(1).is_some_and(|t| t.is_word("TABLE"))
            {
                apply_plain_loop_alter_rls(&inner_stmt[2..], loop_var, target, state);
            } else if inner_stmt[0].is_word("CREATE")
                && inner_stmt.get(1).is_some_and(|t| t.is_word("POLICY"))
            {
                if let (Some(first), Some(last)) = (inner_stmt.first(), inner_stmt.last()) {
                    if let Some(slice) = body.get(first.start..last.end) {
                        let replaced =
                            replace_plain_loop_policy(slice, loop_var, target, &mut dyn_pol_idx);
                        replay_dynamic_sql(&replaced, source_file, state);
                    }
                }
            }
        }
    }
}

fn parse_execute_format(stmt: &[Token]) -> Option<(&str, Vec<&[Token]>)> {
    if !stmt.first()?.is_word("EXECUTE") {
        return None;
    }
    let mut idx = 1;
    if stmt.get(idx).is_some_and(|t| t.is_word("pg_catalog"))
        && stmt.get(idx + 1).is_some_and(|t| t.is_symbol('.'))
    {
        idx += 2;
    }
    if !stmt.get(idx)?.is_word("FORMAT") || !stmt.get(idx + 1)?.is_symbol('(') {
        return None;
    }
    let close_idx = find_matching_paren(stmt, idx + 1)?;
    let args = split_top_level_commas(&stmt[idx + 2..close_idx]);
    let template = args.first()?.first()?.string_value()?;
    if args.first()?.len() != 1 {
        return None;
    }
    Some((template, args[1..].to_vec()))
}

fn format_sql_template(
    template: &str,
    fmt_args: &[&[Token]],
    loop_var: &str,
    target: &ForeachTarget,
    dyn_pol_idx: &mut usize,
) -> String {
    let bytes = template.as_bytes();
    let mut out = String::with_capacity(template.len());
    let mut i = 0usize;
    let mut next_arg_idx = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'%' {
            if bytes.get(i + 1) == Some(&b'%') {
                out.push('%');
                i += 2;
                continue;
            }
            if let Some((pos_idx, spec, next_i)) = parse_format_specifier(bytes, i) {
                let arg_idx = if let Some(p) = pos_idx {
                    p
                } else {
                    let cur = next_arg_idx;
                    next_arg_idx += 1;
                    cur
                };
                let arg_tokens = fmt_args.get(arg_idx).copied().unwrap_or(&[]);
                let is_policy_name = ends_with_sql_keyword(&out, "POLICY");
                let schema_prefixed = out.trim_end().ends_with('.');
                let rendered = render_format_specifier(
                    spec,
                    arg_tokens,
                    loop_var,
                    target,
                    is_policy_name,
                    schema_prefixed,
                    dyn_pol_idx,
                );
                out.push_str(&rendered);
                i = next_i;
                continue;
            }
        }
        let ch = template[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn render_format_specifier(
    spec: u8,
    arg_tokens: &[Token],
    loop_var: &str,
    target: &ForeachTarget,
    is_policy_name: bool,
    schema_prefixed: bool,
    dyn_pol_idx: &mut usize,
) -> String {
    let evaluated = eval_format_arg(arg_tokens, loop_var, &target.table_name);
    match spec {
        b'I' => match evaluated {
            Some((val, false)) => format_ident(&val),
            None if is_policy_name => {
                let idx = *dyn_pol_idx;
                *dyn_pol_idx += 1;
                format_ident(&format!("{}_dyn_pol_{idx}", target.table_name))
            }
            Some((_, true)) | None => {
                if !schema_prefixed {
                    if let Some(schema) = &target.schema {
                        return format!(
                            "{}.{}",
                            format_ident(schema),
                            format_ident(&target.table_name)
                        );
                    }
                }
                format_ident(&target.table_name)
            }
        },
        b'L' => match evaluated {
            Some((val, _)) => format!("'{}'", val.replace('\'', "''")),
            None => "''".to_owned(),
        },
        _ => match evaluated {
            Some((val, _)) => val,
            None => target.table_name.clone(),
        },
    }
}

fn parse_format_specifier(bytes: &[u8], start: usize) -> Option<(Option<usize>, u8, usize)> {
    let mut i = start + 1;
    let digit_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let pos_idx = if i > digit_start && bytes.get(i) == Some(&b'$') {
        let num_str = std::str::from_utf8(&bytes[digit_start..i]).ok()?;
        let one_based = num_str.parse::<usize>().ok()?;
        i += 1;
        Some(one_based.checked_sub(1)?)
    } else {
        i = digit_start;
        None
    };
    let spec = *bytes.get(i)?;
    if matches!(spec, b'I' | b's' | b'L') {
        Some((pos_idx, spec, i + 1))
    } else {
        None
    }
}

fn eval_format_arg(arg: &[Token], loop_var: &str, table_name: &str) -> Option<(String, bool)> {
    let parts = split_concat_operator(arg);
    if parts.is_empty() {
        return None;
    }
    if parts.len() == 1 && is_table_var_expr(parts[0], loop_var) {
        return Some((table_name.to_owned(), true));
    }
    let mut out = String::new();
    for part in parts {
        if is_table_var_expr(part, loop_var) {
            out.push_str(table_name);
        } else if part.len() == 1 {
            out.push_str(part[0].string_value()?);
        } else {
            return None;
        }
    }
    Some((out, false))
}

fn split_concat_operator(tokens: &[Token]) -> Vec<&[Token]> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < tokens.len() {
        if tokens[i].is_symbol('(') || tokens[i].is_symbol('[') {
            depth += 1;
        } else if tokens[i].is_symbol(')') || tokens[i].is_symbol(']') {
            depth = depth.saturating_sub(1);
        } else if depth == 0
            && tokens[i].is_symbol('|')
            && tokens.get(i + 1).is_some_and(|t| t.is_symbol('|'))
        {
            if i > start {
                parts.push(&tokens[start..i]);
            }
            i += 2;
            start = i;
            continue;
        }
        i += 1;
    }
    if start < tokens.len() {
        parts.push(&tokens[start..]);
    }
    parts
}

fn is_table_var_expr(tokens: &[Token], loop_var: &str) -> bool {
    if tokens.len() == 1 {
        return tokens[0]
            .ident_value()
            .is_some_and(|id| id.eq_ignore_ascii_case(loop_var));
    }
    tokens.len() == 4
        && tokens[0].is_word("QUOTE_IDENT")
        && tokens[1].is_symbol('(')
        && tokens[2]
            .ident_value()
            .is_some_and(|id| id.eq_ignore_ascii_case(loop_var))
        && tokens[3].is_symbol(')')
}

fn replay_dynamic_sql(sql: &str, source_file: &RelativePath, state: &mut ReplayState) {
    let tokens = tokenize_sql(sql);
    for stmt in split_tokens_by_semicolon(&tokens) {
        if stmt.len() < 2 {
            continue;
        }
        if stmt[0].is_word("CREATE") && stmt[1].is_word("POLICY") {
            handle_create_policy(&stmt[2..], source_file, state);
        } else if stmt[0].is_word("ALTER") && stmt[1].is_word("TABLE") {
            handle_alter_table_rls_only(&stmt[2..], state);
        }
    }
}

fn handle_alter_table_rls_only(tokens: &[Token], state: &mut ReplayState) {
    let mut idx = 0;
    if tokens.get(idx).is_some_and(|t| t.is_word("IF"))
        && tokens.get(idx + 1).is_some_and(|t| t.is_word("EXISTS"))
    {
        idx += 2;
    }
    if tokens.get(idx).is_some_and(|t| t.is_word("ONLY")) {
        idx += 1;
    }

    let Some((schema, table_name, next_idx)) = parse_qualified_name(tokens, idx) else {
        return;
    };
    if is_internal_schema(&schema) {
        return;
    }

    let table_key = make_table_key(&schema, &table_name);
    for action in split_top_level_commas(&tokens[next_idx..]) {
        if let Some(enabled) = parse_rls_toggle_action(action) {
            if let Some(table) = state.tables.get_mut(&table_key) {
                table.rls_enabled = enabled;
            }
        }
    }
}

fn parse_rls_toggle_action(action: &[Token]) -> Option<bool> {
    if action.get(1).is_some_and(|t| t.is_word("ROW"))
        && action.get(2).is_some_and(|t| t.is_word("LEVEL"))
        && action.get(3).is_some_and(|t| t.is_word("SECURITY"))
    {
        if action[0].is_word("ENABLE") {
            return Some(true);
        }
        if action[0].is_word("DISABLE") {
            return Some(false);
        }
    }
    None
}

fn apply_plain_loop_alter_rls(
    tokens: &[Token],
    loop_var: &str,
    target: &ForeachTarget,
    state: &mut ReplayState,
) {
    let mut idx = 0;
    if tokens.get(idx).is_some_and(|t| t.is_word("IF"))
        && tokens.get(idx + 1).is_some_and(|t| t.is_word("EXISTS"))
    {
        idx += 2;
    }
    if tokens.get(idx).is_some_and(|t| t.is_word("ONLY")) {
        idx += 1;
    }

    let (schema, next_idx) = if let Some(s) = tokens.get(idx).and_then(Token::ident_value) {
        if tokens.get(idx + 1).is_some_and(|t| t.is_symbol('.')) {
            (Some(s), idx + 2)
        } else {
            (None, idx)
        }
    } else {
        (None, idx)
    };

    let after_target = if tokens.get(next_idx).is_some_and(|t| t.is_symbol('%'))
        && tokens.get(next_idx + 1).is_some_and(|t| t.is_word("I"))
    {
        next_idx + 2
    } else if tokens
        .get(next_idx)
        .and_then(Token::ident_value)
        .is_some_and(|id| id.eq_ignore_ascii_case(loop_var))
    {
        next_idx + 1
    } else {
        return;
    };

    let effective_schema = schema.or(target.schema.as_deref()).unwrap_or("public");
    if is_internal_schema(effective_schema) {
        return;
    }
    let table_key = make_table_key(effective_schema, &target.table_name);
    for action in split_top_level_commas(&tokens[after_target..]) {
        if let Some(enabled) = parse_rls_toggle_action(action) {
            if let Some(table) = state.tables.get_mut(&table_key) {
                table.rls_enabled = enabled;
            }
        }
    }
}

fn replace_plain_loop_policy(
    slice: &str,
    loop_var: &str,
    target: &ForeachTarget,
    dyn_pol_idx: &mut usize,
) -> String {
    let mut rendered = format_sql_template(slice, &[], loop_var, target, dyn_pol_idx);
    let tokens = tokenize_sql(&rendered);
    if tokens.len() >= 5 && tokens[0].is_word("CREATE") && tokens[1].is_word("POLICY") {
        let on_idx = tokens.iter().position(|t| t.is_word("ON"));
        if let Some(on_pos) = on_idx {
            let target_pos = if tokens.get(on_pos + 2).is_some_and(|t| t.is_symbol('.')) {
                on_pos + 3
            } else {
                on_pos + 1
            };
            if let Some(tok) = tokens.get(target_pos) {
                if tok
                    .ident_value()
                    .is_some_and(|id| id.eq_ignore_ascii_case(loop_var))
                {
                    let replacement = if target_pos == on_pos + 1 {
                        if let Some(schema) = &target.schema {
                            format!(
                                "{}.{}",
                                format_ident(schema),
                                format_ident(&target.table_name)
                            )
                        } else {
                            format_ident(&target.table_name)
                        }
                    } else {
                        format_ident(&target.table_name)
                    };
                    rendered.replace_range(tok.start..tok.end, &replacement);
                }
            }
        }
    }
    rendered
}

fn format_ident(ident: &str) -> String {
    let mut chars = ident.chars();
    let is_plain = chars.next().is_some_and(|first| {
        (first.is_ascii_alphabetic() || first == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    });
    if is_plain {
        ident.to_owned()
    } else {
        format!("\"{}\"", ident.replace('"', "\"\""))
    }
}

fn ends_with_sql_keyword(s: &str, keyword_upper: &str) -> bool {
    let trimmed = s.trim_end();
    let Some(pos) = trimmed.len().checked_sub(keyword_upper.len()) else {
        return false;
    };
    if !trimmed.is_char_boundary(pos) {
        return false;
    }
    let (before, tail) = trimmed.split_at(pos);
    tail.eq_ignore_ascii_case(keyword_upper)
        && before
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
}

fn handle_create_table(
    sql: &str,
    tokens: &[Token],
    source_file: &RelativePath,
    state: &mut ReplayState,
) {
    let mut idx = 0;
    let mut if_not_exists = false;
    if tokens.get(idx).is_some_and(|t| t.is_word("IF"))
        && tokens.get(idx + 1).is_some_and(|t| t.is_word("NOT"))
        && tokens.get(idx + 2).is_some_and(|t| t.is_word("EXISTS"))
    {
        if_not_exists = true;
        idx += 3;
    }

    let Some((schema, table_name, next_idx)) = parse_qualified_name(tokens, idx) else {
        return;
    };
    if is_internal_schema(&schema) {
        return;
    }

    let table_key = make_table_key(&schema, &table_name);
    if if_not_exists && state.tables.contains_key(&table_key) {
        return;
    }

    let Some(open_rel) = tokens
        .get(next_idx)
        .is_some_and(|t| t.is_symbol('('))
        .then_some(next_idx)
    else {
        return;
    };
    let Some(close_idx) = find_matching_paren(tokens, open_rel) else {
        return;
    };

    let body = &tokens[open_rel + 1..close_idx];
    let mut fields = Vec::new();
    for item in split_top_level_commas(body) {
        if let Some(field) = parse_column_definition(sql, item) {
            fields.push(field);
        }
    }

    state.tables.insert(
        table_key,
        TableState {
            schema,
            table_name,
            rls_enabled: false,
            revoked_public: false,
            revoked_anon: false,
            revoked_authenticated: false,
            fields,
            source_file: Some(source_file.clone()),
        },
    );
}

fn handle_alter_table(sql: &str, tokens: &[Token], state: &mut ReplayState) {
    let mut idx = 0;
    if tokens.get(idx).is_some_and(|t| t.is_word("IF"))
        && tokens.get(idx + 1).is_some_and(|t| t.is_word("EXISTS"))
    {
        idx += 2;
    }
    if tokens.get(idx).is_some_and(|t| t.is_word("ONLY")) {
        idx += 1;
    }

    let Some((schema, table_name, next_idx)) = parse_qualified_name(tokens, idx) else {
        return;
    };
    if is_internal_schema(&schema) {
        return;
    }

    let mut current_key = make_table_key(&schema, &table_name);
    for action in split_top_level_commas(&tokens[next_idx..]) {
        apply_alter_table_action(sql, action, &mut current_key, state);
    }
}

fn apply_alter_table_action(
    sql: &str,
    action: &[Token],
    current_key: &mut String,
    state: &mut ReplayState,
) {
    if action.is_empty() {
        return;
    }
    if action[0].is_word("ENABLE")
        && action.get(1).is_some_and(|t| t.is_word("ROW"))
        && action.get(2).is_some_and(|t| t.is_word("LEVEL"))
        && action.get(3).is_some_and(|t| t.is_word("SECURITY"))
    {
        if let Some(table) = state.tables.get_mut(current_key.as_str()) {
            table.rls_enabled = true;
        }
    } else if action[0].is_word("DISABLE")
        && action.get(1).is_some_and(|t| t.is_word("ROW"))
        && action.get(2).is_some_and(|t| t.is_word("LEVEL"))
        && action.get(3).is_some_and(|t| t.is_word("SECURITY"))
    {
        if let Some(table) = state.tables.get_mut(current_key.as_str()) {
            table.rls_enabled = false;
        }
    } else if action[0].is_word("ADD") {
        apply_alter_add_column(sql, &action[1..], current_key, state);
    } else if action[0].is_word("DROP") {
        apply_alter_drop_column(&action[1..], current_key, state);
    } else if action[0].is_word("RENAME") {
        apply_alter_rename(&action[1..], current_key, state);
    }
}

fn apply_alter_add_column(sql: &str, rest: &[Token], current_key: &str, state: &mut ReplayState) {
    if is_non_column_constraint_keyword(rest.first()) {
        return;
    }
    let mut a_idx = usize::from(rest.first().is_some_and(|t| t.is_word("COLUMN")));
    let mut if_not_exists = false;
    if rest.get(a_idx).is_some_and(|t| t.is_word("IF"))
        && rest.get(a_idx + 1).is_some_and(|t| t.is_word("NOT"))
        && rest.get(a_idx + 2).is_some_and(|t| t.is_word("EXISTS"))
    {
        if_not_exists = true;
        a_idx += 3;
    }
    let Some(field) = parse_column_definition(sql, &rest[a_idx..]) else {
        return;
    };
    if let Some(table) = state.tables.get_mut(current_key) {
        if let Some(existing) = table
            .fields
            .iter_mut()
            .find(|f| f.name.eq_ignore_ascii_case(&field.name))
        {
            if !if_not_exists {
                *existing = field;
            }
        } else {
            table.fields.push(field);
        }
    }
}

fn apply_alter_drop_column(rest: &[Token], current_key: &str, state: &mut ReplayState) {
    if is_non_column_constraint_keyword(rest.first()) {
        return;
    }
    let mut a_idx = usize::from(rest.first().is_some_and(|t| t.is_word("COLUMN")));
    if rest.get(a_idx).is_some_and(|t| t.is_word("IF"))
        && rest.get(a_idx + 1).is_some_and(|t| t.is_word("EXISTS"))
    {
        a_idx += 2;
    }
    if let Some(col_name) = rest.get(a_idx).and_then(Token::ident_value) {
        if let Some(table) = state.tables.get_mut(current_key) {
            table
                .fields
                .retain(|f| !f.name.eq_ignore_ascii_case(col_name));
        }
    }
}

fn apply_alter_rename(rest: &[Token], current_key: &mut String, state: &mut ReplayState) {
    if rest.first().is_some_and(|t| t.is_word("TO")) {
        if let Some(new_name) = rest.get(1).and_then(Token::ident_value) {
            if let Some(mut table) = state.tables.remove(current_key.as_str()) {
                let new_key = make_table_key(&table.schema, new_name);
                new_name.clone_into(&mut table.table_name);
                state.tables.insert(new_key.clone(), table);

                // Move any existing policies referencing the renamed table.
                let old_policies: Vec<((String, String), PolicyState)> = state
                    .policies
                    .iter()
                    .filter(|((tk, _), _)| tk == current_key.as_str())
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                for (old_k, policy) in old_policies {
                    state.policies.remove(&old_k);
                    state.policies.insert((new_key.clone(), old_k.1), policy);
                }
                *current_key = new_key;
            }
        }
    } else {
        let a_idx = usize::from(rest.first().is_some_and(|t| t.is_word("COLUMN")));
        if let (Some(old_col), true, Some(new_col)) = (
            rest.get(a_idx).and_then(Token::ident_value),
            rest.get(a_idx + 1).is_some_and(|t| t.is_word("TO")),
            rest.get(a_idx + 2).and_then(Token::ident_value),
        ) {
            if let Some(table) = state.tables.get_mut(current_key.as_str()) {
                if let Some(field) = table
                    .fields
                    .iter_mut()
                    .find(|f| f.name.eq_ignore_ascii_case(old_col))
                {
                    new_col.clone_into(&mut field.name);
                }
            }
        }
    }
}

fn handle_drop_table(tokens: &[Token], state: &mut ReplayState) {
    let mut idx = 0;
    if tokens.get(idx).is_some_and(|t| t.is_word("IF"))
        && tokens.get(idx + 1).is_some_and(|t| t.is_word("EXISTS"))
    {
        idx += 2;
    }

    for item in split_top_level_commas(&tokens[idx..]) {
        if let Some((schema, table_name, _)) = parse_qualified_name(item, 0) {
            let table_key = make_table_key(&schema, &table_name);
            state.tables.remove(&table_key);
            state.policies.retain(|(tk, _), _| tk != &table_key);
        }
    }
}

fn handle_create_policy(tokens: &[Token], source_file: &RelativePath, state: &mut ReplayState) {
    let Some(policy_name) = tokens.first().and_then(Token::ident_value) else {
        return;
    };
    let mut idx = 1;
    if !tokens.get(idx).is_some_and(|t| t.is_word("ON")) {
        return;
    }
    idx += 1;

    let Some((schema, table_name, next_idx)) = parse_qualified_name(tokens, idx) else {
        return;
    };
    idx = next_idx;
    if is_internal_schema(&schema) {
        return;
    }

    let mut parsed = ParsedPolicyClauses::default();
    parse_policy_clauses(&tokens[idx..], &mut parsed);

    if parsed.sql_roles.is_empty() {
        if parsed.detected_sql_roles.is_empty() {
            parsed.sql_roles.push("public".to_owned());
        } else {
            parsed.sql_roles.extend(parsed.detected_sql_roles);
        }
    }
    parsed.sql_roles.sort();
    parsed.sql_roles.dedup();

    for role in &parsed.app_roles {
        state
            .roles
            .entry(role.clone())
            .or_default()
            .insert(format!("sql:policy:{table_name}"));
    }

    let table_key = make_table_key(&schema, &table_name);
    let policy_key = (table_key, policy_name.to_ascii_lowercase());
    state.policies.insert(
        policy_key,
        PolicyState {
            name: policy_name.to_owned(),
            commands: parsed.commands,
            sql_roles: parsed.sql_roles,
            app_roles: parsed.app_roles.into_iter().collect(),
            source_file: source_file.clone(),
        },
    );
}

struct ParsedPolicyClauses {
    commands: RlsPermissions,
    sql_roles: Vec<String>,
    app_roles: BTreeSet<String>,
    detected_sql_roles: BTreeSet<String>,
}

impl Default for ParsedPolicyClauses {
    fn default() -> Self {
        Self {
            commands: RlsPermissions {
                read: true,
                create: true,
                update: true,
                delete: true,
            },
            sql_roles: Vec::new(),
            app_roles: BTreeSet::new(),
            detected_sql_roles: BTreeSet::new(),
        }
    }
}

fn parse_policy_clauses(tokens: &[Token], out: &mut ParsedPolicyClauses) {
    let mut idx = 0;
    while idx < tokens.len() {
        if tokens[idx].is_word("AS") {
            idx += 2;
        } else if tokens[idx].is_word("FOR") {
            if let Some(cmd_tok) = tokens.get(idx + 1) {
                out.commands = parse_policy_command(cmd_tok);
            }
            idx += 2;
        } else if tokens[idx].is_word("TO") {
            idx += 1;
            while idx < tokens.len()
                && !tokens[idx].is_word("USING")
                && !tokens[idx].is_word("WITH")
            {
                if let Some(role) = tokens[idx].ident_value() {
                    out.sql_roles.push(role.to_ascii_lowercase());
                }
                idx += 1;
            }
        } else if tokens[idx].is_word("USING") {
            idx = consume_policy_expr(tokens, idx + 1, out);
        } else if tokens[idx].is_word("WITH")
            && tokens.get(idx + 1).is_some_and(|t| t.is_word("CHECK"))
        {
            idx = consume_policy_expr(tokens, idx + 2, out);
        } else {
            idx += 1;
        }
    }
}

fn consume_policy_expr(tokens: &[Token], paren_idx: usize, out: &mut ParsedPolicyClauses) -> usize {
    if tokens.get(paren_idx).is_some_and(|t| t.is_symbol('(')) {
        if let Some(close_idx) = find_matching_paren(tokens, paren_idx) {
            extract_roles_from_expr(
                &tokens[paren_idx + 1..close_idx],
                &mut out.app_roles,
                &mut out.detected_sql_roles,
            );
            return close_idx + 1;
        }
    }
    paren_idx + 1
}

fn handle_drop_policy(tokens: &[Token], state: &mut ReplayState) {
    let mut idx = 0;
    if tokens.get(idx).is_some_and(|t| t.is_word("IF"))
        && tokens.get(idx + 1).is_some_and(|t| t.is_word("EXISTS"))
    {
        idx += 2;
    }

    let Some(policy_name) = tokens.get(idx).and_then(Token::ident_value) else {
        return;
    };
    idx += 1;
    if !tokens.get(idx).is_some_and(|t| t.is_word("ON")) {
        return;
    }
    idx += 1;
    let Some((schema, table_name, _)) = parse_qualified_name(tokens, idx) else {
        return;
    };

    let table_key = make_table_key(&schema, &table_name);
    state
        .policies
        .remove(&(table_key, policy_name.to_ascii_lowercase()));
}

fn handle_create_type(tokens: &[Token], source_file: &RelativePath, state: &mut ReplayState) {
    let Some((_schema, type_name, next_idx)) = parse_qualified_name(tokens, 0) else {
        return;
    };
    if !contains_role_word(&type_name) {
        return;
    }
    let idx = next_idx;
    if !tokens.get(idx).is_some_and(|t| t.is_word("AS"))
        || !tokens.get(idx + 1).is_some_and(|t| t.is_word("ENUM"))
        || !tokens.get(idx + 2).is_some_and(|t| t.is_symbol('('))
    {
        return;
    }
    let Some(close_idx) = find_matching_paren(tokens, idx + 2) else {
        return;
    };

    let source_tag = format!("sql:enum:{type_name} ({})", source_file.as_str());
    for item in split_top_level_commas(&tokens[idx + 3..close_idx]) {
        if let Some(val) = item.first().and_then(Token::string_value) {
            record_candidate_role(val, &source_tag, &mut state.roles);
        }
    }
}

fn handle_alter_type(tokens: &[Token], source_file: &RelativePath, state: &mut ReplayState) {
    let Some((_schema, type_name, mut idx)) = parse_qualified_name(tokens, 0) else {
        return;
    };
    if !contains_role_word(&type_name) {
        return;
    }
    if !tokens.get(idx).is_some_and(|t| t.is_word("ADD"))
        || !tokens.get(idx + 1).is_some_and(|t| t.is_word("VALUE"))
    {
        return;
    }
    idx += 2;
    if tokens.get(idx).is_some_and(|t| t.is_word("IF"))
        && tokens.get(idx + 1).is_some_and(|t| t.is_word("NOT"))
        && tokens.get(idx + 2).is_some_and(|t| t.is_word("EXISTS"))
    {
        idx += 3;
    }
    if let Some(val) = tokens.get(idx).and_then(Token::string_value) {
        let source_tag = format!("sql:enum:{type_name} ({})", source_file.as_str());
        record_candidate_role(val, &source_tag, &mut state.roles);
    }
}

fn record_candidate_role(
    raw: &str,
    source_tag: &str,
    roles: &mut BTreeMap<String, BTreeSet<String>>,
) {
    let normalized = raw.trim().to_ascii_lowercase();
    if is_valid_role_candidate(&normalized) && !is_sql_builtin_role(&normalized) {
        roles
            .entry(normalized)
            .or_default()
            .insert(source_tag.to_owned());
    }
}

fn parse_policy_command(token: &Token) -> RlsPermissions {
    if token.is_word("SELECT") {
        RlsPermissions {
            read: true,
            ..RlsPermissions::default()
        }
    } else if token.is_word("INSERT") {
        RlsPermissions {
            create: true,
            ..RlsPermissions::default()
        }
    } else if token.is_word("UPDATE") {
        RlsPermissions {
            update: true,
            ..RlsPermissions::default()
        }
    } else if token.is_word("DELETE") {
        RlsPermissions {
            delete: true,
            ..RlsPermissions::default()
        }
    } else {
        RlsPermissions {
            read: true,
            create: true,
            update: true,
            delete: true,
        }
    }
}

fn extract_roles_from_expr(
    tokens: &[Token],
    app_roles: &mut BTreeSet<String>,
    detected_sql_roles: &mut BTreeSet<String>,
) {
    let mut i = 0;
    while i < tokens.len() {
        // Function calls like `has_role(...)`, `atteint_role(...)`, `foo_role(...)`, `foo_roles(...)`.
        if let Some(fn_name) = tokens[i].ident_value() {
            if tokens.get(i + 1).is_some_and(|t| t.is_symbol('(')) {
                let lower = fn_name.to_ascii_lowercase();
                if let Some(close_idx) = find_matching_paren(tokens, i + 1) {
                    let args = &tokens[i + 2..close_idx];
                    if is_role_helper_function(&lower) {
                        extract_string_literals(args, app_roles, detected_sql_roles);
                    } else if lower == "role" {
                        // Pattern: `auth.role() = 'authenticated'` or `auth.role() = 'service_role'`.
                        if let Some(next_tok) = tokens.get(close_idx + 1) {
                            if next_tok.is_symbol('=') {
                                if let Some(lit) =
                                    tokens.get(close_idx + 2).and_then(Token::string_value)
                                {
                                    let val = lit.trim().to_ascii_lowercase();
                                    if is_sql_builtin_role(&val) {
                                        detected_sql_roles.insert(val);
                                    }
                                }
                            }
                        }
                    } else {
                        extract_roles_from_expr(args, app_roles, detected_sql_roles);
                    }
                    i = close_idx + 1;
                    continue;
                }
            }
        }

        if let Some(next_i) = try_extract_role_comparison(tokens, i, app_roles, detected_sql_roles)
        {
            i = next_i;
            continue;
        }

        i += 1;
    }
}

fn try_extract_role_comparison(
    tokens: &[Token],
    i: usize,
    app_roles: &mut BTreeSet<String>,
    detected_sql_roles: &mut BTreeSet<String>,
) -> Option<usize> {
    if tokens[i]
        .ident_value()
        .is_some_and(|id| id.eq_ignore_ascii_case("role"))
        && !tokens.get(i + 1).is_some_and(|t| t.is_symbol('('))
    {
        let op_idx = skip_optional_type_cast(tokens, i + 1);
        let op = tokens.get(op_idx)?;
        if op.is_symbol('=') {
            // Reject `!=` or `<>`.
            let prev_is_neg = op_idx > 0
                && (tokens[op_idx - 1].is_symbol('!')
                    || tokens[op_idx - 1].is_symbol('<')
                    || tokens[op_idx - 1].is_symbol('>'));
            if prev_is_neg {
                return None;
            }
            if let Some(lit) = tokens.get(op_idx + 1).and_then(Token::string_value) {
                push_expr_role(lit, app_roles, detected_sql_roles);
                return Some(op_idx + 2);
            }
            if tokens.get(op_idx + 1).is_some_and(|t| t.is_word("ANY"))
                && tokens.get(op_idx + 2).is_some_and(|t| t.is_symbol('('))
            {
                let close_idx = find_matching_paren(tokens, op_idx + 2)?;
                extract_string_literals(
                    &tokens[op_idx + 3..close_idx],
                    app_roles,
                    detected_sql_roles,
                );
                return Some(close_idx + 1);
            }
        } else if op.is_word("IN") && tokens.get(op_idx + 1).is_some_and(|t| t.is_symbol('(')) {
            let close_idx = find_matching_paren(tokens, op_idx + 1)?;
            extract_string_literals(
                &tokens[op_idx + 2..close_idx],
                app_roles,
                detected_sql_roles,
            );
            return Some(close_idx + 1);
        }
    } else if let Some(lit) = tokens[i].string_value() {
        if tokens.get(i + 1).is_some_and(|t| t.is_symbol('='))
            && tokens
                .get(i + 2)
                .and_then(Token::ident_value)
                .is_some_and(|id| id.eq_ignore_ascii_case("role"))
        {
            push_expr_role(lit, app_roles, detected_sql_roles);
            return Some(i + 3);
        }
    }
    None
}

fn skip_optional_type_cast(tokens: &[Token], mut idx: usize) -> usize {
    if tokens.get(idx).is_some_and(|t| t.is_symbol(':'))
        && tokens.get(idx + 1).is_some_and(|t| t.is_symbol(':'))
    {
        idx += 2;
        if tokens.get(idx).is_some() {
            idx += 1;
            if tokens.get(idx).is_some_and(|t| t.is_symbol('.')) {
                idx += 2;
            }
        }
    }
    idx
}

fn is_role_helper_function(lower_name: &str) -> bool {
    if matches!(lower_name, "role" | "current_role" | "set_role") {
        return false;
    }
    lower_name == "has_role"
        || lower_name == "atteint_role"
        || lower_name.ends_with("_role")
        || lower_name.ends_with("_roles")
}

fn extract_string_literals(
    tokens: &[Token],
    app_roles: &mut BTreeSet<String>,
    detected_sql_roles: &mut BTreeSet<String>,
) {
    for tok in tokens {
        if let Some(lit) = tok.string_value() {
            push_expr_role(lit, app_roles, detected_sql_roles);
        }
    }
}

fn push_expr_role(
    raw: &str,
    app_roles: &mut BTreeSet<String>,
    detected_sql_roles: &mut BTreeSet<String>,
) {
    let val = raw.trim().to_ascii_lowercase();
    if is_sql_builtin_role(&val) {
        detected_sql_roles.insert(val);
    } else if is_valid_role_candidate(&val) {
        app_roles.insert(val);
    }
}

fn parse_column_definition(sql: &str, item: &[Token]) -> Option<ObjectField> {
    let first = item.first()?;
    // Table-level constraints start with an unquoted constraint keyword.
    if is_table_constraint_keyword(first) {
        return None;
    }
    let name = first.ident_value()?.to_owned();
    if item.len() < 2 {
        return None;
    }

    let mut type_end = 1;
    let mut paren_depth = 0usize;
    while type_end < item.len() {
        let tok = &item[type_end];
        if tok.is_symbol('(') {
            paren_depth += 1;
            type_end += 1;
            continue;
        }
        if tok.is_symbol(')') {
            paren_depth = paren_depth.saturating_sub(1);
            type_end += 1;
            continue;
        }
        if paren_depth == 0 && is_column_constraint_start(item, type_end) {
            break;
        }
        type_end += 1;
    }

    let field_type = if type_end > 1 {
        let start = item[1].start;
        let end = item[type_end - 1].end;
        sql.get(start..end)
            .map_or_default(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
    } else {
        String::new()
    };
    if field_type.is_empty() {
        return None;
    }

    let rest = &item[type_end..];
    let mut required = false;
    let mut notes = String::new();
    let mut i = 0;
    while i < rest.len() {
        if rest[i].is_word("NOT") && rest.get(i + 1).is_some_and(|t| t.is_word("NULL")) {
            required = true;
            i += 2;
            continue;
        }
        if rest[i].is_word("PRIMARY") && rest.get(i + 1).is_some_and(|t| t.is_word("KEY")) {
            required = true;
            i += 2;
            continue;
        }
        if rest[i].is_word("REFERENCES") && notes.is_empty() {
            if let Some((ref_schema, ref_table, next_idx)) = parse_qualified_name(rest, i + 1) {
                let target = if ref_schema.eq_ignore_ascii_case("public") {
                    ref_table
                } else {
                    format!("{ref_schema}.{ref_table}")
                };
                if rest.get(next_idx).is_some_and(|t| t.is_symbol('(')) {
                    if let Some(close_idx) = find_matching_paren(rest, next_idx) {
                        let col_slice = sql
                            .get(rest[next_idx].start..rest[close_idx].end)
                            .unwrap_or("");
                        notes = format!("REFERENCES {target}{col_slice}");
                        i = close_idx + 1;
                        continue;
                    }
                }
                notes = format!("REFERENCES {target}");
                i = next_idx;
                continue;
            }
        }
        i += 1;
    }

    Some(ObjectField {
        name,
        field_type,
        required,
        notes,
    })
}

fn is_table_constraint_keyword(token: &Token) -> bool {
    matches!(
        &token.kind,
        TokenKind::Word(w)
            if matches!(
                w.to_ascii_uppercase().as_str(),
                "CONSTRAINT" | "PRIMARY" | "UNIQUE" | "FOREIGN" | "CHECK" | "EXCLUDE" | "LIKE"
            )
    )
}

fn is_non_column_constraint_keyword(token: Option<&Token>) -> bool {
    let Some(tok) = token else {
        return false;
    };
    matches!(
        &tok.kind,
        TokenKind::Word(w)
            if matches!(
                w.to_ascii_uppercase().as_str(),
                "CONSTRAINT" | "PRIMARY" | "UNIQUE" | "FOREIGN" | "CHECK" | "EXCLUDE"
            )
    )
}

fn is_column_constraint_start(tokens: &[Token], idx: usize) -> bool {
    let tok = &tokens[idx];
    let TokenKind::Word(w) = &tok.kind else {
        return false;
    };
    let upper = w.to_ascii_uppercase();
    match upper.as_str() {
        "NOT" | "NULL" | "PRIMARY" | "UNIQUE" | "DEFAULT" | "CHECK" | "REFERENCES"
        | "CONSTRAINT" | "COLLATE" | "GENERATED" | "IDENTITY" | "DEFERRABLE" | "INITIALLY" => true,
        // Allow `timestamp with time zone` / `timestamp without time zone`.
        "WITH" | "WITHOUT" => {
            let is_time_zone = tokens.get(idx + 1).is_some_and(|t| t.is_word("TIME"))
                && tokens.get(idx + 2).is_some_and(|t| t.is_word("ZONE"));
            !is_time_zone
        }
        _ => false,
    }
}

fn parse_qualified_name(tokens: &[Token], idx: usize) -> Option<(String, String, usize)> {
    let first = tokens.get(idx)?.ident_value()?;
    if tokens.get(idx + 1).is_some_and(|t| t.is_symbol('.')) {
        let second = tokens.get(idx + 2)?.ident_value()?;
        Some((first.to_owned(), second.to_owned(), idx + 3))
    } else {
        Some(("public".to_owned(), first.to_owned(), idx + 1))
    }
}

fn make_table_key(schema: &str, table_name: &str) -> String {
    if schema.eq_ignore_ascii_case("public") {
        table_name.to_ascii_lowercase()
    } else {
        format!(
            "{}.{}",
            schema.to_ascii_lowercase(),
            table_name.to_ascii_lowercase()
        )
    }
}

fn is_internal_schema(schema: &str) -> bool {
    INTERNAL_SCHEMAS
        .iter()
        .any(|s| schema.eq_ignore_ascii_case(s))
}

fn find_matching_paren(tokens: &[Token], open_idx: usize) -> Option<usize> {
    find_matching_delim(tokens, open_idx, '(', ')')
}

fn find_matching_bracket(tokens: &[Token], open_idx: usize) -> Option<usize> {
    find_matching_delim(tokens, open_idx, '[', ']')
}

fn find_matching_delim(
    tokens: &[Token],
    open_idx: usize,
    open_ch: char,
    close_ch: char,
) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        if tok.is_symbol(open_ch) {
            depth += 1;
        } else if tok.is_symbol(close_ch) {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn split_top_level_commas(tokens: &[Token]) -> Vec<&[Token]> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.is_symbol('(') || tok.is_symbol('[') {
            depth += 1;
        } else if tok.is_symbol(')') || tok.is_symbol(']') {
            depth = depth.saturating_sub(1);
        } else if tok.is_symbol(',') && depth == 0 {
            if idx > start {
                parts.push(&tokens[start..idx]);
            }
            start = idx + 1;
        }
    }
    if start < tokens.len() {
        parts.push(&tokens[start..]);
    }
    parts
}

fn split_tokens_by_semicolon(tokens: &[Token]) -> Vec<&[Token]> {
    let mut stmts = Vec::new();
    let mut start = 0usize;
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.is_symbol(';') {
            if idx > start {
                stmts.push(&tokens[start..idx]);
            }
            start = idx + 1;
        }
    }
    if start < tokens.len() {
        stmts.push(&tokens[start..]);
    }
    stmts
}

fn build_discovered_objects(state: &ReplayState) -> Vec<DiscoveredObject> {
    let mut policies_by_table: BTreeMap<String, Vec<DiscoveredRlsPolicy>> = BTreeMap::new();
    for ((table_key, _), policy) in &state.policies {
        policies_by_table
            .entry(table_key.clone())
            .or_default()
            .push(DiscoveredRlsPolicy {
                name: policy.name.clone(),
                commands: policy.commands,
                sql_roles: policy.sql_roles.clone(),
                app_roles: policy.app_roles.clone(),
                source_file: policy.source_file.clone(),
            });
    }
    for list in policies_by_table.values_mut() {
        list.sort_by_key(|a| a.name.to_ascii_lowercase());
    }

    let mut objects = Vec::with_capacity(state.tables.len());
    for (table_key, table) in &state.tables {
        if is_internal_schema(&table.schema) {
            continue;
        }
        let mut policies = policies_by_table.remove(table_key).unwrap_or_default();
        let revoked_client_access =
            table.revoked_public || (table.revoked_anon && table.revoked_authenticated);
        let rls_enabled = table.rls_enabled || revoked_client_access;
        if !table.rls_enabled && revoked_client_access {
            if let Some(src) = table.source_file.clone() {
                policies.push(DiscoveredRlsPolicy {
                    name: "internal service_role-only (REVOKE FROM anon, authenticated)".to_owned(),
                    commands: RlsPermissions::default(),
                    sql_roles: vec!["service_role".to_owned()],
                    app_roles: Vec::new(),
                    source_file: src,
                });
            }
        }
        objects.push(DiscoveredObject {
            table_name: table.table_name.clone(),
            schema: table.schema.clone(),
            display_name: humanize_identifier(&table.table_name),
            rls_enabled,
            fields: table.fields.clone(),
            policies,
            source_file: table.source_file.clone(),
        });
    }
    objects.sort_by(|a, b| {
        a.schema
            .cmp(&b.schema)
            .then_with(|| a.table_name.cmp(&b.table_name))
    });
    objects
}

fn tokenize_sql(sql: &str) -> Vec<Token> {
    let bytes = sql.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut tokens = Vec::new();

    while i < len {
        let b = bytes[i];

        // Whitespace
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        // Line comment: -- ...
        if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        // Nested block comment: /* ... */
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i = skip_block_comment(bytes, i + 2);
            continue;
        }

        // Dollar-quoted literal: $tag$...$tag$
        if b == b'$' {
            if let Some(tag_len) = match_dollar_tag(&bytes[i..]) {
                let (tok, next_i) = read_dollar_literal(sql, i, tag_len);
                tokens.push(tok);
                i = next_i;
                continue;
            }
        }

        // Single-quoted string literal with '' escapes.
        if b == b'\'' {
            let (value, next_i) = read_quoted_literal(sql, i, b'\'');
            tokens.push(Token {
                kind: TokenKind::StringLit(value),
                start: i,
                end: next_i,
            });
            i = next_i;
            continue;
        }

        // Double-quoted identifier with "" escapes.
        if b == b'"' {
            let (value, next_i) = read_quoted_literal(sql, i, b'"');
            tokens.push(Token {
                kind: TokenKind::QuotedIdent(value),
                start: i,
                end: next_i,
            });
            i = next_i;
            continue;
        }

        // Unquoted word (identifier, keyword, or number).
        if b.is_ascii_alphanumeric() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = sql.get(start..i).unwrap_or("").to_owned();
            tokens.push(Token {
                kind: TokenKind::Word(word),
                start,
                end: i,
            });
            continue;
        }

        // Handle UTF-8 non-ASCII characters safely as symbols/words.
        let ch = sql[i..].chars().next().unwrap_or(' ');
        let char_len = ch.len_utf8();
        if ch.is_alphabetic() {
            let start = i;
            i += char_len;
            while i < len {
                let next_ch = sql[i..].chars().next().unwrap_or(' ');
                if next_ch.is_alphanumeric() || next_ch == '_' {
                    i += next_ch.len_utf8();
                } else {
                    break;
                }
            }
            let word = sql.get(start..i).unwrap_or("").to_owned();
            tokens.push(Token {
                kind: TokenKind::Word(word),
                start,
                end: i,
            });
        } else {
            let start = i;
            i += char_len;
            tokens.push(Token {
                kind: TokenKind::Symbol(ch),
                start,
                end: i,
            });
        }
    }

    tokens
}

fn skip_block_comment(bytes: &[u8], mut i: usize) -> usize {
    let mut depth = 1usize;
    while i < bytes.len() && depth > 0 {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    i
}

fn read_dollar_literal(sql: &str, start: usize, tag_len: usize) -> (Token, usize) {
    let bytes = sql.as_bytes();
    let len = bytes.len();
    let tag = &bytes[start..start + tag_len];
    let body_start = start + tag_len;
    let mut j = body_start;
    while j + tag_len <= len {
        if &bytes[j..j + tag_len] == tag {
            let body = sql.get(body_start..j).unwrap_or("").to_owned();
            let end = j + tag_len;
            return (
                Token {
                    kind: TokenKind::DollarLit(body),
                    start,
                    end,
                },
                end,
            );
        }
        j += 1;
    }
    let body = sql.get(body_start..len).unwrap_or("").to_owned();
    (
        Token {
            kind: TokenKind::DollarLit(body),
            start,
            end: len,
        },
        len,
    )
}

fn read_quoted_literal(sql: &str, start: usize, quote: u8) -> (String, usize) {
    let bytes = sql.as_bytes();
    let len = bytes.len();
    let mut i = start + 1;
    let mut value = String::new();
    let mut seg_start = i;
    while i < len {
        if bytes[i] == quote {
            if bytes.get(i + 1) == Some(&quote) {
                if let Some(seg) = sql.get(seg_start..i) {
                    value.push_str(seg);
                }
                value.push(char::from(quote));
                i += 2;
                seg_start = i;
            } else {
                if let Some(seg) = sql.get(seg_start..i) {
                    value.push_str(seg);
                }
                i += 1;
                return (value, i);
            }
        } else {
            i += 1;
        }
    }
    if let Some(seg) = sql.get(seg_start..len) {
        value.push_str(seg);
    }
    (value, len)
}

fn match_dollar_tag(bytes: &[u8]) -> Option<usize> {
    if bytes.first() != Some(&b'$') {
        return None;
    }
    if bytes.get(1) == Some(&b'$') {
        return Some(2);
    }
    let second = *bytes.get(1)?;
    if !(second.is_ascii_alphabetic() || second == b'_') {
        return None;
    }
    let mut i = 2;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'$' {
            return Some(i + 1);
        }
        if !(b.is_ascii_alphanumeric() || b == b'_') {
            return None;
        }
        i += 1;
    }
    None
}
