use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, ArrowFunctionExpression, BinaryExpression, BinaryOperator, CallExpression,
    Declaration, ExportAllDeclaration, ExportDeclaration, ExportDefaultDeclaration,
    ExportDefaultDeclarationKind, ExportFromDeclaration, ExportNamedDeclaration, Expression,
    IdentifierReference, ImportDeclaration, ImportDeclarationSpecifier, JSXAttributeItem,
    JSXAttributeValue, JSXChild, JSXElement, JSXElementName, Program, StaticMemberExpression,
    StringLiteral, TemplateLiteral, UnaryExpression, UnaryOperator,
};
use oxc_ast_visit::{walk, Visit};
use oxc_parser::Parser;
use oxc_span::SourceType;
use routeloom_model::BindingConfidence;

/// Raw internal route link extracted from a TSX/JSX/TS/JS AST.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RawLink {
    pub target_route: String,
    pub trigger: Option<String>,
    pub confidence: BindingConfidence,
}

/// Static signals extracted from a single script file (Layer 2 AST pass).
#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct FileAstSignals {
    pub links: Vec<RawLink>,
    pub overlays: BTreeSet<String>,
    pub local_imports: Vec<String>,
    pub named_imports: Vec<(String, String)>,
    pub reexports: BTreeMap<String, String>,
    pub export_all_sources: Vec<String>,
    pub has_auth_guard_hint: bool,
    pub has_loading_hint: bool,
    pub has_empty_hint: bool,
    pub has_error_boundary_hint: bool,
    pub has_data_or_form_hint: bool,
    pub has_jsx: bool,
    pub has_redirect_or_not_found: bool,
    pub is_use_server: bool,
    pub table_refs: BTreeSet<String>,
    pub api_calls: BTreeSet<String>,
    pub exported_http_methods: BTreeSet<String>,
    pub ui_texts: Vec<String>,
    pub parse_error_count: usize,
}

const MAX_UI_TEXTS_PER_FILE: usize = 400;
const MAX_UI_TEXT_CHARS: usize = 240;
const UI_TEXT_ATTRS: &[&str] = &["placeholder", "title", "aria-label", "alt", "label"];

const AUTH_ROUTE_SEGMENTS: &[&str] = &[
    "login",
    "signin",
    "sign-in",
    "connexion",
    "auth",
    "unauthorized",
    "forbidden",
];

const HTTP_METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE"];

const PRISMA_META_METHODS: &[&str] = &[
    "$transaction",
    "$queryRaw",
    "$queryRawUnsafe",
    "$executeRaw",
    "$executeRawUnsafe",
    "$connect",
    "$disconnect",
    "$use",
    "$extends",
    "$on",
];

const SQL_NOISE_WORDS: &[&str] = &[
    "select", "where", "set", "values", "dual", "lateral", "unnest", "only", "the", "a", "an",
    "this", "that", "null", "true", "false", "json", "array", "table", "view", "index", "into",
    "from", "update", "delete", "insert", "join", "inner", "left", "right", "outer", "full",
    "cross", "on", "as", "and", "or", "not",
];

const CHROME_SUBSTRINGS: &[&str] = &[
    "layout", "navbar", "topbar", "sidebar", "footer", "header", "shell", "coque",
];

const CHROME_WORDS: &[&str] = &["nav", "menu"];

/// Parses a single JS/TS/JSX/TSX source string safely (never executes code).
#[must_use]
pub fn analyze_source(
    path: &Path,
    source: &str,
    link_components: &[String],
    overlay_components: &[String],
) -> FileAstSignals {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let parsed = Parser::new(&allocator, source, source_type).parse();

    let mut signals = FileAstSignals {
        parse_error_count: parsed.diagnostics.len(),
        ..FileAstSignals::default()
    };

    let mut collector = SignalCollector {
        link_components,
        overlay_components,
        signals: &mut signals,
    };
    collector.visit_program(&parsed.program);
    signals
}

/// Returns `true` if a route path targets an authentication or access-denied route.
#[must_use]
pub fn is_auth_redirect_target(route: &str) -> bool {
    let without_query = route.split(['?', '#']).next().unwrap_or(route);
    without_query
        .split('/')
        .filter(|s| !s.is_empty())
        .any(|seg| AUTH_ROUTE_SEGMENTS.contains(&seg.to_ascii_lowercase().as_str()))
}

