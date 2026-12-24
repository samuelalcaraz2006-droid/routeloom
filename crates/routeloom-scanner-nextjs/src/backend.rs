use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    BindingPattern, CallExpression, Declaration, Expression, ImportDeclaration,
    ImportDeclarationSpecifier, TemplateLiteral,
};
use oxc_ast_visit::{walk, Visit};
use oxc_parser::Parser;
use oxc_span::SourceType;
use routeloom_model::{
    BindingConfidence, BindingOrigin, EdgeKind, OffAppChannel, RelativePath, StateCoverage,
    SurfaceKind, SurfaceStates,
};
use routeloom_ports::{DiscoveredEdge, DiscoveredSurface, PortError, ScanOptions};
use serde::{Deserialize, Serialize};

use crate::ast::{analyze_source, normalize_internal_route, FileAstSignals};
use crate::resolver::ConfinedResolver;
use crate::routes::{dir_to_route_pattern, SCRIPT_EXTENSIONS};
use crate::scanner::{discover_app_roots, match_route_pattern, to_posix_string};
use crate::security::{confine_existing_path, is_denied_path, read_confined_file};

const MAX_AUTH_BFS_DEPTH: usize = 3;
const MAX_AUTH_BFS_FILES: usize = 24;

/// HTTP route handler discovered under `app/**/api/**/route.{ts,js}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredApiEndpoint {
    pub method: String,
    pub path: String,
    pub tables: Vec<String>,
    pub source_file: RelativePath,
    pub auth_guard: Option<String>,
    pub uses_admin_client: bool,
    pub is_public_webhook: bool,
}

/// Security audit summary produced by confined 3-hop BFS from a single entry file
/// (API route handler or `"use server"` Server Action module).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileSecurityAudit {
    pub tables: Vec<String>,
    pub auth_guard: Option<String>,
    pub uses_admin_client: bool,
    pub is_public_webhook: bool,
}

struct CachedFileSecurity {
    source: String,
    signals: FileAstSignals,
    imported_symbols: BTreeMap<String, String>,
    called_identifiers: BTreeSet<String>,
    defined_wrapper_names: Vec<String>,
    has_http_auth_status: bool,
}

/// Scans Next.js App Router API route handlers (`app/**/api/**/route.{ts,js}`) in read-only mode.
pub fn scan_api_endpoints(
    repo_root: &Path,
    options: &ScanOptions,
) -> Result<Vec<DiscoveredApiEndpoint>, PortError> {
    let canonical_root =
        fs::canonicalize(repo_root).map_err(|_| PortError::InvalidRoot(repo_root.to_path_buf()))?;
    if !canonical_root.is_dir() {
        return Err(PortError::InvalidRoot(canonical_root));
    }

    let app_roots = discover_app_roots(&canonical_root, options);
    let mut resolvers: BTreeMap<PathBuf, ConfinedResolver> = BTreeMap::new();
    let mut file_cache: BTreeMap<PathBuf, CachedFileSecurity> = BTreeMap::new();
    let mut endpoints: BTreeMap<(String, String), DiscoveredApiEndpoint> = BTreeMap::new();

    for app_root in app_roots {
        let resolver = resolvers
            .entry(app_root.clone())
            .or_insert_with(|| ConfinedResolver::for_app_root(canonical_root.clone(), &app_root));
        scan_app_root_api_endpoints(
            &canonical_root,
            &app_root,
            resolver,
            options,
            &mut file_cache,
            &mut endpoints,
        );
    }

    Ok(endpoints.into_values().collect())
}

