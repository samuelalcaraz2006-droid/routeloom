use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use ignore::WalkBuilder;
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    ArrowFunctionBody, ArrowFunctionExpression, Declaration, ExportDeclaration,
    ExportDefaultDeclaration, ExportDefaultDeclarationKind, ExportNamedDeclaration, Expression,
    Function, FunctionBody, Program, Statement, VariableDeclarator,
};
use oxc_ast_visit::{walk, Visit};
use oxc_parser::Parser;
use oxc_span::SourceType;
use routeloom_model::RelativePath;
use routeloom_ports::{PortError, ScanOptions};
use serde::{Deserialize, Serialize};

use crate::routes::{dir_to_route_pattern, SCRIPT_EXTENSIONS};
use crate::scanner::{discover_app_roots, to_posix_string};
use crate::security::{confine_existing_path, is_denied_path, read_confined_file};

/// Scope where a Next.js `"use server"` directive was declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerActionScope {
    FileLevel,
    FunctionLevel,
}

/// Static description of a Next.js Server Action discovered in the repository.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DiscoveredServerAction {
    pub name: String,
    pub source_file: RelativePath,
    pub scope: ServerActionScope,
    pub is_async: bool,
    pub is_default_export: bool,
}

/// Parallel route slot (`@slot`) discovered inside a Next.js App Router tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredParallelRoute {
    /// Slot directory name including the leading `@` (e.g. `@modal`).
    pub slot: String,
    /// Canonical route pattern where the slot is mounted (e.g. `/dashboard`).
    pub parent_route: String,
    /// Relative POSIX path of the slot directory.
    pub dir: RelativePath,
    /// Whether `default.{ts,tsx,js,jsx}` exists directly inside the slot directory.
    pub has_default_file: bool,
    /// Relative route patterns of pages located inside this slot.
    pub page_routes: Vec<String>,
}

/// Relative traversal depth for a Next.js App Router intercepting route segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterceptKind {
    /// `(.)segment` — matches a segment at the same level.
    SameLevel,
    /// `(..)segment` — matches a segment one level above.
    OneLevelUp,
    /// `(..)(..)segment` — matches a segment two levels above.
    TwoLevelsUp,
    /// `(...)segment` — matches a segment from the root `app/` directory.
    FromRoot,
}

/// Intercepting route directory discovered inside a Next.js App Router tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredInterceptingRoute {
    /// Raw directory name (e.g. `(.)photo`).
    pub segment: String,
    pub kind: InterceptKind,
    /// Target segment name without the intercept prefix (e.g. `photo`).
    pub target_segment: String,
    /// Relative POSIX path of the intercepting route directory.
    pub source_dir: RelativePath,
    /// Parent canonical route pattern owning the intercepting route.
    pub owner_route: String,
    /// Optional parallel slot (`@modal`) containing this intercepting route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
}

/// Combined read-only summary of advanced Next.js App Router patterns.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextjsAdvancedSummary {
    pub server_actions: Vec<DiscoveredServerAction>,
    pub parallel_routes: Vec<DiscoveredParallelRoute>,
    pub intercepting_routes: Vec<DiscoveredInterceptingRoute>,
}

/// Scans a repository in read-only mode for Next.js Server Actions (`"use server"`),
/// parallel route slots (`@slot`), and intercepting routes (`(.)`, `(..)`, `(...)`).
pub fn scan_nextjs_advanced(
    repo_root: &Path,
    options: &ScanOptions,
) -> Result<NextjsAdvancedSummary, PortError> {
    let canonical_root =
        fs::canonicalize(repo_root).map_err(|_| PortError::InvalidRoot(repo_root.to_path_buf()))?;
    if !canonical_root.is_dir() {
        return Err(PortError::InvalidRoot(canonical_root));
    }

    let app_roots = discover_app_roots(&canonical_root, options);
    let mut actions = BTreeSet::new();
    let mut parallel_by_dir: BTreeMap<String, DiscoveredParallelRoute> = BTreeMap::new();
    let mut intercepting_by_dir: BTreeMap<String, DiscoveredInterceptingRoute> = BTreeMap::new();

    scan_server_actions_in_tree(&canonical_root, options, &mut actions);
    for app_root in &app_roots {
        scan_app_routing_patterns(
            &canonical_root,
            app_root,
            options,
            &mut parallel_by_dir,
            &mut intercepting_by_dir,
        );
    }

    Ok(NextjsAdvancedSummary {
        server_actions: actions.into_iter().collect(),
        parallel_routes: parallel_by_dir.into_values().collect(),
        intercepting_routes: intercepting_by_dir.into_values().collect(),
    })
}