/// Returns `true` if a file path or stem corresponds to navigation chrome (layout, navbar,
/// sidebar, footer, header, shell, nav, menu).
#[must_use]
pub fn is_chrome_file(path: &Path) -> bool {
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        if matches_chrome_token(stem) {
            return true;
        }
    }
    for component in path.components() {
        if let std::path::Component::Normal(os_str) = component {
            if let Some(part) = os_str.to_str() {
                if matches_chrome_token(part) {
                    return true;
                }
            }
        }
    }
    false
}

fn matches_chrome_token(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    if CHROME_SUBSTRINGS.iter().any(|sub| lower.contains(sub)) {
        return true;
    }
    let mut word = String::new();
    for ch in token.chars() {
        if !ch.is_ascii_alphanumeric() {
            if CHROME_WORDS.contains(&word.as_str()) {
                return true;
            }
            word.clear();
        } else if ch.is_ascii_uppercase() && !word.is_empty() {
            if CHROME_WORDS.contains(&word.as_str()) {
                return true;
            }
            word.clear();
            word.push(ch.to_ascii_lowercase());
        } else {
            word.push(ch.to_ascii_lowercase());
        }
    }
    CHROME_WORDS.contains(&word.as_str())
}

struct SignalCollector<'a> {
    link_components: &'a [String],
    overlay_components: &'a [String],
    signals: &'a mut FileAstSignals,
}

impl SignalCollector<'_> {
    fn push_ui_text(&mut self, raw: &str) {
        if self.signals.ui_texts.len() >= MAX_UI_TEXTS_PER_FILE {
            return;
        }
        let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if normalized.is_empty() || !normalized.chars().any(char::is_alphanumeric) {
            return;
        }
        let truncated: String = normalized.chars().take(MAX_UI_TEXT_CHARS).collect();
        self.signals.ui_texts.push(truncated);
    }
}