/// Audits a batch of repository-relative source files (e.g. `"use server"` modules) using
/// the same confined 3-hop BFS auth-guard, table-reference, and admin-client analysis as
/// [`scan_api_endpoints`], sharing a per-batch AST cache.
pub fn audit_source_files_security(
    repo_root: &Path,
    relative_files: &[RelativePath],
    options: &ScanOptions,
) -> Result<BTreeMap<RelativePath, FileSecurityAudit>, PortError> {
    let canonical_root =
        fs::canonicalize(repo_root).map_err(|_| PortError::InvalidRoot(repo_root.to_path_buf()))?;
    if !canonical_root.is_dir() {
        return Err(PortError::InvalidRoot(canonical_root));
    }

    let mut resolvers: BTreeMap<PathBuf, ConfinedResolver> = BTreeMap::new();
    let mut file_cache: BTreeMap<PathBuf, CachedFileSecurity> = BTreeMap::new();
    let mut out = BTreeMap::new();

    for rel in relative_files {
        let rel_path = Path::new(rel.as_str());
        if rel_path.is_absolute() || is_denied_path(rel_path) {
            continue;
        }
        let candidate = canonical_root.join(rel_path);
        let Ok(confined) = confine_existing_path(&canonical_root, &candidate) else {
            continue;
        };
        let resolver_key = nearest_tsconfig_dir(&canonical_root, &confined)
            .unwrap_or_else(|| canonical_root.clone());
        let resolver = resolvers.entry(resolver_key.clone()).or_insert_with(|| {
            ConfinedResolver::for_app_root(canonical_root.clone(), &resolver_key)
        });
        let audit = audit_entry_file_bfs(
            &canonical_root,
            resolver,
            &confined,
            "",
            options,
            &mut file_cache,
        );
        out.insert(rel.clone(), audit);
    }

    Ok(out)
}

fn nearest_tsconfig_dir(canonical_root: &Path, file_path: &Path) -> Option<PathBuf> {
    let mut cur = file_path.parent()?.to_path_buf();
    loop {
        if !cur.starts_with(canonical_root) {
            return None;
        }
        let candidate = cur.join("tsconfig.json");
        if candidate.is_file() && confine_existing_path(canonical_root, &candidate).is_ok() {
            return Some(cur);
        }
        if cur == canonical_root || !cur.pop() {
            return None;
        }
    }
}

fn scan_app_root_api_endpoints(
    canonical_root: &Path,
    app_root: &Path,
    resolver: &ConfinedResolver,
    options: &ScanOptions,
    file_cache: &mut BTreeMap<PathBuf, CachedFileSecurity>,
    endpoints: &mut BTreeMap<(String, String), DiscoveredApiEndpoint>,
) {
    let exclude = options.exclude.clone();
    let walker = WalkBuilder::new(app_root)
        .follow_links(false)
        .hidden(false)
        .max_depth(Some(options.max_depth))
        .filter_entry(move |entry| {
            let name = entry.file_name().to_string_lossy();
            if name == ".git" {
                return false;
            }
            !exclude.iter().any(|ex| name == ex.as_str())
        })
        .build();

    for entry in walker.flatten() {
        let path = entry.path();
        if entry.file_type().is_some_and(|ft| ft.is_dir()) || !is_api_route_file(path) {
            continue;
        }
        let rel = path.strip_prefix(canonical_root).unwrap_or(path);
        if is_denied_path(rel) {
            continue;
        }
        if entry.path_is_symlink() && confine_existing_path(canonical_root, path).is_err() {
            continue;
        }
        for endpoint in parse_api_route_file(
            canonical_root,
            app_root,
            resolver,
            path,
            options,
            file_cache,
        ) {
            endpoints
                .entry((endpoint.path.clone(), endpoint.method.clone()))
                .or_insert(endpoint);
        }
    }
}

fn load_cached_file_security<'a>(
    canonical_root: &Path,
    path: &Path,
    options: &ScanOptions,
    file_cache: &'a mut BTreeMap<PathBuf, CachedFileSecurity>,
) -> Option<(PathBuf, &'a CachedFileSecurity)> {
    let canonical = confine_existing_path(canonical_root, path).ok()?;
    if !file_cache.contains_key(&canonical) {
        let (_, source) =
            read_confined_file(canonical_root, &canonical, options.max_file_bytes).ok()?;
        let signals = analyze_source(
            &canonical,
            &source,
            &options.link_components,
            &options.overlay_components,
        );
        let (imported_symbols, called_identifiers, defined_wrapper_names) =
            extract_auth_call_metadata(&canonical, &source);
        let has_http_auth_status = detect_http_auth_status(&source);
        file_cache.insert(
            canonical.clone(),
            CachedFileSecurity {
                source,
                signals,
                imported_symbols,
                called_identifiers,
                defined_wrapper_names,
                has_http_auth_status,
            },
        );
    }
    let entry = file_cache.get(&canonical)?;
    Some((canonical, entry))
}

