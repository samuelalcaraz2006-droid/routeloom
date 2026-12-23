use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ignore::WalkBuilder;
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    BindingPattern, Expression, ObjectPropertyKind, PropertyKey, TSEnumDeclaration, TSType,
    TSTypeAliasDeclaration, TSTypeName, VariableDeclarator,
};
use oxc_ast_visit::{walk, Visit};
use oxc_parser::Parser;
use oxc_span::SourceType;
use routeloom_ports::{ScanWarning, SqlScanOptions};

use crate::security::{
    confine_existing_path, contains_auth_word, contains_role_word, is_denied_path,
    is_excluded_path, is_valid_role_candidate, read_confined_file, to_forward_slash_rel,
};

const TS_EXTRA_EXCLUDES: &[&str] = &[
    "node_modules",
    ".next",
    "dist",
    "__tests__",
    "tests",
    "test",
];

/// Output produced by scanning TypeScript/TSX files for role declarations.
#[derive(Debug, Default)]
pub struct TsRoleScanOutput {
    pub roles: BTreeMap<String, BTreeSet<String>>,
    pub warnings: Vec<ScanWarning>,
    pub scanned_files: usize,
    pub skipped_files: usize,
}

/// Scans `.ts`/`.tsx` files in `canonical_root` whose path contains `role` or `auth`
/// and extracts role string literals from union types, enums, and `Record` keys.
#[must_use]
pub fn scan_ts_roles(canonical_root: &Path, options: &SqlScanOptions) -> TsRoleScanOutput {
    let mut output = TsRoleScanOutput::default();
    let mut candidates: Vec<(String, std::path::PathBuf)> = Vec::new();

    let exclude = options.exclude.clone();
    let walker = WalkBuilder::new(canonical_root)
        .follow_links(false)
        .hidden(false)
        .max_depth(Some(options.max_depth))
        .filter_entry(move |entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            !(name.eq_ignore_ascii_case(".git")
                || TS_EXTRA_EXCLUDES
                    .iter()
                    .any(|ex| name.eq_ignore_ascii_case(ex))
                || exclude.iter().any(|ex| name.eq_ignore_ascii_case(ex)))
        })
        .build();

    for entry_res in walker {
        let entry = match entry_res {
            Ok(e) => e,
            Err(err) => {
                output.warnings.push(ScanWarning {
                    path: None,
                    message: format!("TS walk error: {err}"),
                });
                continue;
            }
        };

        let path = entry.path();
        if entry.file_type().is_some_and(|ft| ft.is_dir()) {
            continue;
        }
        let raw_rel = path.strip_prefix(canonical_root).unwrap_or(path);
        if is_excluded_path(raw_rel, &options.exclude)
            || is_excluded_path(raw_rel, &owned_extra_excludes())
        {
            continue;
        }

        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower_name = file_name.to_ascii_lowercase();
        let is_ts = Path::new(&lower_name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ts") || ext.eq_ignore_ascii_case("tsx"));
        if !is_ts || is_test_filename(&lower_name) {
            continue;
        }

        let raw_rel_lower = raw_rel.to_string_lossy().to_ascii_lowercase();
        if !contains_role_word(&raw_rel_lower) && !contains_auth_word(&raw_rel_lower) {
            continue;
        }

        if is_denied_path(raw_rel) {
            output.skipped_files += 1;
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
            continue;
        }
        candidates.push((rel_str, canonical));
    }

    candidates.sort_by(|a, b| a.0.cmp(&b.0));

    for (rel_str, file_path) in candidates {
        let Ok((_, content)) =
            read_confined_file(canonical_root, &file_path, options.max_file_bytes)
        else {
            output.skipped_files += 1;
            continue;
        };

        let extracted = extract_roles_from_ts_source(&file_path, &content);
        let source_tag = format!("ts:{rel_str}");
        for role in extracted {
            output
                .roles
                .entry(role)
                .or_default()
                .insert(source_tag.clone());
        }
        output.scanned_files += 1;
    }

    output
}