fn scan_server_actions_in_tree(
    canonical_root: &Path,
    options: &ScanOptions,
    out: &mut BTreeSet<DiscoveredServerAction>,
) {
    let exclude = options.exclude.clone();
    let walker = WalkBuilder::new(canonical_root)
        .follow_links(false)
        .hidden(false)
        .max_depth(Some(options.max_depth + 4))
        .filter_entry(move |entry| {
            let name = entry.file_name().to_string_lossy();
            if name == ".git" || name == "node_modules" || name == ".next" {
                return false;
            }
            !exclude.iter().any(|ex| name == ex.as_str())
        })
        .build();

    for entry in walker.flatten() {
        let path = entry.path();
        if entry.file_type().is_some_and(|ft| ft.is_dir()) {
            continue;
        }
        if !is_script_file(path) {
            continue;
        }
        let rel = path.strip_prefix(canonical_root).unwrap_or(path);
        if is_denied_path(rel) || is_ignored_script(rel) {
            continue;
        }
        if entry.path_is_symlink() && confine_existing_path(canonical_root, path).is_err() {
            continue;
        }
        let Ok((canonical_file, source)) =
            read_confined_file(canonical_root, path, options.max_file_bytes)
        else {
            continue;
        };
        if !source.contains("use server") {
            continue;
        }
        let rel_str = to_posix_string(
            canonical_file
                .strip_prefix(canonical_root)
                .unwrap_or(&canonical_file),
        );
        let Ok(source_file) = rel_str.parse::<RelativePath>() else {
            continue;
        };
        for action in extract_server_actions(&canonical_file, &source, &source_file) {
            out.insert(action);
        }
    }
}

fn scan_app_routing_patterns(
    canonical_root: &Path,
    app_root: &Path,
    options: &ScanOptions,
    parallel_by_dir: &mut BTreeMap<String, DiscoveredParallelRoute>,
    intercepting_by_dir: &mut BTreeMap<String, DiscoveredInterceptingRoute>,
) {
    let exclude = options.exclude.clone();
    let walker = WalkBuilder::new(app_root)
        .follow_links(false)
        .hidden(false)
        .max_depth(Some(options.max_depth))
        .filter_entry(move |entry| {
            let name = entry.file_name().to_string_lossy();
            if name == ".git" || name == "node_modules" || name == ".next" {
                return false;
            }
            !exclude.iter().any(|ex| name == ex.as_str())
        })
        .build();

    let mut slot_pages: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut slot_defaults: BTreeSet<String> = BTreeSet::new();

    for entry in walker.flatten() {
        let path = entry.path();
        if path == app_root {
            continue;
        }
        let rel_to_repo = path.strip_prefix(canonical_root).unwrap_or(path);
        if is_denied_path(rel_to_repo) {
            continue;
        }
        let is_dir = entry.file_type().is_some_and(|ft| ft.is_dir());

        if is_dir {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let rel_str = to_posix_string(rel_to_repo);
            let Ok(rel_path) = rel_str.parse::<RelativePath>() else {
                continue;
            };

            if is_parallel_slot(name) {
                let parent_dir = path.parent().unwrap_or(app_root);
                let parent_route = dir_to_route_pattern(app_root, parent_dir);
                parallel_by_dir
                    .entry(rel_str.clone())
                    .or_insert_with(|| DiscoveredParallelRoute {
                        slot: name.to_owned(),
                        parent_route,
                        dir: rel_path.clone(),
                        has_default_file: false,
                        page_routes: Vec::new(),
                    });
            }

            if let Some((kind, target_segment)) = parse_intercept_segment(name) {
                let owner_dir = path.parent().unwrap_or(app_root);
                let owner_route = dir_to_route_pattern(app_root, owner_dir);
                let slot = find_enclosing_slot(app_root, path);
                intercepting_by_dir
                    .entry(rel_str)
                    .or_insert_with(|| DiscoveredInterceptingRoute {
                        segment: name.to_owned(),
                        kind,
                        target_segment: target_segment.to_owned(),
                        source_dir: rel_path,
                        owner_route,
                        slot,
                    });
            }
            continue;
        }

        if !is_script_file(path) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(parent) = path.parent() else {
            continue;
        };
        if stem == "default" {
            let parent_rel = to_posix_string(parent.strip_prefix(canonical_root).unwrap_or(parent));
            slot_defaults.insert(parent_rel);
        } else if stem == "page" {
            if let Some(slot_dir) = find_enclosing_slot_dir(app_root, parent) {
                let slot_rel =
                    to_posix_string(slot_dir.strip_prefix(canonical_root).unwrap_or(&slot_dir));
                let route = dir_to_route_pattern(app_root, parent);
                slot_pages.entry(slot_rel).or_default().insert(route);
            }
        }
    }

    for (dir_key, info) in parallel_by_dir.iter_mut() {
        info.has_default_file = slot_defaults.contains(dir_key);
        if let Some(pages) = slot_pages.remove(dir_key) {
            info.page_routes = pages.into_iter().collect();
        }
    }
}