fn parse_api_route_file(
    canonical_root: &Path,
    app_root: &Path,
    resolver: &ConfinedResolver,
    path: &Path,
    options: &ScanOptions,
    file_cache: &mut BTreeMap<PathBuf, CachedFileSecurity>,
) -> Vec<DiscoveredApiEndpoint> {
    let Some(parent) = path.parent() else {
        return Vec::new();
    };
    let route_path = dir_to_route_pattern(app_root, parent);
    if !has_api_segment(&route_path) {
        return Vec::new();
    }

    let Some((canonical_file, entry)) =
        load_cached_file_security(canonical_root, path, options, file_cache)
    else {
        return Vec::new();
    };
    if entry.signals.exported_http_methods.is_empty() {
        return Vec::new();
    }
    let methods: Vec<String> = entry
        .signals
        .exported_http_methods
        .iter()
        .cloned()
        .collect();

    let audit = audit_entry_file_bfs(
        canonical_root,
        resolver,
        &canonical_file,
        &route_path,
        options,
        file_cache,
    );

    let rel_str = to_posix_string(
        canonical_file
            .strip_prefix(canonical_root)
            .unwrap_or(&canonical_file),
    );
    let Ok(source_file) = rel_str.parse::<RelativePath>() else {
        return Vec::new();
    };

    methods
        .into_iter()
        .map(|method| DiscoveredApiEndpoint {
            method,
            path: route_path.clone(),
            tables: audit.tables.clone(),
            source_file: source_file.clone(),
            auth_guard: audit.auth_guard.clone(),
            uses_admin_client: audit.uses_admin_client,
            is_public_webhook: audit.is_public_webhook,
        })
        .collect()
}

fn audit_entry_file_bfs(
    canonical_root: &Path,
    resolver: &ConfinedResolver,
    entry_file: &Path,
    route_path: &str,
    options: &ScanOptions,
    file_cache: &mut BTreeMap<PathBuf, CachedFileSecurity>,
) -> FileSecurityAudit {
    let mut tables = BTreeSet::new();
    let mut auth_guard: Option<String> = None;
    let mut wrapper_401_guard: Option<String> = None;
    let mut uses_admin_client = false;
    let mut is_public_webhook = !route_path.is_empty() && detect_public_webhook(route_path, "");

    let mut visited: BTreeSet<PathBuf> = BTreeSet::new();
    let mut queued: BTreeSet<PathBuf> = BTreeSet::new();
    let mut queue: VecDeque<(PathBuf, usize, Vec<String>, bool)> = VecDeque::new();
    queued.insert(entry_file.to_path_buf());
    queue.push_back((entry_file.to_path_buf(), 0, Vec::new(), false));

    while let Some((current_path, depth, chain, via_wrapper)) = queue.pop_front() {
        if visited.len() >= MAX_AUTH_BFS_FILES {
            break;
        }
        if !visited.insert(current_path.clone()) {
            continue;
        }
        let Some((canonical, cached)) =
            load_cached_file_security(canonical_root, &current_path, options, file_cache)
        else {
            continue;
        };

        tables.extend(cached.signals.table_refs.iter().cloned());
        if !uses_admin_client {
            uses_admin_client = detect_admin_client(&cached.source);
        }
        if !is_public_webhook && !route_path.is_empty() {
            is_public_webhook = detect_public_webhook(route_path, &cached.source);
        }

        if auth_guard.is_none() {
            if let Some(known) = detect_auth_guard(&cached.source) {
                auth_guard = Some(format_guard_chain(&chain, &known));
            }
        }

        if wrapper_401_guard.is_none() && depth >= 1 && via_wrapper && cached.has_http_auth_status {
            let label = chain
                .last()
                .cloned()
                .or_else(|| cached.defined_wrapper_names.first().cloned())
                .unwrap_or_else(|| "auth-wrapper".to_owned());
            wrapper_401_guard = Some(format!("{label} (401/403)"));
        }

        if depth >= MAX_AUTH_BFS_DEPTH {
            continue;
        }

        // Map each resolved local import specifier to the called identifier(s) from that module.
        let mut called_by_spec: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (ident, spec) in &cached.imported_symbols {
            if cached.called_identifiers.contains(ident) {
                called_by_spec
                    .entry(spec.as_str())
                    .or_default()
                    .push(ident.as_str());
            }
        }

        // 0-1 BFS: push auth-wrapper-named imports to the FRONT of the deque so chains like
        // `handler -> requirePermission* -> resolveAuthContext -> getClaims` are inspected before
        // unrelated utility imports can exhaust MAX_AUTH_BFS_FILES.
        let mut wrapper_items = Vec::new();
        let mut regular_items = Vec::new();
        for spec in &cached.signals.local_imports {
            let wrapper_call = called_by_spec.get(spec.as_str()).and_then(|idents| {
                idents
                    .iter()
                    .copied()
                    .find(|id| is_auth_wrapper_name(id))
                    .map(str::to_owned)
            });
            let Some(imp_path) = resolver.resolve_local(&canonical, spec) else {
                continue;
            };
            if !queued.insert(imp_path.clone()) {
                continue;
            }
            let is_wrapper = wrapper_call.is_some();
            let mut next_chain = chain.clone();
            if let Some(call_name) = wrapper_call {
                if next_chain.last().map(String::as_str) != Some(call_name.as_str()) {
                    next_chain.push(call_name);
                }
            }
            let item = (imp_path, depth + 1, next_chain, via_wrapper || is_wrapper);
            if is_wrapper {
                wrapper_items.push(item);
            } else {
                regular_items.push(item);
            }
        }
        for item in wrapper_items.into_iter().rev() {
            queue.push_front(item);
        }
        for item in regular_items {
            queue.push_back(item);
        }
    }

    FileSecurityAudit {
        tables: tables.into_iter().collect(),
        auth_guard: auth_guard.or(wrapper_401_guard),
        uses_admin_client,
        is_public_webhook,
    }
}

