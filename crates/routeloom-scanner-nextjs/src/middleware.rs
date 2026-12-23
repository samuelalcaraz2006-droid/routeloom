use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    ArrayExpressionElement, BindingPattern, CallExpression, Expression, ObjectPropertyKind,
    VariableDeclarator,
};
use oxc_ast_visit::{walk, Visit};
use oxc_parser::Parser;
use oxc_span::SourceType;
use routeloom_model::RelativePath;

use crate::ast::{is_auth_redirect_target, normalize_internal_route};
use crate::security::read_confined_file;

const MIDDLEWARE_CANDIDATES: &[&str] = &[
    "middleware.ts",
    "middleware.tsx",
    "middleware.js",
    "middleware.mjs",
    "proxy.ts",
    "proxy.js",
];

const AUTH_IDENTIFIERS: &[&str] = &[
    "createServerClient",
    "getUser",
    "getSession",
    "clerkMiddleware",
    "withAuth",
    "authMiddleware",
    "updateSession",
];

/// Static auth-protection summary extracted from `middleware.*` or `proxy.*`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MiddlewareAuthInfo {
    pub has_auth_logic: bool,
    pub protected_prefixes: Vec<String>,
    pub public_paths: Vec<String>,
    pub source_file: Option<RelativePath>,
}

impl MiddlewareAuthInfo {
    /// Returns `true` when the middleware/proxy file statically protects `route`.
    #[must_use]
    pub fn protects_route(&self, route: &str) -> bool {
        if !self.has_auth_logic {
            return false;
        }
        if self
            .public_paths
            .iter()
            .any(|pub_path| path_matches_rule(route, pub_path))
        {
            return false;
        }
        self.protected_prefixes
            .iter()
            .any(|prefix| path_matches_rule(route, prefix))
    }
}

/// Locates and statically parses a `middleware.{ts,tsx,js,mjs}` or `proxy.{ts,js}` file
/// adjacent to `app_root` (`src/` or repository root), strictly confined to `canonical_root`.
#[must_use]
pub fn scan_middleware(
    canonical_root: &Path,
    app_root: &Path,
    max_file_bytes: u64,
) -> Option<MiddlewareAuthInfo> {
    let mut search_dirs = Vec::new();
    if let Some(parent) = app_root.parent() {
        if parent.starts_with(canonical_root) {
            search_dirs.push(parent);
            if let Some(grandparent) = parent.parent() {
                if grandparent.starts_with(canonical_root) {
                    search_dirs.push(grandparent);
                }
            }
        }
    }

    for dir in search_dirs {
        for filename in MIDDLEWARE_CANDIDATES {
            let candidate = dir.join(filename);
            if !candidate.is_file() {
                continue;
            }
            let Ok((canonical_file, source)) =
                read_confined_file(canonical_root, &candidate, max_file_bytes)
            else {
                continue;
            };
            let rel_str = canonical_file
                .strip_prefix(canonical_root)
                .unwrap_or(&canonical_file)
                .to_string_lossy()
                .replace('\\', "/");
            let mut info = parse_middleware_source(&canonical_file, &source);
            info.source_file = rel_str.parse::<RelativePath>().ok();
            return Some(info);
        }
    }
    None
}

/// Parses middleware/proxy source code read-only via `oxc_parser`.
#[must_use]
pub fn parse_middleware_source(path: &Path, source: &str) -> MiddlewareAuthInfo {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let parsed = Parser::new(&allocator, source, source_type).parse();

    let mut info = MiddlewareAuthInfo::default();
    let mut collector = MiddlewareCollector { info: &mut info };
    collector.visit_program(&parsed.program);
    info.protected_prefixes.sort();
    info.protected_prefixes.dedup();
    info.public_paths.sort();
    info.public_paths.dedup();
    info
}

struct MiddlewareCollector<'a> {
    info: &'a mut MiddlewareAuthInfo,
}