impl<'a> Visit<'a> for SignalCollector<'a> {
    fn visit_program(&mut self, program: &Program<'a>) {
        if program
            .directives
            .iter()
            .any(|d| d.directive.as_str() == "use server")
        {
            self.signals.is_use_server = true;
        }
        walk::walk_program(self, program);
    }

    fn visit_declaration(&mut self, decl: &Declaration<'a>) {
        if let Declaration::FunctionDeclaration(func) = decl {
            if func.r#async {
                self.signals.has_data_or_form_hint = true;
            }
        }
        walk::walk_declaration(self, decl);
    }

    fn visit_arrow_function_expression(&mut self, func: &ArrowFunctionExpression<'a>) {
        if func.r#async {
            self.signals.has_data_or_form_hint = true;
        }
        walk::walk_arrow_function_expression(self, func);
    }

    fn visit_export_default_declaration(&mut self, decl: &ExportDefaultDeclaration<'a>) {
        if let ExportDefaultDeclarationKind::FunctionDeclaration(func) = &decl.declaration {
            if func.r#async {
                self.signals.has_data_or_form_hint = true;
            }
        }
        walk::walk_export_default_declaration(self, decl);
    }

    fn visit_export_declaration(&mut self, decl: &ExportDeclaration<'a>) {
        match &decl.declaration {
            Declaration::FunctionDeclaration(func) => {
                if let Some(id) = &func.id {
                    let name = id.name.as_str();
                    if HTTP_METHODS.contains(&name) {
                        self.signals.exported_http_methods.insert(name.to_owned());
                    }
                }
            }
            Declaration::VariableDeclaration(var_decl) => {
                for declarator in &var_decl.declarations {
                    if let oxc_ast::ast::BindingPattern::BindingIdentifier(ident) = &declarator.id {
                        let name = ident.name.as_str();
                        if HTTP_METHODS.contains(&name) {
                            self.signals.exported_http_methods.insert(name.to_owned());
                        }
                    }
                }
            }
            _ => {}
        }
        walk::walk_export_declaration(self, decl);
    }

    fn visit_export_named_declaration(&mut self, decl: &ExportNamedDeclaration<'a>) {
        for spec in &decl.specifiers {
            let exported = spec.exported.name().as_str();
            if HTTP_METHODS.contains(&exported) {
                self.signals
                    .exported_http_methods
                    .insert(exported.to_owned());
            }
        }
        walk::walk_export_named_declaration(self, decl);
    }

    fn visit_export_from_declaration(&mut self, decl: &ExportFromDeclaration<'a>) {
        if let Some(src) = decl.source.value.as_str() {
            if is_local_import_specifier(src) {
                for spec in &decl.specifiers {
                    let exported = spec.exported.name().as_str();
                    self.signals
                        .reexports
                        .insert(exported.to_owned(), src.to_owned());
                }
            }
        }
        walk::walk_export_from_declaration(self, decl);
    }

    fn visit_export_all_declaration(&mut self, decl: &ExportAllDeclaration<'a>) {
        if let Some(src) = decl.source.value.as_str() {
            if is_local_import_specifier(src) {
                self.signals.export_all_sources.push(src.to_owned());
            }
        }
        walk::walk_export_all_declaration(self, decl);
    }

    fn visit_jsx_element(&mut self, elem: &JSXElement<'a>) {
        self.signals.has_jsx = true;
        let name = jsx_element_name(&elem.opening_element.name);

        if let Some(ref name_str) = name {
            if self.overlay_components.iter().any(|c| c == name_str) {
                self.signals.overlays.insert(name_str.clone());
            }

            if name_str == "Suspense"
                || name_str.contains("Skeleton")
                || name_str.contains("Spinner")
                || name_str.contains("Loader")
                || name_str.contains("Loading")
            {
                self.signals.has_loading_hint = true;
            }
            if name_str.contains("Empty") {
                self.signals.has_empty_hint = true;
            }
            if name_str.contains("ErrorBoundary") {
                self.signals.has_error_boundary_hint = true;
            }
            if name_str == "form" {
                self.signals.has_data_or_form_hint = true;
            }

            let is_link = name_str == "a" || self.link_components.iter().any(|c| c == name_str);
            if is_link {
                if let Some((target_route, confidence)) =
                    extract_href_attr(&elem.opening_element.attributes)
                {
                    let trigger = extract_simple_jsx_text(&elem.children);
                    self.signals.links.push(RawLink {
                        target_route,
                        trigger,
                        confidence,
                    });
                }
            }
        }

        for item in &elem.opening_element.attributes {
            let JSXAttributeItem::Attribute(attr) = item else {
                continue;
            };
            let oxc_ast::ast::JSXAttributeName::Identifier(ident) = &attr.name else {
                continue;
            };
            if !UI_TEXT_ATTRS.contains(&ident.name.as_str()) {
                continue;
            }
            match attr.value.as_ref() {
                Some(JSXAttributeValue::StringLiteral(lit)) => {
                    if let Some(s) = lit.value.as_str() {
                        self.push_ui_text(s);
                    }
                }
                Some(JSXAttributeValue::ExpressionContainer(container)) => {
                    if let Some(Expression::StringLiteral(lit)) =
                        container.expression.as_expression()
                    {
                        if let Some(s) = lit.value.as_str() {
                            self.push_ui_text(s);
                        }
                    }
                }
                _ => {}
            }
        }
        for child in &elem.children {
            if let JSXChild::Text(text) = child {
                self.push_ui_text(text.value.as_str());
            }
        }

        walk::walk_jsx_element(self, elem);
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        match &call.callee {
            Expression::StaticMemberExpression(member) => {
                let method = member.property.name.as_str();
                if matches!(method, "push" | "replace") {
                    if let Some(first) = call.arguments.first() {
                        if let Some((route, confidence)) = extract_route_from_arg(first) {
                            if is_auth_redirect_target(&route) {
                                self.signals.has_auth_guard_hint = true;
                            }
                            self.signals.links.push(RawLink {
                                target_route: route,
                                trigger: Some(format!("router.{method}")),
                                confidence,
                            });
                        }
                    }
                } else if method == "from" {
                    self.signals.has_data_or_form_hint = true;
                    if let Some(first) = call.arguments.first() {
                        if let Some(raw_table) = extract_plain_string_arg(first) {
                            if let Some(table) = normalize_table_name(raw_table) {
                                self.signals.table_refs.insert(table);
                            }
                        }
                    }
                } else if matches!(method, "getUser" | "getSession") {
                    self.signals.has_auth_guard_hint = true;
                } else if method == "useQuery" {
                    self.signals.has_data_or_form_hint = true;
                }
            }
            Expression::Identifier(ident) => {
                let fn_name = ident.name.as_str();
                if fn_name == "redirect" || fn_name == "permanentRedirect" {
                    self.signals.has_redirect_or_not_found = true;
                    if let Some(first) = call.arguments.first() {
                        if let Some((route, confidence)) = extract_route_from_arg(first) {
                            if is_auth_redirect_target(&route) {
                                self.signals.has_auth_guard_hint = true;
                            }
                            self.signals.links.push(RawLink {
                                target_route: route,
                                trigger: Some("redirect".to_owned()),
                                confidence,
                            });
                        }
                    }
                } else if fn_name == "notFound" {
                    self.signals.has_redirect_or_not_found = true;
                } else if matches!(
                    fn_name,
                    "unauthorized" | "forbidden" | "getUser" | "getSession"
                ) || fn_name.starts_with("requireAuth")
                    || fn_name.starts_with("requireRole")
                {
                    self.signals.has_auth_guard_hint = true;
                } else if fn_name == "fetch" {
                    self.signals.has_data_or_form_hint = true;
                    if let Some(first) = call.arguments.first() {
                        if let Some((api_path, _)) = extract_route_from_arg(first) {
                            if api_path.starts_with("/api/") || api_path == "/api" {
                                self.signals.api_calls.insert(api_path);
                            }
                        }
                    }
                } else if matches!(fn_name, "useQuery" | "useState") {
                    self.signals.has_data_or_form_hint = true;
                } else if fn_name == "useTransition" {
                    self.signals.has_loading_hint = true;
                }
            }
            _ => {}
        }

        walk::walk_call_expression(self, call);
    }

    fn visit_static_member_expression(&mut self, member: &StaticMemberExpression<'a>) {
        if is_prisma_receiver(&member.object) {
            let prop = member.property.name.as_str();
            if !PRISMA_META_METHODS.contains(&prop) {
                if let Some(table) = normalize_table_name(prop) {
                    self.signals.table_refs.insert(table);
                }
            }
        }
        walk::walk_static_member_expression(self, member);
    }

    fn visit_identifier_reference(&mut self, ident: &IdentifierReference<'a>) {
        match ident.name.as_str() {
            "isLoading" | "isPending" | "useTransition" => {
                self.signals.has_loading_hint = true;
            }
            "emptyState" | "isEmpty" | "vide" => {
                self.signals.has_empty_hint = true;
            }
            "non_authentifie" => {
                self.signals.has_auth_guard_hint = true;
            }
            _ => {}
        }
        walk::walk_identifier_reference(self, ident);
    }

    fn visit_binary_expression(&mut self, expr: &BinaryExpression<'a>) {
        if matches!(
            expr.operator,
            BinaryOperator::StrictEquality | BinaryOperator::Equality
        ) && ((is_length_member(&expr.left) && is_zero_literal(&expr.right))
            || (is_zero_literal(&expr.left) && is_length_member(&expr.right)))
        {
            self.signals.has_empty_hint = true;
        }
        walk::walk_binary_expression(self, expr);
    }

    fn visit_unary_expression(&mut self, expr: &UnaryExpression<'a>) {
        if expr.operator == UnaryOperator::LogicalNot && is_length_member(&expr.argument) {
            self.signals.has_empty_hint = true;
        }
        walk::walk_unary_expression(self, expr);
    }

    fn visit_string_literal(&mut self, lit: &StringLiteral<'a>) {
        if let Some(s) = lit.value.as_str() {
            if s == "non_authentifie" {
                self.signals.has_auth_guard_hint = true;
            }
            extract_sql_table_refs(s, &mut self.signals.table_refs);
        }
        walk::walk_string_literal(self, lit);
    }

    fn visit_template_literal(&mut self, tpl: &TemplateLiteral<'a>) {
        let mut combined = String::new();
        for (idx, quasi) in tpl.quasis.iter().enumerate() {
            combined.push_str(quasi.value.raw.as_str());
            if idx < tpl.expressions.len() {
                combined.push(' ');
            }
        }
        extract_sql_table_refs(&combined, &mut self.signals.table_refs);
        walk::walk_template_literal(self, tpl);
    }

    fn visit_import_declaration(&mut self, decl: &ImportDeclaration<'a>) {
        if let Some(spec) = decl.source.value.as_str() {
            if is_local_import_specifier(spec) {
                self.signals.local_imports.push(spec.to_owned());
                if let Some(specifiers) = &decl.specifiers {
                    for s in specifiers {
                        if let ImportDeclarationSpecifier::ImportSpecifier(named) = s {
                            let name = named.imported.name().as_str();
                            self.signals
                                .named_imports
                                .push((name.to_owned(), spec.to_owned()));
                        }
                    }
                }
            }
        }
        walk::walk_import_declaration(self, decl);
    }
}