fn format_guard_chain(chain: &[String], guard_label: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for item in chain.iter().take(2) {
        if parts.last().copied() != Some(item.as_str()) {
            parts.push(item.as_str());
        }
    }
    if parts.last().copied() != Some(guard_label) {
        parts.push(guard_label);
    }
    parts.join(" -> ")
}

fn extract_auth_call_metadata(
    path: &Path,
    source: &str,
) -> (BTreeMap<String, String>, BTreeSet<String>, Vec<String>) {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let parsed = Parser::new(&allocator, source, source_type).parse();
    let mut collector = AuthCallVisitor {
        imported_symbols: BTreeMap::new(),
        called_identifiers: BTreeSet::new(),
        defined_wrapper_names: Vec::new(),
    };
    collector.visit_program(&parsed.program);
    (
        collector.imported_symbols,
        collector.called_identifiers,
        collector.defined_wrapper_names,
    )
}

struct AuthCallVisitor {
    imported_symbols: BTreeMap<String, String>,
    called_identifiers: BTreeSet<String>,
    defined_wrapper_names: Vec<String>,
}

impl<'a> Visit<'a> for AuthCallVisitor {
    fn visit_import_declaration(&mut self, decl: &ImportDeclaration<'a>) {
        let Some(spec) = decl.source.value.as_str() else {
            return;
        };
        if let Some(specifiers) = &decl.specifiers {
            for s in specifiers {
                let local = match s {
                    ImportDeclarationSpecifier::ImportSpecifier(named) => named.local.name.as_str(),
                    ImportDeclarationSpecifier::ImportDefaultSpecifier(def) => {
                        def.local.name.as_str()
                    }
                    ImportDeclarationSpecifier::ImportNamespaceSpecifier(ns) => {
                        ns.local.name.as_str()
                    }
                };
                self.imported_symbols
                    .insert(local.to_owned(), spec.to_owned());
            }
        }
    }

    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if let Expression::Identifier(ident) = &call.callee {
            self.called_identifiers.insert(ident.name.to_string());
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_declaration(&mut self, decl: &Declaration<'a>) {
        match decl {
            Declaration::FunctionDeclaration(func) => {
                if let Some(id) = &func.id {
                    let name = id.name.as_str();
                    if is_auth_wrapper_name(name) {
                        self.defined_wrapper_names.push(name.to_owned());
                    }
                }
            }
            Declaration::VariableDeclaration(var_decl) => {
                for declarator in &var_decl.declarations {
                    if let BindingPattern::BindingIdentifier(ident) = &declarator.id {
                        let name = ident.name.as_str();
                        if is_auth_wrapper_name(name) {
                            self.defined_wrapper_names.push(name.to_owned());
                        }
                    }
                }
            }
            _ => {}
        }
        walk::walk_declaration(self, decl);
    }
}

fn is_auth_wrapper_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "authorize",
        "require",
        "verify",
        "guard",
        "check_auth",
        "checkauth",
        "exiger",
        "assertauth",
        "resolveauth",
        "ensureauth",
        "getauth",
        "checksession",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn detect_http_auth_status(source: &str) -> bool {
    for (idx, _) in source.match_indices("status") {
        let rest = &source[idx + "status".len()..];
        let trimmed = rest.trim_start();
        let Some(after_colon) = trimmed.strip_prefix(':') else {
            continue;
        };
        let snippet: String = after_colon.chars().take(48).collect();
        let expr_end = snippet.find([',', '}', ';', '\n']).unwrap_or(snippet.len());
        let expr = &snippet[..expr_end];
        if contains_status_code(expr, "401") || contains_status_code(expr, "403") {
            return true;
        }
    }
    false
}

fn contains_status_code(expr: &str, code: &str) -> bool {
    expr.split(|c: char| !c.is_ascii_digit())
        .any(|tok| tok == code)
}

/// Scans non-test source files whose path or stem contains `email` or `mail` for internal
/// route links matching `known_routes`, returning off-app email surfaces.
#[must_use]
pub fn scan_email_surfaces(
    canonical_root: &Path,
    options: &ScanOptions,
    known_routes: &BTreeSet<String>,
) -> Vec<DiscoveredSurface> {
    if known_routes.is_empty() {
        return Vec::new();
    }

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

    let mut surfaces: BTreeMap<String, DiscoveredSurface> = BTreeMap::new();

    for entry in walker.flatten() {
        let path = entry.path();
        if entry.file_type().is_some_and(|ft| ft.is_dir()) {
            continue;
        }
        let rel = path.strip_prefix(canonical_root).unwrap_or(path);
        if is_denied_path(rel) || !is_email_source_file(rel) {
            continue;
        }
        if entry.path_is_symlink() && confine_existing_path(canonical_root, path).is_err() {
            continue;
        }
        if let Some(surface) = analyze_email_file(canonical_root, path, options, known_routes) {
            surfaces
                .entry(surface.route_pattern.clone())
                .or_insert(surface);
        }
    }

    surfaces.into_values().collect()
}

fn analyze_email_file(
    canonical_root: &Path,
    path: &Path,
    options: &ScanOptions,
    known_routes: &BTreeSet<String>,
) -> Option<DiscoveredSurface> {
    let (canonical_file, source) =
        read_confined_file(canonical_root, path, options.max_file_bytes).ok()?;
    let rel_str = to_posix_string(
        canonical_file
            .strip_prefix(canonical_root)
            .unwrap_or(&canonical_file),
    );
    let entry_file = rel_str.parse::<RelativePath>().ok()?;

    let signals = analyze_source(
        &canonical_file,
        &source,
        &options.link_components,
        &options.overlay_components,
    );
    let mut raw_routes: BTreeSet<(String, BindingConfidence)> = BTreeSet::new();
    for link in signals.links {
        raw_routes.insert((link.target_route, link.confidence));
    }
    for route in extract_email_template_routes(&canonical_file, &source) {
        raw_routes.insert((route, BindingConfidence::Heuristic));
    }

    let mut edges_by_target: BTreeMap<String, DiscoveredEdge> = BTreeMap::new();
    for (raw_target, base_conf) in raw_routes {
        let (mapped, mapped_conf) = match_route_pattern(&raw_target, known_routes, base_conf);
        if !known_routes.contains(&mapped) {
            continue;
        }
        edges_by_target
            .entry(mapped.clone())
            .or_insert_with(|| DiscoveredEdge {
                target_route: mapped,
                kind: EdgeKind::Navigation,
                trigger: Some("email-link".to_owned()),
                source_file: entry_file.clone(),
                confidence: mapped_conf,
            });
    }

    if edges_by_target.is_empty() {
        return None;
    }

    let stem = canonical_file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("email")
        .to_ascii_lowercase();
    let route_pattern = format!("email://{stem}");
    let fingerprint = blake3::hash(source.as_bytes()).to_hex()[..8].to_owned();

    Some(DiscoveredSurface {
        title: stem_to_email_title(&stem),
        kind: SurfaceKind::OffApp,
        channel: Some(OffAppChannel::Email),
        zone: Some("off-app/email".to_owned()),
        external_entry: false,
        object_hints: signals.table_refs.into_iter().collect(),
        direct_object_hints: Vec::new(),
        route_pattern,
        entry_file,
        fingerprint,
        origin: BindingOrigin::ScannerEmail,
        confidence: BindingConfidence::Heuristic,
        states: SurfaceStates {
            normal: StateCoverage::Covered,
            empty: StateCoverage::Na,
            loading: StateCoverage::Na,
            error: StateCoverage::Na,
            unauthorized: StateCoverage::Na,
        },
        has_not_found: false,
        overlays: Vec::new(),
        edges: edges_by_target.into_values().collect(),
        complexity_warnings: Vec::new(),
        ui_texts: Vec::new(),
    })
}

fn is_api_route_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if !SCRIPT_EXTENSIONS
        .iter()
        .any(|allowed| ext.eq_ignore_ascii_case(allowed))
    {
        return false;
    }
    path.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|stem| stem == "route")
}