fn is_script_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            SCRIPT_EXTENSIONS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
}

fn is_ignored_script(rel: &Path) -> bool {
    let lower = to_posix_string(rel).to_ascii_lowercase();
    lower.ends_with(".d.ts")
        || lower.contains(".test.")
        || lower.contains(".spec.")
        || lower.contains("/__tests__/")
        || lower.starts_with("__tests__/")
}

fn is_parallel_slot(segment: &str) -> bool {
    segment.starts_with('@') && segment.len() > 1
}

/// Parses a Next.js App Router intercepting segment (`(.)`, `(..)`, `(..)(..)`, `(...)`).
#[must_use]
pub fn parse_intercept_segment(segment: &str) -> Option<(InterceptKind, &str)> {
    if let Some(rest) = segment.strip_prefix("(..)(..)") {
        if !rest.is_empty() {
            return Some((InterceptKind::TwoLevelsUp, rest));
        }
    }
    if let Some(rest) = segment.strip_prefix("(...)") {
        if !rest.is_empty() {
            return Some((InterceptKind::FromRoot, rest));
        }
    }
    if let Some(rest) = segment.strip_prefix("(..)") {
        if !rest.is_empty() {
            return Some((InterceptKind::OneLevelUp, rest));
        }
    }
    if let Some(rest) = segment.strip_prefix("(.)") {
        if !rest.is_empty() {
            return Some((InterceptKind::SameLevel, rest));
        }
    }
    None
}

fn find_enclosing_slot(app_root: &Path, dir: &Path) -> Option<String> {
    let rel = dir.strip_prefix(app_root).ok()?;
    let mut slot = None;
    for component in rel.components() {
        if let Component::Normal(os_str) = component {
            let seg = os_str.to_string_lossy();
            if is_parallel_slot(&seg) {
                slot = Some(seg.into_owned());
            }
        }
    }
    slot
}

fn find_enclosing_slot_dir(app_root: &Path, dir: &Path) -> Option<PathBuf> {
    let rel = dir.strip_prefix(app_root).ok()?;
    let mut current = app_root.to_path_buf();
    let mut found = None;
    for component in rel.components() {
        if let Component::Normal(os_str) = component {
            current.push(os_str);
            let seg = os_str.to_string_lossy();
            if is_parallel_slot(&seg) {
                found = Some(current.clone());
            }
        }
    }
    found
}

