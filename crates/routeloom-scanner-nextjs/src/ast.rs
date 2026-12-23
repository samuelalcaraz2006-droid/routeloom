use std::collections::BTreeSet;
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, CallExpression, Expression, ImportDeclaration, JSXAttributeItem, JSXAttributeValue,
    JSXChild, JSXElement, JSXElementName, TemplateLiteral,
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
pub struct FileAstSignals {
    pub links: Vec<RawLink>,
    pub overlays: BTreeSet<String>,
    pub local_imports: Vec<String>,
    pub has_auth_guard_hint: bool,
    pub parse_error_count: usize,
}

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

struct SignalCollector<'a> {
    link_components: &'a [String],
    overlay_components: &'a [String],
    signals: &'a mut FileAstSignals,
}

impl<'a> Visit<'a> for SignalCollector<'a> {
    fn visit_jsx_element(&mut self, elem: &JSXElement<'a>) {
        let name = jsx_element_name(&elem.opening_element.name);

        if let Some(ref name_str) = name {
            if self.overlay_components.iter().any(|c| c == name_str) {
                self.signals.overlays.insert(name_str.clone());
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

        walk::walk_jsx_element(self, elem);
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        match &call.callee {
            Expression::StaticMemberExpression(member) => {
                let method = member.property.name.as_str();
                if matches!(method, "push" | "replace") {
                    if let Some(first) = call.arguments.first() {
                        if let Some((route, confidence)) = extract_route_from_arg(first) {
                            if route == "/login" || route.starts_with("/login?") {
                                self.signals.has_auth_guard_hint = true;
                            }
                            self.signals.links.push(RawLink {
                                target_route: route,
                                trigger: Some(format!("router.{method}")),
                                confidence,
                            });
                        }
                    }
                }
            }
            Expression::Identifier(ident) => {
                let fn_name = ident.name.as_str();
                if fn_name == "redirect" {
                    if let Some(first) = call.arguments.first() {
                        if let Some((route, confidence)) = extract_route_from_arg(first) {
                            if route == "/login" || route.starts_with("/login?") {
                                self.signals.has_auth_guard_hint = true;
                            }
                            self.signals.links.push(RawLink {
                                target_route: route,
                                trigger: Some("redirect".to_owned()),
                                confidence,
                            });
                        }
                    }
                } else if matches!(fn_name, "unauthorized" | "forbidden") {
                    self.signals.has_auth_guard_hint = true;
                }
            }
            _ => {}
        }

        walk::walk_call_expression(self, call);
    }

    fn visit_import_declaration(&mut self, decl: &ImportDeclaration<'a>) {
        if let Some(spec) = decl.source.value.as_str() {
            if is_local_import_specifier(spec) {
                self.signals.local_imports.push(spec.to_owned());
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

fn normalize_internal_route(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('/') || trimmed.starts_with("//") {
        return None;
    }
    // Strip query string and hash fragment.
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