fn has_api_segment(route_path: &str) -> bool {
    route_path
        .split('/')
        .any(|seg| seg.eq_ignore_ascii_case("api"))
}

fn is_email_source_file(rel: &Path) -> bool {
    let Some(ext) = rel.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if !SCRIPT_EXTENSIONS
        .iter()
        .any(|allowed| ext.eq_ignore_ascii_case(allowed))
    {
        return false;
    }
    let rel_str = to_posix_string(rel).to_ascii_lowercase();
    if rel_str.ends_with(".d.ts")
        || rel_str.contains(".test.")
        || rel_str.contains(".spec.")
        || rel_str.contains("/__tests__/")
        || rel_str.starts_with("__tests__/")
    {
        return false;
    }
    rel_str.contains("email") || rel_str.contains("mail")
}

fn extract_email_template_routes(path: &Path, source: &str) -> BTreeSet<String> {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let parsed = Parser::new(&allocator, source, source_type).parse();

    let mut routes = BTreeSet::new();
    let mut visitor = EmailTemplateVisitor {
        routes: &mut routes,
    };
    visitor.visit_program(&parsed.program);
    routes
}

struct EmailTemplateVisitor<'a> {
    routes: &'a mut BTreeSet<String>,
}

impl<'a> Visit<'a> for EmailTemplateVisitor<'a> {
    fn visit_template_literal(&mut self, tpl: &TemplateLiteral<'a>) {
        // Handle patterns like `${APP_URL}/orders/${orderId}` where the leading expression
        // represents the base origin and the first quasi starts with `/`.
        if let Some(first_quasi) = tpl.quasis.first() {
            let lead = first_quasi.value.raw.as_str();
            if lead.starts_with('/') && !lead.starts_with("//") {
                let mut built = String::new();
                for (idx, quasi) in tpl.quasis.iter().enumerate() {
                    built.push_str(quasi.value.raw.as_str());
                    if idx < tpl.expressions.len() {
                        built.push_str("[*]");
                    }
                }
                if let Some(norm) = normalize_internal_route(&built) {
                    self.routes.insert(norm);
                }
            } else if lead.is_empty() && tpl.quasis.len() >= 2 {
                let second = tpl.quasis[1].value.raw.as_str();
                if second.starts_with('/') && !second.starts_with("//") {
                    let mut built = String::new();
                    for (idx, quasi) in tpl.quasis.iter().enumerate().skip(1) {
                        built.push_str(quasi.value.raw.as_str());
                        if idx < tpl.expressions.len() {
                            built.push_str("[*]");
                        }
                    }
                    if let Some(norm) = normalize_internal_route(&built) {
                        self.routes.insert(norm);
                    }
                }
            }
        }
        walk::walk_template_literal(self, tpl);
    }
}