impl<'a> Visit<'a> for MiddlewareCollector<'a> {
    fn visit_variable_declarator(&mut self, decl: &VariableDeclarator<'a>) {
        if let BindingPattern::BindingIdentifier(ident) = &decl.id {
            let name = ident.name.as_str();
            let upper = name.to_ascii_uppercase();
            if upper.contains("PUBLIC") {
                if let Some(init) = &decl.init {
                    collect_route_literals(init, &mut self.info.public_paths);
                }
            } else if name == "config" {
                if let Some(Expression::ObjectExpression(obj)) = &decl.init {
                    for prop in &obj.properties {
                        if let ObjectPropertyKind::ObjectProperty(p) = prop {
                            if p.key.static_name().is_some_and(|n| n == "matcher") {
                                let mut raw_matchers = Vec::new();
                                collect_route_literals(&p.value, &mut raw_matchers);
                                for matcher in raw_matchers {
                                    if let Some(prefix) = normalize_matcher_prefix(&matcher) {
                                        self.info.protected_prefixes.push(prefix);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        walk::walk_variable_declarator(self, decl);
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        match &call.callee {
            Expression::Identifier(ident) => {
                let name = ident.name.as_str();
                if AUTH_IDENTIFIERS.contains(&name) {
                    self.info.has_auth_logic = true;
                } else if name == "redirect" {
                    if let Some(first) = call.arguments.first() {
                        if let Some(route) = first.as_expression().and_then(extract_literal_string)
                        {
                            if is_auth_redirect_target(route) {
                                self.info.has_auth_logic = true;
                            }
                        }
                    }
                }
            }
            Expression::StaticMemberExpression(member) => {
                let method = member.property.name.as_str();
                if AUTH_IDENTIFIERS.contains(&method) {
                    self.info.has_auth_logic = true;
                } else if method == "redirect" {
                    if let Some(first) = call.arguments.first() {
                        if let Some(route) = first.as_expression().and_then(extract_literal_string)
                        {
                            if is_auth_redirect_target(route) {
                                self.info.has_auth_logic = true;
                            }
                        }
                    }
                } else if method == "startsWith" {
                    if let Some(first) = call.arguments.first() {
                        if let Some(raw) = first.as_expression().and_then(extract_literal_string) {
                            if let Some(norm) = normalize_internal_route(raw) {
                                self.info.protected_prefixes.push(norm);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        walk::walk_call_expression(self, call);
    }
}

fn extract_literal_string<'a>(expr: &'a Expression<'a>) -> Option<&'a str> {
    match expr {
        Expression::StringLiteral(lit) => lit.value.as_str(),
        _ => None,
    }
}

fn collect_route_literals(expr: &Expression<'_>, out: &mut Vec<String>) {
    match expr {
        Expression::StringLiteral(lit) => {
            if let Some(s) = lit.value.as_str() {
                if let Some(norm) = normalize_internal_route(s) {
                    out.push(norm);
                }
            }
        }
        Expression::ArrayExpression(arr) => {
            for elem in &arr.elements {
                match elem {
                    ArrayExpressionElement::SpreadElement(spread) => {
                        collect_route_literals(&spread.argument, out);
                    }
                    _ => {
                        if let Some(inner) = elem.as_expression() {
                            collect_route_literals(inner, out);
                        }
                    }
                }
            }
        }
        Expression::NewExpression(new_expr) => {
            for arg in &new_expr.arguments {
                if let Some(inner) = arg.as_expression() {
                    collect_route_literals(inner, out);
                }
            }
        }
        Expression::TSAsExpression(ts_as) => collect_route_literals(&ts_as.expression, out),
        Expression::TSSatisfiesExpression(ts_sat) => {
            collect_route_literals(&ts_sat.expression, out);
        }
        Expression::ParenthesizedExpression(paren) => {
            collect_route_literals(&paren.expression, out);
        }
        _ => {}
    }
}

fn normalize_matcher_prefix(matcher: &str) -> Option<String> {
    let trimmed = matcher.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    if trimmed.starts_with("/((?!") {
        return Some("/".to_owned());
    }
    let mut static_segments = Vec::new();
    for seg in trimmed.split('/').filter(|s| !s.is_empty()) {
        if seg.starts_with(':') || seg.contains('*') || seg.contains('(') || seg.contains('[') {
            break;
        }
        static_segments.push(seg);
    }
    if static_segments.is_empty() {
        Some("/".to_owned())
    } else {
        Some(format!("/{}", static_segments.join("/")))
    }
}

fn path_matches_rule(route: &str, rule: &str) -> bool {
    if rule == "/" {
        return route == "/" || route.starts_with('/');
    }
    let clean_rule = rule.trim_end_matches('/');
    if route == clean_rule {
        return true;
    }
    route
        .strip_prefix(clean_rule)
        .is_some_and(|rest| rest.starts_with('/'))
}