fn is_local_import_specifier(spec: &str) -> bool {
    spec.starts_with("./")
        || spec.starts_with("../")
        || spec.starts_with("@/")
        || spec.starts_with("~/")
}

fn is_prisma_receiver(expr: &Expression<'_>) -> bool {
    match expr {
        Expression::Identifier(ident) => ident.name.as_str() == "prisma",
        Expression::StaticMemberExpression(member) => member.property.name.as_str() == "prisma",
        _ => false,
    }
}

fn is_length_member(expr: &Expression<'_>) -> bool {
    matches!(
        expr,
        Expression::StaticMemberExpression(member) if member.property.name.as_str() == "length"
    )
}

fn is_zero_literal(expr: &Expression<'_>) -> bool {
    matches!(
        expr,
        Expression::NumericLiteral(num) if (num.value - 0.0).abs() < f64::EPSILON
    )
}

fn jsx_element_name(name: &JSXElementName<'_>) -> Option<String> {
    match name {
        JSXElementName::Identifier(ident) => Some(ident.name.to_string()),
        JSXElementName::IdentifierReference(ident) => Some(ident.name.to_string()),
        JSXElementName::MemberExpression(member) => Some(member.property.name.to_string()),
        _ => None,
    }
}

fn extract_href_attr(attrs: &[JSXAttributeItem<'_>]) -> Option<(String, BindingConfidence)> {
    for item in attrs {
        let JSXAttributeItem::Attribute(attr) = item else {
            continue;
        };
        let oxc_ast::ast::JSXAttributeName::Identifier(ident) = &attr.name else {
            continue;
        };
        if ident.name.as_str() != "href" {
            continue;
        }
        let Some(value) = &attr.value else {
            return None;
        };
        return match value {
            JSXAttributeValue::StringLiteral(lit) => {
                normalize_internal_route(lit.value.as_str()?).map(|r| (r, BindingConfidence::Exact))
            }
            JSXAttributeValue::ExpressionContainer(container) => {
                let expr = container.expression.as_expression()?;
                extract_route_from_expr(expr)
            }
            _ => None,
        };
    }
    None
}

fn extract_plain_string_arg<'a>(arg: &'a Argument<'a>) -> Option<&'a str> {
    match arg.as_expression()? {
        Expression::StringLiteral(lit) => lit.value.as_str(),
        _ => None,
    }
}

fn extract_route_from_arg(arg: &Argument<'_>) -> Option<(String, BindingConfidence)> {
    arg.as_expression().and_then(extract_route_from_expr)
}

fn extract_route_from_expr(expr: &Expression<'_>) -> Option<(String, BindingConfidence)> {
    match expr {
        Expression::StringLiteral(lit) => {
            normalize_internal_route(lit.value.as_str()?).map(|r| (r, BindingConfidence::Exact))
        }
        Expression::TemplateLiteral(tpl) => extract_template_route(tpl),
        _ => None,
    }
}

fn extract_template_route(tpl: &TemplateLiteral<'_>) -> Option<(String, BindingConfidence)> {
    let mut built = String::new();
    for (idx, quasi) in tpl.quasis.iter().enumerate() {
        built.push_str(quasi.value.raw.as_str());
        if idx < tpl.expressions.len() {
            built.push_str("[*]");
        }
    }
    normalize_internal_route(&built).map(|r| {
        let confidence = if tpl.expressions.is_empty() {
            BindingConfidence::Exact
        } else {
            BindingConfidence::Heuristic
        };
        (r, confidence)
    })
}

/// Normalizes an internal route path, stripping query strings, fragments, and trailing slashes.
#[must_use]
pub fn normalize_internal_route(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('/') || trimmed.starts_with("//") {
        return None;
    }
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let normalized = if without_query.len() > 1 {
        without_query.trim_end_matches('/')
    } else {
        without_query
    };
    if normalized.is_empty() {
        Some("/".to_owned())
    } else {
        Some(normalized.to_owned())
    }
}

fn normalize_table_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    let without_schema = trimmed.rsplit('.').next().unwrap_or(trimmed);
    if without_schema.is_empty() || without_schema.len() > 64 {
        return None;
    }
    let mut chars = without_schema.chars();
    let first = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let lower = without_schema.to_ascii_lowercase();
    if SQL_NOISE_WORDS.contains(&lower.as_str()) {
        return None;
    }
    Some(lower)
}