fn stem_to_email_title(stem: &str) -> String {
    let mut words = Vec::new();
    for part in stem.split(['-', '_', '.']).filter(|p| !p.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            let mut word = first.to_uppercase().to_string();
            word.push_str(chars.as_str());
            words.push(word);
        }
    }
    if words.is_empty() {
        "Email".to_owned()
    } else {
        format!("Email {}", words.join(" "))
    }
}

const AUTH_GUARD_PATTERNS: &[(&str, &str)] = &[
    ("getUser", "getUser"),
    ("getClaims", "getClaims"),
    ("getSession", "getSession"),
    ("getServerSession", "getServerSession"),
    ("currentUser", "currentUser"),
    ("requireAuth", "requireAuth"),
    ("requireSession", "requireSession"),
    ("requireUser", "requireUser"),
    ("requireAdmin", "requireAdmin"),
    ("requireRole", "requireRole"),
    ("verifySession", "verifySession"),
    ("verifyJwt", "verifyJwt"),
    ("checkAuth", "checkAuth"),
    ("withAuth", "withAuth"),
    ("getAuthContext", "getAuthContext"),
    ("validateApiKey", "validateApiKey"),
    ("authorize(", "authorize"),
    ("auth()", "auth"),
    ("CRON_SECRET", "CRON_SECRET"),
    ("x-api-key", "x-api-key"),
    ("timingSafeEqual", "timingSafeEqual"),
    ("verifyHmac", "verifyHmac"),
    ("verifySignature", "verifySignature"),
    ("verifySignedToken", "verifySignedToken"),
    ("jwtVerify", "jwtVerify"),
    ("createHmac", "createHmac"),
];