/// Extracts Next.js Server Actions (`"use server"`) from a single source file using `oxc_parser`.
#[must_use]
pub fn extract_server_actions(
    path: &Path,
    source: &str,
    source_file: &RelativePath,
) -> Vec<DiscoveredServerAction> {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let parsed = Parser::new(&allocator, source, source_type).parse();
    let mut visitor = ServerActionVisitor {
        source_file,
        file_level: has_use_server_directive(&parsed.program),
        actions: Vec::new(),
    };
    visitor.visit_program(&parsed.program);
    visitor.actions
}

fn has_use_server_directive(program: &Program<'_>) -> bool {
    program
        .directives
        .iter()
        .any(|d| d.directive.as_str() == "use server")
}

fn body_has_use_server(body: &FunctionBody<'_>) -> bool {
    body.directives
        .iter()
        .any(|d| d.directive.as_str() == "use server")
}

fn arrow_body_has_use_server(body: &ArrowFunctionBody<'_>) -> bool {
    match body {
        ArrowFunctionBody::FunctionBody(fb) => body_has_use_server(fb),
        _ => false,
    }
}

struct ServerActionVisitor<'a> {
    source_file: &'a RelativePath,
    file_level: bool,
    actions: Vec<DiscoveredServerAction>,
}

impl ServerActionVisitor<'_> {
    fn push_action(
        &mut self,
        name: String,
        scope: ServerActionScope,
        is_async: bool,
        is_default_export: bool,
    ) {
        self.actions.push(DiscoveredServerAction {
            name,
            source_file: self.source_file.clone(),
            scope,
            is_async,
            is_default_export,
        });
    }

    fn record_function_if_action(
        &mut self,
        name: Option<&str>,
        func: &Function<'_>,
        is_default_export: bool,
    ) {
        let has_inline = func.body.as_deref().is_some_and(body_has_use_server);
        if has_inline {
            let action_name = name.unwrap_or("default").to_owned();
            self.push_action(
                action_name,
                ServerActionScope::FunctionLevel,
                func.r#async,
                is_default_export,
            );
        }
    }

    fn record_arrow_if_action(&mut self, name: &str, arrow: &ArrowFunctionExpression<'_>) {
        if arrow_body_has_use_server(&arrow.body) {
            self.push_action(
                name.to_owned(),
                ServerActionScope::FunctionLevel,
                arrow.r#async,
                false,
            );
        }
    }

    fn inspect_declarator(&mut self, decl: &VariableDeclarator<'_>, exported: bool) {
        let name = decl.id.get_identifier_name().map(|s| s.as_str().to_owned());
        let Some(name) = name else {
            return;
        };
        let Some(init) = decl.init.as_ref() else {
            return;
        };
        match init {
            Expression::ArrowFunctionExpression(arrow) => {
                if self.file_level && exported {
                    self.push_action(name, ServerActionScope::FileLevel, arrow.r#async, false);
                } else if arrow_body_has_use_server(&arrow.body) {
                    self.push_action(name, ServerActionScope::FunctionLevel, arrow.r#async, false);
                }
            }
            Expression::FunctionExpression(func) => {
                if self.file_level && exported {
                    self.push_action(name, ServerActionScope::FileLevel, func.r#async, false);
                } else if func.body.as_deref().is_some_and(body_has_use_server) {
                    self.push_action(name, ServerActionScope::FunctionLevel, func.r#async, false);
                }
            }
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for ServerActionVisitor<'a> {
    fn visit_export_declaration(&mut self, decl: &ExportDeclaration<'a>) {
        match &decl.declaration {
            Declaration::FunctionDeclaration(func) => {
                let name = func.id.as_ref().map(|id| id.name.as_str().to_owned());
                let scope = if self.file_level {
                    Some(ServerActionScope::FileLevel)
                } else if func.body.as_deref().is_some_and(body_has_use_server) {
                    Some(ServerActionScope::FunctionLevel)
                } else {
                    None
                };
                if let (Some(action_name), Some(scope)) = (name, scope) {
                    self.push_action(action_name, scope, func.r#async, false);
                }
                if let Some(body) = func.body.as_deref() {
                    for stmt in &body.statements {
                        self.visit_statement(stmt);
                    }
                }
                return;
            }
            Declaration::VariableDeclaration(var_decl) => {
                for declarator in &var_decl.declarations {
                    self.inspect_declarator(declarator, true);
                    if let Some(init) = declarator.init.as_ref() {
                        self.visit_expression(init);
                    }
                }
                return;
            }
            _ => {}
        }
        walk::walk_export_declaration(self, decl);
    }

    fn visit_export_named_declaration(&mut self, decl: &ExportNamedDeclaration<'a>) {
        if self.file_level {
            for spec in &decl.specifiers {
                let exported_name = spec.exported.name().as_str().to_owned();
                if !exported_name.is_empty() {
                    self.push_action(exported_name, ServerActionScope::FileLevel, false, false);
                }
            }
            return;
        }
        walk::walk_export_named_declaration(self, decl);
    }

    fn visit_export_default_declaration(&mut self, decl: &ExportDefaultDeclaration<'a>) {
        match &decl.declaration {
            ExportDefaultDeclarationKind::FunctionDeclaration(func) => {
                let name = func
                    .id
                    .as_ref()
                    .map_or("default", |id| id.name.as_str())
                    .to_owned();
                let scope = if self.file_level {
                    Some(ServerActionScope::FileLevel)
                } else if func.body.as_deref().is_some_and(body_has_use_server) {
                    Some(ServerActionScope::FunctionLevel)
                } else {
                    None
                };
                if let Some(scope) = scope {
                    self.push_action(name, scope, func.r#async, true);
                }
                if let Some(body) = func.body.as_deref() {
                    for stmt in &body.statements {
                        self.visit_statement(stmt);
                    }
                }
                return;
            }
            ExportDefaultDeclarationKind::ArrowFunctionExpression(arrow) => {
                let scope = if self.file_level {
                    Some(ServerActionScope::FileLevel)
                } else if arrow_body_has_use_server(&arrow.body) {
                    Some(ServerActionScope::FunctionLevel)
                } else {
                    None
                };
                if let Some(scope) = scope {
                    self.push_action("default".to_owned(), scope, arrow.r#async, true);
                }
                return;
            }
            _ => {}
        }
        walk::walk_export_default_declaration(self, decl);
    }

    fn visit_variable_declarator(&mut self, decl: &VariableDeclarator<'a>) {
        if !self.file_level {
            if let Some(name) = decl.id.get_identifier_name().map(|s| s.as_str()) {
                if let Some(Expression::ArrowFunctionExpression(arrow)) = decl.init.as_ref() {
                    self.record_arrow_if_action(name, arrow);
                }
            }
        }
        walk::walk_variable_declarator(self, decl);
    }

    fn visit_statement(&mut self, stmt: &Statement<'a>) {
        match stmt {
            Statement::ExportDeclaration(decl) => {
                self.visit_export_declaration(decl);
                return;
            }
            Statement::ExportNamedDeclaration(decl) => {
                self.visit_export_named_declaration(decl);
                return;
            }
            Statement::ExportDefaultDeclaration(decl) => {
                self.visit_export_default_declaration(decl);
                return;
            }
            Statement::FunctionDeclaration(func) if !self.file_level => {
                let name = func.id.as_ref().map(|id| id.name.as_str());
                self.record_function_if_action(name, func, false);
            }
            _ => {}
        }
        walk::walk_statement(self, stmt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_file_level_server_actions() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("app/actions")).expect("mkdir");
        fs::write(
            root.join("app/actions/invoice.ts"),
            r#""use server";

export async function createInvoice(data: FormData) {
  return { ok: true };
}

export const deleteInvoice = async (id: string) => {
  return id;
};

async function helperAction() {}
export { helperAction };

export default async function submitInvoice() {}
"#,
        )
        .expect("write actions");

        let summary = scan_nextjs_advanced(root, &ScanOptions::default()).expect("scan");
        let names: Vec<(&str, ServerActionScope, bool, bool)> = summary
            .server_actions
            .iter()
            .map(|a| (a.name.as_str(), a.scope, a.is_async, a.is_default_export))
            .collect();

        assert!(names.contains(&("createInvoice", ServerActionScope::FileLevel, true, false)));
        assert!(names.contains(&("deleteInvoice", ServerActionScope::FileLevel, true, false)));
        assert!(names.contains(&("helperAction", ServerActionScope::FileLevel, false, false)));
        assert!(names.contains(&("submitInvoice", ServerActionScope::FileLevel, true, true)));
    }

    #[test]
    fn detects_inline_function_level_server_actions() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("app/settings")).expect("mkdir");
        fs::write(
            root.join("app/settings/page.tsx"),
            r#"export default function SettingsPage() {
  async function saveProfile(formData: FormData) {
    "use server";
    return formData.get("name");
  }
  const resetKey = async () => {
    "use server";
    return true;
  };
  return null;
}

export async function updateEmail(email: string) {
  "use server";
  return email;
}
"#,
        )
        .expect("write page");

        let summary = scan_nextjs_advanced(root, &ScanOptions::default()).expect("scan");
        let names: BTreeSet<&str> = summary
            .server_actions
            .iter()
            .map(|a| a.name.as_str())
            .collect();
        assert!(names.contains("saveProfile"));
        assert!(names.contains("resetKey"));
        assert!(names.contains("updateEmail"));
        assert!(summary
            .server_actions
            .iter()
            .all(|a| a.scope == ServerActionScope::FunctionLevel && a.is_async));
    }

    #[test]
    fn detects_parallel_and_intercepting_routes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("app/@modal/(.)photo/[id]")).expect("mkdir modal");
        fs::create_dir_all(root.join("app/@analytics/overview")).expect("mkdir analytics");
        fs::create_dir_all(root.join("app/feed/(..)settings")).expect("mkdir one-up");
        fs::create_dir_all(root.join("app/shop/items/(..)(..)checkout")).expect("mkdir two-up");
        fs::create_dir_all(root.join("app/docs/(...)modal")).expect("mkdir root");

        fs::write(
            root.join("app/page.tsx"),
            "export default function Home() { return null; }",
        )
        .expect("write home");
        fs::write(
            root.join("app/@modal/default.tsx"),
            "export default function Default() { return null; }",
        )
        .expect("write default");
        fs::write(
            root.join("app/@modal/(.)photo/[id]/page.tsx"),
            "export default function PhotoModal() { return null; }",
        )
        .expect("write modal page");
        fs::write(
            root.join("app/@analytics/overview/page.tsx"),
            "export default function AnalyticsOverview() { return null; }",
        )
        .expect("write analytics page");

        let summary = scan_nextjs_advanced(root, &ScanOptions::default()).expect("scan");

        assert_eq!(summary.parallel_routes.len(), 2);
        let modal = summary
            .parallel_routes
            .iter()
            .find(|p| p.slot == "@modal")
            .expect("modal slot");
        assert_eq!(modal.parent_route, "/");
        assert!(modal.has_default_file);
        assert_eq!(modal.page_routes, vec!["/(.)photo/[id]".to_owned()]);

        let analytics = summary
            .parallel_routes
            .iter()
            .find(|p| p.slot == "@analytics")
            .expect("analytics slot");
        assert!(!analytics.has_default_file);
        assert_eq!(analytics.page_routes, vec!["/overview".to_owned()]);

        let intercept_kinds: BTreeMap<&str, (InterceptKind, &str, Option<&str>)> = summary
            .intercepting_routes
            .iter()
            .map(|r| {
                (
                    r.segment.as_str(),
                    (r.kind, r.target_segment.as_str(), r.slot.as_deref()),
                )
            })
            .collect();

        assert_eq!(
            intercept_kinds.get("(.)photo"),
            Some(&(InterceptKind::SameLevel, "photo", Some("@modal")))
        );
        assert_eq!(
            intercept_kinds.get("(..)settings"),
            Some(&(InterceptKind::OneLevelUp, "settings", None))
        );
        assert_eq!(
            intercept_kinds.get("(..)(..)checkout"),
            Some(&(InterceptKind::TwoLevelsUp, "checkout", None))
        );
        assert_eq!(
            intercept_kinds.get("(...)modal"),
            Some(&(InterceptKind::FromRoot, "modal", None))
        );
    }
}