fn extract_sql_table_refs(text: &str, out: &mut BTreeSet<String>) {
    // Require clear SQL statement structure so English prose like "message from admin"
    // does not create spurious table hints.
    let upper = text.to_ascii_uppercase();
    let looks_sql = (upper.contains("SELECT ") && upper.contains("FROM "))
        || upper.contains("INSERT INTO ")
        || upper.contains("DELETE FROM ")
        || (upper.contains("UPDATE ") && upper.contains("SET "));
    if !looks_sql {
        return;
    }

    let tokens: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')'))
        .filter(|t| !t.is_empty())
        .collect();

    for window in tokens.windows(2) {
        let kw = window[0].to_ascii_uppercase();
        if matches!(kw.as_str(), "FROM" | "INTO" | "UPDATE") {
            let candidate = window[1].trim_matches('`');
            if let Some(table) = normalize_table_name(candidate) {
                out.insert(table);
            }
        }
    }
}

fn extract_simple_jsx_text(children: &[JSXChild<'_>]) -> Option<String> {
    for child in children {
        if let JSXChild::Text(text) = child {
            let trimmed = text.value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_visible_jsx_text_and_ui_attrs_without_code_noise() {
        let source = r#"
import { tenantHelper } from './tenant';
// Ne pas capturer ce commentaire: RLS tenant
export function Demo() {
  const internalLabel = "tenant_secret";
  return (
    <section className="tenant-card" data-testid="tenant-box">
      <h1>Créer un tenant</h1>
      <a href="/tenant/settings" aria-label="Gérer le workspace" title="Ouvrir RLS">
        Voir maintenant
      </a>
      <input placeholder={"Nom du tenant"} alt="Logo société" label="Client" />
      <p>{internalLabel}</p>
    </section>
  );
}
"#;
        let signals = analyze_source(Path::new("demo.tsx"), source, &[], &[]);
        assert!(signals.ui_texts.contains(&"Créer un tenant".to_owned()));
        assert!(signals.ui_texts.contains(&"Gérer le workspace".to_owned()));
        assert!(signals.ui_texts.contains(&"Ouvrir RLS".to_owned()));
        assert!(signals.ui_texts.contains(&"Voir maintenant".to_owned()));
        assert!(signals.ui_texts.contains(&"Nom du tenant".to_owned()));
        assert!(signals.ui_texts.contains(&"Logo société".to_owned()));
        assert!(signals.ui_texts.contains(&"Client".to_owned()));

        for text in &signals.ui_texts {
            assert!(!text.contains("tenant-card"), "className leaked: {text}");
            assert!(!text.contains("tenant-box"), "data-testid leaked: {text}");
            assert!(!text.contains("/tenant/settings"), "href leaked: {text}");
            assert!(!text.contains("tenantHelper"), "import leaked: {text}");
            assert!(!text.contains("commentaire"), "comment leaked: {text}");
            assert!(!text.contains("tenant_secret"), "JS string leaked: {text}");
        }
    }
}