const WEBHOOK_PATTERNS: &[&str] = &[
    "constructEvent",
    "verifyWebhook",
    "stripe-signature",
    "svix-signature",
    "x-hub-signature",
    "timingSafeEqual",
];

const ADMIN_CLIENT_PATTERNS: &[&str] = &[
    "service_role",
    "SUPABASE_SERVICE_ROLE",
    "createAdminClient",
    "createServiceClient",
    "createServiceRoleClient",
    "supabaseAdmin",
    "adminClient",
];

fn detect_auth_guard(source: &str) -> Option<String> {
    for (needle, label) in AUTH_GUARD_PATTERNS {
        if source.contains(needle) {
            return Some((*label).to_owned());
        }
    }
    let lower = source.to_ascii_lowercase();
    if lower.contains("headers.get(\"authorization\")")
        || lower.contains("headers.get('authorization')")
        || lower.contains("get(\"x-api-key\")")
        || lower.contains("get('x-api-key')")
    {
        return Some("authorization".to_owned());
    }
    None
}

fn detect_public_webhook(route_path: &str, source: &str) -> bool {
    if route_path.to_ascii_lowercase().contains("/webhook") {
        return true;
    }
    WEBHOOK_PATTERNS.iter().any(|p| source.contains(p))
}

fn detect_admin_client(source: &str) -> bool {
    ADMIN_CLIENT_PATTERNS.iter().any(|p| source.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_auth_guards_webhooks_and_admin_clients() {
        let unprotected = "export async function POST() { return db.from('invoices').insert({}); }";
        assert_eq!(detect_auth_guard(unprotected), None);
        assert!(!detect_admin_client(unprotected));
        assert!(!detect_public_webhook("/api/invoices", unprotected));

        let protected = "const { data: { user } } = await supabase.auth.getUser();";
        assert_eq!(detect_auth_guard(protected).as_deref(), Some("getUser"));

        let custom_guard = "const ctx = await requireAuth(req);";
        assert_eq!(
            detect_auth_guard(custom_guard).as_deref(),
            Some("requireAuth")
        );

        let cron_guard = "if (req.headers.get('authorization') !== `Bearer ${process.env.CRON_SECRET}`) return new Response('', { status: 401 });";
        assert_eq!(
            detect_auth_guard(cron_guard).as_deref(),
            Some("CRON_SECRET")
        );

        let webhook = "const event = stripe.webhooks.constructEvent(body, sig, secret);";
        assert!(detect_public_webhook("/api/stripe/hook", webhook));
        assert!(detect_public_webhook("/api/webhooks/billing", unprotected));

        let admin = "const admin = createAdminClient(); // uses SUPABASE_SERVICE_ROLE_KEY";
        assert!(detect_admin_client(admin));
    }

    #[test]
    fn scan_api_endpoints_reports_security_metadata_and_1hop_helper() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("app/api/orders")).expect("mkdir");
        fs::create_dir_all(root.join("app/api/public-hook")).expect("mkdir");
        fs::create_dir_all(root.join("lib")).expect("mkdir");

        fs::write(
            root.join("lib/auth.ts"),
            "export async function guard() { return supabase.auth.requireAuth(); }",
        )
        .expect("write helper");

        fs::write(
            root.join("app/api/orders/route.ts"),
            r"
import { guard } from '../../../lib/auth';
export async function POST() {
  await guard();
  return supabase.from('orders').insert({});
}
",
        )
        .expect("write orders route");

        fs::write(
            root.join("app/api/public-hook/route.ts"),
            r"
export async function POST() {
  const admin = createServiceRoleClient();
  return admin.from('orders').update({});
}
",
        )
        .expect("write unprotected admin route");

        let endpoints = scan_api_endpoints(root, &ScanOptions::default()).expect("scan");
        let orders = endpoints
            .iter()
            .find(|e| e.path == "/api/orders" && e.method == "POST")
            .expect("orders endpoint");
        assert_eq!(orders.auth_guard.as_deref(), Some("guard -> requireAuth"));
        assert!(!orders.uses_admin_client);

        let hook = endpoints
            .iter()
            .find(|e| e.path == "/api/public-hook" && e.method == "POST")
            .expect("hook endpoint");
        assert_eq!(hook.auth_guard, None);
        assert!(hook.uses_admin_client);
        assert!(!hook.is_public_webhook);
    }

    #[test]
    fn resolves_3hop_guard_chain_and_401_wrapper() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("app/api/deep")).expect("mkdir deep");
        fs::create_dir_all(root.join("app/api/wrapper")).expect("mkdir wrapper");
        fs::create_dir_all(root.join("lib/auth")).expect("mkdir lib");

        // 3-hop chain: route -> exigerAccess -> resolveAuth -> getClaims
        fs::write(
            root.join("lib/auth/session.ts"),
            "export async function resolveAuth() { return supabase.auth.getClaims(); }",
        )
        .expect("write session");
        fs::write(
            root.join("lib/auth/access.ts"),
            r"
import { resolveAuth } from './session';
export async function exigerAccess() {
  const auth = await resolveAuth();
  return auth;
}
",
        )
        .expect("write access");
        fs::write(
            root.join("app/api/deep/route.ts"),
            r"
import { exigerAccess } from '../../../lib/auth/access';
export async function GET() {
  const g = await exigerAccess();
  const admin = createAdminClient();
  return admin.from('invoices').select('*');
}
",
        )
        .expect("write deep route");

        // Wrapper returning HTTP 401/403 without calling a known auth SDK name
        fs::write(
            root.join("lib/auth/custom-guard.ts"),
            r"
export async function authorizeCustom(req: Request) {
  const ok = Boolean(req.headers.get('cookie'));
  if (!ok) return Response.json({ error: 'nope' }, { status: 401 });
  return null;
}
",
        )
        .expect("write custom guard");
        fs::write(
            root.join("app/api/wrapper/route.ts"),
            r"
import { authorizeCustom } from '../../../lib/auth/custom-guard';
export async function POST(req: Request) {
  const denied = await authorizeCustom(req);
  if (denied) return denied;
  return db.from('invoices').insert({});
}
",
        )
        .expect("write wrapper route");

        let endpoints = scan_api_endpoints(root, &ScanOptions::default()).expect("scan");
        let deep = endpoints
            .iter()
            .find(|e| e.path == "/api/deep" && e.method == "GET")
            .expect("deep endpoint");
        assert_eq!(
            deep.auth_guard.as_deref(),
            Some("exigerAccess -> resolveAuth -> getClaims")
        );
        assert!(deep.uses_admin_client);

        let wrapper = endpoints
            .iter()
            .find(|e| e.path == "/api/wrapper" && e.method == "POST")
            .expect("wrapper endpoint");
        assert_eq!(
            wrapper.auth_guard.as_deref(),
            Some("authorizeCustom (401/403)")
        );
    }

    #[test]
    fn detects_hmac_signed_token_guard_across_imported_helper() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        fs::create_dir_all(root.join("src/lib/security")).expect("mkdir security");
        fs::create_dir_all(root.join("src/lib/envoi")).expect("mkdir envoi");

        fs::write(
            root.join("src/lib/security/hmac-token.ts"),
            "export function timingSafeEqualHex(a: string, b: string) { return a === b; }",
        )
        .expect("write hmac");
        fs::write(
            root.join("src/lib/envoi/confirm-token.ts"),
            r"
import { timingSafeEqualHex } from '../security/hmac-token';
export function verifierLienConfirmation(sig: string) {
  return timingSafeEqualHex(sig, sig);
}
",
        )
        .expect("write token");
        fs::write(
            root.join("src/lib/envoi/confirm-action.ts"),
            r"
'use server';
import { verifierLienConfirmation } from './confirm-token';
export async function confirmerEmailProAction(sig: string) {
  const admin = createAdminClient();
  if (!verifierLienConfirmation(sig)) return { ok: false };
  return admin.from('entreprise').update({ email_pro_confirme_at: new Date() });
}
",
        )
        .expect("write action");

        let action_rel: RelativePath = "src/lib/envoi/confirm-action.ts".parse().expect("rel");
        let audits = audit_source_files_security(
            root,
            std::slice::from_ref(&action_rel),
            &ScanOptions::default(),
        )
        .expect("audit action");
        let confirm = audits.get(&action_rel).expect("confirm audit");
        assert!(confirm.uses_admin_client);
        assert_eq!(confirm.auth_guard.as_deref(), Some("timingSafeEqual"));
    }
}