/// Parses a single TypeScript/TSX source string via `oxc_parser` (never executes)
/// and returns normalized candidate role literals.
#[must_use]
pub fn extract_roles_from_ts_source(path: &Path, source: &str) -> Vec<String> {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_else(|_| SourceType::ts());
    let parsed = Parser::new(&allocator, source, source_type).parse();

    let mut collector = TsRoleCollector::default();
    collector.visit_program(&parsed.program);
    collector.roles.into_iter().collect()
}

#[derive(Default)]
struct TsRoleCollector {
    roles: BTreeSet<String>,
}

impl TsRoleCollector {
    fn record(&mut self, raw: &str) {
        let normalized = raw.trim().to_ascii_lowercase();
        if is_valid_role_candidate(&normalized) {
            self.roles.insert(normalized);
        }
    }

    fn extract_from_ts_type(&mut self, ts_type: &TSType<'_>) {
        match ts_type {
            TSType::TSUnionType(union) => {
                for member in &union.types {
                    self.extract_from_ts_type(member);
                }
            }
            TSType::TSParenthesizedType(paren) => {
                self.extract_from_ts_type(&paren.type_annotation);
            }
            TSType::TSLiteralType(lit) => {
                if let oxc_ast::ast::TSLiteral::StringLiteral(s) = &lit.literal {
                    if let Some(val) = s.value.as_str() {
                        self.record(val);
                    }
                }
            }
            TSType::TSTypeReference(type_ref) if is_record_type_name(&type_ref.type_name) => {
                if let Some(params) = &type_ref.type_arguments {
                    if let Some(first_key_type) = params.params.first() {
                        self.extract_from_ts_type(first_key_type);
                    }
                }
            }
            _ => {}
        }
    }

    fn extract_object_keys(&mut self, expr: &Expression<'_>) {
        match expr {
            Expression::ObjectExpression(obj) => {
                for prop in &obj.properties {
                    if let ObjectPropertyKind::ObjectProperty(p) = prop {
                        match &p.key {
                            PropertyKey::StaticIdentifier(id) => self.record(id.name.as_str()),
                            PropertyKey::StringLiteral(s) => {
                                if let Some(val) = s.value.as_str() {
                                    self.record(val);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            Expression::TSAsExpression(as_expr) => self.extract_object_keys(&as_expr.expression),
            Expression::TSSatisfiesExpression(sat) => self.extract_object_keys(&sat.expression),
            Expression::ParenthesizedExpression(p) => self.extract_object_keys(&p.expression),
            _ => {}
        }
    }

    fn expr_record_key_is_role_type(expr: &Expression<'_>) -> bool {
        match expr {
            Expression::TSAsExpression(as_expr) => {
                record_key_type_matches_role(&as_expr.type_annotation)
                    || Self::expr_record_key_is_role_type(&as_expr.expression)
            }
            Expression::TSSatisfiesExpression(sat) => {
                record_key_type_matches_role(&sat.type_annotation)
                    || Self::expr_record_key_is_role_type(&sat.expression)
            }
            Expression::ParenthesizedExpression(p) => {
                Self::expr_record_key_is_role_type(&p.expression)
            }
            _ => false,
        }
    }
}

impl<'a> Visit<'a> for TsRoleCollector {
    fn visit_ts_type_alias_declaration(&mut self, decl: &TSTypeAliasDeclaration<'a>) {
        if contains_role_word(decl.id.name.as_str()) {
            self.extract_from_ts_type(&decl.type_annotation);
        }
        walk::walk_ts_type_alias_declaration(self, decl);
    }

    fn visit_ts_enum_declaration(&mut self, decl: &TSEnumDeclaration<'a>) {
        if contains_role_word(decl.id.name.as_str()) {
            for member in &decl.body.members {
                if let Some(Expression::StringLiteral(s)) = &member.initializer {
                    if let Some(val) = s.value.as_str() {
                        self.record(val);
                    }
                }
            }
        }
        walk::walk_ts_enum_declaration(self, decl);
    }

    fn visit_variable_declarator(&mut self, decl: &VariableDeclarator<'a>) {
        let var_name_matches = matches!(
            &decl.id,
            BindingPattern::BindingIdentifier(ident)
                if contains_role_word(ident.name.as_str())
        );

        let ann_key_matches = decl
            .type_annotation
            .as_ref()
            .is_some_and(|ann| record_key_type_matches_role(&ann.type_annotation));
        let init_key_matches = decl
            .init
            .as_ref()
            .is_some_and(Self::expr_record_key_is_role_type);

        if let Some(type_ann) = &decl.type_annotation {
            if ann_key_matches {
                self.extract_from_ts_type(&type_ann.type_annotation);
            }
        }

        if let Some(init) = &decl.init {
            if ann_key_matches || init_key_matches || (var_name_matches && is_record_init(init)) {
                let is_generic_string_record = decl
                    .type_annotation
                    .as_ref()
                    .is_some_and(|ann| record_key_is_primitive(&ann.type_annotation));
                if !is_generic_string_record {
                    self.extract_object_keys(init);
                }
            }
        }

        walk::walk_variable_declarator(self, decl);
    }
}

fn is_record_type_name(name: &TSTypeName<'_>) -> bool {
    matches!(name, TSTypeName::IdentifierReference(ident) if ident.name.as_str() == "Record")
}

fn is_record_ts_type(ts_type: &TSType<'_>) -> bool {
    match ts_type {
        TSType::TSTypeReference(type_ref) => is_record_type_name(&type_ref.type_name),
        TSType::TSParenthesizedType(paren) => is_record_ts_type(&paren.type_annotation),
        _ => false,
    }
}

fn is_record_init(expr: &Expression<'_>) -> bool {
    match expr {
        Expression::TSAsExpression(as_expr) => {
            is_record_ts_type(&as_expr.type_annotation) || is_record_init(&as_expr.expression)
        }
        Expression::TSSatisfiesExpression(sat) => {
            is_record_ts_type(&sat.type_annotation) || is_record_init(&sat.expression)
        }
        Expression::ParenthesizedExpression(p) => is_record_init(&p.expression),
        _ => false,
    }
}

fn record_key_is_primitive(ts_type: &TSType<'_>) -> bool {
    let TSType::TSTypeReference(type_ref) = ts_type else {
        return false;
    };
    if !is_record_type_name(&type_ref.type_name) {
        return false;
    }
    let Some(params) = &type_ref.type_arguments else {
        return false;
    };
    matches!(
        params.params.first(),
        Some(TSType::TSStringKeyword(_) | TSType::TSNumberKeyword(_) | TSType::TSSymbolKeyword(_))
    )
}

fn record_key_type_matches_role(ts_type: &TSType<'_>) -> bool {
    match ts_type {
        TSType::TSTypeReference(type_ref) if is_record_type_name(&type_ref.type_name) => {
            let Some(params) = &type_ref.type_arguments else {
                return false;
            };
            let Some(first_key) = params.params.first() else {
                return false;
            };
            match first_key {
                TSType::TSTypeReference(key_ref) => match &key_ref.type_name {
                    TSTypeName::IdentifierReference(id) => contains_role_word(id.name.as_str()),
                    _ => false,
                },
                _ => false,
            }
        }
        TSType::TSParenthesizedType(paren) => record_key_type_matches_role(&paren.type_annotation),
        _ => false,
    }
}

fn is_test_filename(lower_name: &str) -> bool {
    lower_name.contains(".test.")
        || lower_name.contains(".spec.")
        || lower_name.ends_with("_test.ts")
        || lower_name.ends_with("_spec.ts")
}

fn owned_extra_excludes() -> Vec<String> {
    TS_EXTRA_EXCLUDES.iter().map(|s| (*s).to_owned()).collect()
}
