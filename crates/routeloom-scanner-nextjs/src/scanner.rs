use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use routeloom_model::{
    BindingConfidence, BindingOrigin, EdgeKind, RelativePath, StateCoverage, SurfaceKind,
};
use routeloom_ports::{
    DiscoveredEdge, DiscoveredSurface, PortError, ScanOptions, ScanResult, ScanWarning,
    ScannerCapabilities, ScannerPort,
};

use crate::ast::{analyze_source, is_chrome_file, FileAstSignals};
use crate::backend::{scan_api_endpoints, scan_email_surfaces, DiscoveredApiEndpoint};
use crate::middleware::{scan_middleware, MiddlewareAuthInfo};
use crate::resolver::ConfinedResolver;
use crate::routes::{
    classify_convention_file, compute_inherited_states, dir_to_route_pattern, extract_zone,
    is_auth_route, is_external_entry_route, is_static_public_route, route_pattern_to_title,
    ConventionKind,
};
use crate::security::{
    confine_existing_path, confine_relative_root, is_denied_path, read_confined_file,
};

/// Read-only static Next.js App Router scanner (`ADR-0012`, `SECURITY.md`).
#[derive(Debug, Default, Clone, Copy)]
pub struct NextjsScanner;

struct DiscoveredTree {
    pages: Vec<(PathBuf, PathBuf, String)>,
    layouts: BTreeMap<PathBuf, PathBuf>,
    loading_dirs: BTreeSet<PathBuf>,
    error_dirs: BTreeSet<PathBuf>,
    not_found_dirs: BTreeSet<PathBuf>,
    unauthorized_dirs: BTreeSet<PathBuf>,
    warnings: Vec<ScanWarning>,
    skipped_files: usize,
}

impl DiscoveredTree {
    fn new() -> Self {
        Self {
            pages: Vec::new(),
            layouts: BTreeMap::new(),
            loading_dirs: BTreeSet::new(),
            error_dirs: BTreeSet::new(),
            not_found_dirs: BTreeSet::new(),
            unauthorized_dirs: BTreeSet::new(),
            warnings: Vec::new(),
            skipped_files: 0,
        }
    }
}

struct CachedFile {
    rel_path: Option<RelativePath>,
    line_count: usize,
    signals: FileAstSignals,
}

struct ScanCounters {
    scanned_files: usize,
    skipped_files: usize,
}

struct RawEdge {
    target_route: String,
    kind: EdgeKind,
    trigger: Option<String>,
    source_file: RelativePath,
    confidence: BindingConfidence,
}

type Hop1Contrib = (PathBuf, Vec<String>, Vec<String>);

struct PageAnalysisContext<'a> {
    canonical_root: &'a Path,
    options: &'a ScanOptions,
    tree: &'a DiscoveredTree,
    known_routes: &'a BTreeSet<String>,
    api_endpoints: &'a [DiscoveredApiEndpoint],
}

impl ScannerPort for NextjsScanner {
    fn capabilities(&self) -> ScannerCapabilities {
        ScannerCapabilities {
            name: "scanner-nextjs",
            framework: "nextjs-app-router",
            supports_ast: true,
            supports_states: true,
        }
    }

    fn scan(&self, repo_root: &Path, options: &ScanOptions) -> Result<ScanResult, PortError> {
        let canonical_root = fs::canonicalize(repo_root)
            .map_err(|_| PortError::InvalidRoot(repo_root.to_path_buf()))?;
        if !canonical_root.is_dir() {
            return Err(PortError::InvalidRoot(canonical_root));
        }

        let mut resolvers: BTreeMap<PathBuf, ConfinedResolver> = BTreeMap::new();
        let mut middleware_by_app_root: BTreeMap<PathBuf, Option<MiddlewareAuthInfo>> =
            BTreeMap::new();
        let mut file_cache: BTreeMap<PathBuf, Option<CachedFile>> = BTreeMap::new();

        let mut tree = discover_conventions(&canonical_root, options);
        tree.pages
            .sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.1.cmp(&b.1)));
        let known_routes: BTreeSet<String> = tree.pages.iter().map(|(_, _, r)| r.clone()).collect();
        let api_endpoints = scan_api_endpoints(&canonical_root, options).unwrap_or_default();

        let mut counters = ScanCounters {
            scanned_files: 0,
            skipped_files: tree.skipped_files,
        };
        let mut warnings = std::mem::take(&mut tree.warnings);
        let mut surfaces_by_route: BTreeMap<String, DiscoveredSurface> = BTreeMap::new();

        let ctx = PageAnalysisContext {
            canonical_root: &canonical_root,
            options,
            tree: &tree,
            known_routes: &known_routes,
            api_endpoints: &api_endpoints,
        };

        let mut pending_surfaces: Vec<(DiscoveredSurface, Vec<Hop1Contrib>)> = Vec::new();
        let mut import_page_freq: BTreeMap<PathBuf, usize> = BTreeMap::new();

        for (app_root, page_path, route_pattern) in &tree.pages {
            let resolver = resolvers.entry(app_root.clone()).or_insert_with(|| {
                ConfinedResolver::for_app_root(canonical_root.clone(), app_root)
            });
            let middleware = middleware_by_app_root
                .entry(app_root.clone())
                .or_insert_with(|| {
                    scan_middleware(&canonical_root, app_root, options.max_file_bytes)
                })
                .as_ref();

            if let Some((surface, hop1_contribs)) = analyze_page(
                &ctx,
                resolver,
                middleware,
                &mut file_cache,
                app_root,
                page_path,
                route_pattern,
                &mut counters,
                &mut warnings,
            ) {
                for (path, _, _) in &hop1_contribs {
                    *import_page_freq.entry(path.clone()).or_insert(0) += 1;
                }
                pending_surfaces.push((surface, hop1_contribs));
            }
        }

        // Remove tables/API calls contributed solely by hop-1 modules shared across >= 4 pages.
        for (mut surface, hop1_contribs) in pending_surfaces {
            let mut direct_set: BTreeSet<String> =
                surface.direct_object_hints.into_iter().collect();
            for (imp_path, tables, calls) in hop1_contribs {
                if import_page_freq.get(&imp_path).copied().unwrap_or(0) >= 4 {
                    continue;
                }
                direct_set.extend(tables);
                for api_call in &calls {
                    for endpoint in ctx.api_endpoints {
                        if api_path_matches(api_call, &endpoint.path) {
                            direct_set.extend(endpoint.tables.iter().cloned());
                        }
                    }
                }
            }
            surface.direct_object_hints = direct_set.into_iter().collect();
            surfaces_by_route
                .entry(surface.route_pattern.clone())
                .or_insert(surface);
        }

        for email_surface in scan_email_surfaces(&canonical_root, options, &known_routes) {
            if email_surface.edges.is_empty() {
                continue;
            }
            surfaces_by_route
                .entry(email_surface.route_pattern.clone())
                .or_insert(email_surface);
        }

        refine_subzones(&mut surfaces_by_route);

        warnings.sort();
        warnings.dedup();

        Ok(ScanResult {
            scanner_name: self.capabilities().name.to_owned(),
            surfaces: surfaces_by_route.into_values().collect(),
            warnings,
            scanned_files: counters.scanned_files,
            skipped_files: counters.skipped_files,
        })
    }
}

pub(crate) fn discover_app_roots(canonical_root: &Path, options: &ScanOptions) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut found_root = false;

    for app_root_rel in &options.app_roots {
        if let Ok(path) = confine_relative_root(canonical_root, app_root_rel) {
            if path.is_dir() {
                found_root = true;
                roots.push(path);
            }
        }
    }

    if !found_root {
        roots = discover_monorepo_app_roots(canonical_root, options);
    }

    roots
}

fn discover_conventions(canonical_root: &Path, options: &ScanOptions) -> DiscoveredTree {
    let mut tree = DiscoveredTree::new();
    let mut found_root = false;

    for app_root_rel in &options.app_roots {
        let app_root = match confine_relative_root(canonical_root, app_root_rel) {
            Ok(path) if path.is_dir() => path,
            Ok(_) => continue,
            Err(reason) => {
                if !reason.ends_with("does not exist") {
                    tree.warnings.push(ScanWarning {
                        path: Some(app_root_rel.clone()),
                        message: reason,
                    });
                }
                continue;
            }
        };

        found_root = true;
        walk_app_root(canonical_root, &app_root, options, &mut tree);
    }

    if !found_root {
        for app_root in discover_monorepo_app_roots(canonical_root, options) {
            walk_app_root(canonical_root, &app_root, options, &mut tree);
        }
    }

    tree
}

fn discover_monorepo_app_roots(canonical_root: &Path, options: &ScanOptions) -> Vec<PathBuf> {
    let mut roots = BTreeSet::new();
    for container_name in ["apps", "packages"] {
        let container_path = canonical_root.join(container_name);
        if !container_path.is_dir() {
            continue;
        }
        let Ok(confined_container) = confine_existing_path(canonical_root, &container_path) else {
            continue;
        };
        let Ok(entries) = fs::read_dir(&confined_container) else {
            continue;
        };
        let mut children: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect();
        children.sort();

        for child in children {
            let Some(name) = child.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') || options.exclude.iter().any(|ex| ex == name) {
                continue;
            }
            if !child.is_dir() {
                continue;
            }
            let Ok(confined_child) = confine_existing_path(canonical_root, &child) else {
                continue;
            };
            for candidate in ["src/app", "app"] {
                let app_dir = confined_child.join(candidate);
                if app_dir.is_dir() {
                    if let Ok(confined_app) = confine_existing_path(canonical_root, &app_dir) {
                        roots.insert(confined_app);
                        break;
                    }
                }
            }
        }
    }
    roots.into_iter().collect()
}

fn walk_app_root(
    canonical_root: &Path,
    app_root: &Path,
    options: &ScanOptions,
    tree: &mut DiscoveredTree,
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

    for entry_res in walker {
        let entry = match entry_res {
            Ok(e) => e,
            Err(err) => {
                tree.warnings.push(ScanWarning {
                    path: None,
                    message: err.to_string(),
                });
                continue;
            }
        };
        let path = entry.path();
        if entry.file_type().is_some_and(|ft| ft.is_dir()) {
            continue;
        }

        let rel = path.strip_prefix(canonical_root).unwrap_or(path);
        if is_denied_path(rel) {
            tree.skipped_files += 1;
            tree.warnings.push(ScanWarning {
                path: Some(to_posix_string(rel)),
                message: "skipped denied sensitive path".to_owned(),
            });
            continue;
        }

        if entry.path_is_symlink() {
            if let Err(reason) = confine_existing_path(canonical_root, path) {
                tree.skipped_files += 1;
                tree.warnings.push(ScanWarning {
                    path: Some(to_posix_string(rel)),
                    message: reason,
                });
                continue;
            }
        }

        let Some(kind) = classify_convention_file(path) else {
            continue;
        };
        let Some(parent) = path.parent() else {
            continue;
        };

        match kind {
            ConventionKind::Page => {
                let route = dir_to_route_pattern(app_root, parent);
                tree.pages
                    .push((app_root.to_path_buf(), path.to_path_buf(), route));
            }
            ConventionKind::Layout => {
                tree.layouts
                    .entry(parent.to_path_buf())
                    .or_insert_with(|| path.to_path_buf());
            }
            ConventionKind::Loading => {
                tree.loading_dirs.insert(parent.to_path_buf());
            }
            ConventionKind::Error => {
                tree.error_dirs.insert(parent.to_path_buf());
            }
            ConventionKind::NotFound => {
                tree.not_found_dirs.insert(parent.to_path_buf());
            }
            ConventionKind::Unauthorized => {
                tree.unauthorized_dirs.insert(parent.to_path_buf());
            }
        }
    }
}

fn load_cached_file<'a>(
    canonical_root: &Path,
    options: &ScanOptions,
    file_path: &Path,
    cache: &'a mut BTreeMap<PathBuf, Option<CachedFile>>,
    counters: &mut ScanCounters,
    warnings: &mut Vec<ScanWarning>,
) -> Option<&'a CachedFile> {
    if !cache.contains_key(file_path) {
        let rel = file_path.strip_prefix(canonical_root).unwrap_or(file_path);
        let rel_str = to_posix_string(rel);
        let loaded = match read_confined_file(canonical_root, file_path, options.max_file_bytes) {
            Ok((canonical_file, source)) => {
                counters.scanned_files += 1;
                let line_count = source.lines().count();
                let signals = analyze_source(
                    &canonical_file,
                    &source,
                    &options.link_components,
                    &options.overlay_components,
                );
                Some(CachedFile {
                    rel_path: rel_str.parse::<RelativePath>().ok(),
                    line_count,
                    signals,
                })
            }
            Err(reason) => {
                counters.skipped_files += 1;
                warnings.push(ScanWarning {
                    path: Some(rel_str),
                    message: reason,
                });
                None
            }
        };
        cache.insert(file_path.to_path_buf(), loaded);
    }
    cache.get(file_path).and_then(Option::as_ref)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn analyze_page(
    ctx: &PageAnalysisContext<'_>,
    resolver: &ConfinedResolver,
    middleware: Option<&MiddlewareAuthInfo>,
    file_cache: &mut BTreeMap<PathBuf, Option<CachedFile>>,
    app_root: &Path,
    page_path: &Path,
    route_pattern: &str,
    counters: &mut ScanCounters,
    warnings: &mut Vec<ScanWarning>,
) -> Option<(DiscoveredSurface, Vec<Hop1Contrib>)> {
    let page_rel = page_path
        .strip_prefix(ctx.canonical_root)
        .unwrap_or(page_path);
    let page_rel_str = to_posix_string(page_rel);

    let (canonical_page, source) =
        match read_confined_file(ctx.canonical_root, page_path, ctx.options.max_file_bytes) {
            Ok(res) => res,
            Err(reason) => {
                counters.skipped_files += 1;
                warnings.push(ScanWarning {
                    path: Some(page_rel_str),
                    message: reason,
                });
                return None;
            }
        };
    counters.scanned_files += 1;

    let fingerprint = blake3::hash(source.as_bytes()).to_hex()[..8].to_owned();
    let signals = analyze_source(
        &canonical_page,
        &source,
        &ctx.options.link_components,
        &ctx.options.overlay_components,
    );
    if signals.parse_error_count > 0 {
        warnings.push(ScanWarning {
            path: Some(page_rel_str.clone()),
            message: format!(
                "{} AST syntax error(s) encountered",
                signals.parse_error_count
            ),
        });
    }

    let Ok(entry_file) = page_rel_str.parse::<RelativePath>() else {
        warnings.push(ScanWarning {
            path: Some(page_rel_str),
            message: "invalid relative entry path".to_owned(),
        });
        return None;
    };

    let mut max_component_lines = source.lines().count();
    let is_redirect_only = signals.has_redirect_or_not_found && !signals.has_jsx;
    let mut overlays = signals.overlays;
    let mut auth_hint = signals.has_auth_guard_hint;
    let mut loading_hint = signals.has_loading_hint;
    let mut empty_hint = signals.has_empty_hint;
    let mut error_boundary_hint = signals.has_error_boundary_hint;
    let mut data_or_form_hint = signals.has_data_or_form_hint;
    let mut table_refs = signals.table_refs;
    let mut direct_table_refs = table_refs.clone();
    let mut api_calls = signals.api_calls;
    let direct_api_calls = api_calls.clone();
    let mut ui_texts: Vec<String> = Vec::new();
    let mut seen_ui_texts: BTreeSet<String> = BTreeSet::new();
    push_unique_ui_texts(&mut ui_texts, &mut seen_ui_texts, &signals.ui_texts);

    let mut raw_edges: Vec<RawEdge> = signals
        .links
        .into_iter()
        .map(|link| RawEdge {
            target_route: link.target_route,
            kind: EdgeKind::Navigation,
            trigger: link.trigger,
            source_file: entry_file.clone(),
            confidence: link.confidence,
        })
        .collect();

    // Resolve depth-1 and depth-2 local imports (including barrel re-exports for imported
    // symbols so delegated view components preserve their `<Link>` edges and state hints).
    let mut visited_imports = BTreeSet::new();
    visited_imports.insert(canonical_page.clone());
    let mut imported_names_by_file: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    let mut depth1_targets = Vec::new();

    for specifier in &signals.local_imports {
        let Some(target_file) = resolver.resolve_local(&canonical_page, specifier) else {
            continue;
        };
        for (name, src_spec) in &signals.named_imports {
            if src_spec == specifier {
                imported_names_by_file
                    .entry(target_file.clone())
                    .or_default()
                    .push(name.clone());
            }
        }
        if !visited_imports.insert(target_file.clone()) {
            continue;
        }
        depth1_targets.push(target_file);
    }

    let mut depth1_queue: Vec<PathBuf> = depth1_targets;
    let mut depth1_idx = 0_usize;
    let mut depth2_targets: Vec<(PathBuf, bool)> = Vec::new();
    let mut hop1_contribs: Vec<Hop1Contrib> = Vec::new();
    while depth1_idx < depth1_queue.len() {
        let imp_path = depth1_queue[depth1_idx].clone();
        depth1_idx += 1;
        let Some(cached) = load_cached_file(
            ctx.canonical_root,
            ctx.options,
            &imp_path,
            file_cache,
            counters,
            warnings,
        ) else {
            continue;
        };
        let imp_rel = imp_path
            .strip_prefix(ctx.canonical_root)
            .unwrap_or(&imp_path);
        let is_imp_chrome = is_chrome_file(imp_rel);
        let edge_kind = if is_imp_chrome {
            EdgeKind::NavigationChrome
        } else {
            max_component_lines = max_component_lines.max(cached.line_count);
            EdgeKind::Navigation
        };

        // Follow barrel re-exports ONLY for the symbol(s) actually imported by `page.tsx`.
        let is_barrel =
            !cached.signals.reexports.is_empty() || !cached.signals.export_all_sources.is_empty();
        if is_barrel && depth1_queue.len() < 48 {
            if let Some(names) = imported_names_by_file.get(&imp_path).cloned() {
                let mut barrel_specs: Vec<String> = Vec::new();
                for name in names {
                    if let Some(src) = cached.signals.reexports.get(&name) {
                        barrel_specs.push(src.clone());
                    } else {
                        barrel_specs.extend(cached.signals.export_all_sources.iter().cloned());
                    }
                }
                for bspec in barrel_specs {
                    if let Some(target) = resolver.resolve_local(&imp_path, &bspec) {
                        if visited_imports.insert(target.clone()) {
                            depth1_queue.push(target);
                        }
                    }
                }
            }
        }

        overlays.extend(cached.signals.overlays.iter().cloned());
        auth_hint |= cached.signals.has_auth_guard_hint;
        loading_hint |= cached.signals.has_loading_hint;
        empty_hint |= cached.signals.has_empty_hint;
        error_boundary_hint |= cached.signals.has_error_boundary_hint;
        data_or_form_hint |= cached.signals.has_data_or_form_hint;
        table_refs.extend(cached.signals.table_refs.iter().cloned());
        api_calls.extend(cached.signals.api_calls.iter().cloned());
        if !cached.signals.table_refs.is_empty() || !cached.signals.api_calls.is_empty() {
            hop1_contribs.push((
                imp_path.clone(),
                cached.signals.table_refs.iter().cloned().collect(),
                cached.signals.api_calls.iter().cloned().collect(),
            ));
        }

        if !is_imp_chrome {
            push_unique_ui_texts(&mut ui_texts, &mut seen_ui_texts, &cached.signals.ui_texts);
        }

        if let Some(source_file) = &cached.rel_path {
            for link in &cached.signals.links {
                raw_edges.push(RawEdge {
                    target_route: link.target_route.clone(),
                    kind: edge_kind,
                    trigger: link.trigger.clone(),
                    source_file: source_file.clone(),
                    confidence: link.confidence,
                });
            }
        }

        for spec in &cached.signals.local_imports {
            if let Some(d2_file) = resolver.resolve_local(&imp_path, spec) {
                if visited_imports.insert(d2_file.clone()) {
                    depth2_targets.push((d2_file, is_imp_chrome));
                }
            }
        }
    }

    for (d2_path, parent_is_chrome) in &depth2_targets {
        let Some(cached) = load_cached_file(
            ctx.canonical_root,
            ctx.options,
            d2_path,
            file_cache,
            counters,
            warnings,
        ) else {
            continue;
        };
        table_refs.extend(cached.signals.table_refs.iter().cloned());
        api_calls.extend(cached.signals.api_calls.iter().cloned());
        if cached.signals.is_use_server {
            auth_hint |= cached.signals.has_auth_guard_hint;
        }
        if !parent_is_chrome {
            let d2_rel = d2_path.strip_prefix(ctx.canonical_root).unwrap_or(d2_path);
            let d2_edge_kind = if is_chrome_file(d2_rel) {
                EdgeKind::NavigationChrome
            } else {
                push_unique_ui_texts(&mut ui_texts, &mut seen_ui_texts, &cached.signals.ui_texts);
                EdgeKind::Navigation
            };
            if let Some(source_file) = &cached.rel_path {
                for link in &cached.signals.links {
                    raw_edges.push(RawEdge {
                        target_route: link.target_route.clone(),
                        kind: d2_edge_kind,
                        trigger: link.trigger.clone(),
                        source_file: source_file.clone(),
                        confidence: link.confidence,
                    });
                }
            }
        }
    }

    // Track nearest ancestor layout links as NavigationChrome.
    let page_dir = canonical_page.parent().unwrap_or(app_root);
    if let Some(layout_path) = find_nearest_layout(app_root, page_dir, &ctx.tree.layouts) {
        collect_layout_chrome_edges(
            ctx.canonical_root,
            ctx.options,
            resolver,
            file_cache,
            layout_path,
            &mut raw_edges,
            &mut error_boundary_hint,
            counters,
            warnings,
        );
    }

    // Enrich object_hints with tables from matched API endpoints.
    for api_call in &api_calls {
        for endpoint in ctx.api_endpoints {
            if api_path_matches(api_call, &endpoint.path) {
                table_refs.extend(endpoint.tables.iter().cloned());
            }
        }
    }
    for api_call in &direct_api_calls {
        for endpoint in ctx.api_endpoints {
            if api_path_matches(api_call, &endpoint.path) {
                direct_table_refs.extend(endpoint.tables.iter().cloned());
            }
        }
    }

    let zone = extract_zone(app_root, page_dir, route_pattern);
    let is_showcase_route = matches!(
        route_pattern,
        "/design-system" | "/styleguide" | "/storybook"
    ) || route_pattern.starts_with("/design-system/");
    let external_entry =
        is_external_entry_route(route_pattern) || is_redirect_only || is_showcase_route;
    let static_public = is_static_public_route(zone.as_deref(), route_pattern);
    let auth_route = is_auth_route(zone.as_deref(), route_pattern);
    let middleware_protects = middleware.is_some_and(|mw| mw.protects_route(route_pattern));

    let (mut states, has_not_found) = compute_inherited_states(
        app_root,
        page_dir,
        &ctx.tree.loading_dirs,
        &ctx.tree.error_dirs,
        &ctx.tree.not_found_dirs,
        &ctx.tree.unauthorized_dirs,
    );

    states.normal = StateCoverage::Covered;

    if is_redirect_only {
        states.empty = StateCoverage::Na;
        states.loading = StateCoverage::Na;
        states.error = StateCoverage::Na;
        states.unauthorized = StateCoverage::Na;
    } else if is_showcase_route && !data_or_form_hint {
        states.empty = StateCoverage::Na;
        states.loading = StateCoverage::Na;
        states.unauthorized = StateCoverage::Na;
        if states.error != StateCoverage::Covered {
            states.error = if error_boundary_hint {
                StateCoverage::Covered
            } else {
                StateCoverage::Missing
            };
        }
    } else {
        if states.loading != StateCoverage::Covered {
            if loading_hint {
                states.loading = StateCoverage::Covered;
            } else if static_public && !data_or_form_hint {
                states.loading = StateCoverage::Na;
            } else {
                states.loading = StateCoverage::Missing;
            }
        }

        if states.error != StateCoverage::Covered {
            states.error = if error_boundary_hint {
                StateCoverage::Covered
            } else {
                StateCoverage::Missing
            };
        }

        if states.unauthorized != StateCoverage::Covered {
            if auth_hint || middleware_protects {
                states.unauthorized = StateCoverage::Covered;
            } else if static_public || auth_route || external_entry {
                states.unauthorized = StateCoverage::Na;
            } else {
                states.unauthorized = StateCoverage::Missing;
            }
        }

        states.empty = if empty_hint {
            StateCoverage::Covered
        } else if static_public || auth_route {
            StateCoverage::Na
        } else {
            StateCoverage::Missing
        };
    }

    let mut complexity_warnings = Vec::new();
    if max_component_lines >= 1000 {
        complexity_warnings.push(format!(
            "Écran monolithique : composant principal de {max_component_lines} lignes"
        ));
    }
    let colocated_overlays = count_colocated_overlay_files(page_dir);
    if colocated_overlays >= 15 {
        complexity_warnings.push(format!(
            "Surcharge locale : {colocated_overlays} tiroirs/modales dans le dossier de la route"
        ));
    }

    let edges = build_discovered_edges(raw_edges, ctx.known_routes);

    Some((
        DiscoveredSurface {
            title: route_pattern_to_title(route_pattern),
            kind: SurfaceKind::Page,
            channel: None,
            zone,
            external_entry,
            object_hints: table_refs.into_iter().collect(),
            direct_object_hints: direct_table_refs.into_iter().collect(),
            route_pattern: route_pattern.to_owned(),
            entry_file,
            fingerprint,
            origin: BindingOrigin::ScannerNextjs,
            confidence: BindingConfidence::Exact,
            states,
            has_not_found,
            overlays: overlays.into_iter().collect(),
            edges,
            complexity_warnings,
            ui_texts,
        },
        hop1_contribs,
    ))
}

const MAX_SURFACE_UI_TEXTS: usize = 600;

fn push_unique_ui_texts(dest: &mut Vec<String>, seen: &mut BTreeSet<String>, incoming: &[String]) {
    for text in incoming {
        if dest.len() >= MAX_SURFACE_UI_TEXTS {
            break;
        }
        if seen.insert(text.clone()) {
            dest.push(text.clone());
        }
    }
}

fn count_colocated_overlay_files(page_dir: &Path) -> usize {
    let mut count = 0_usize;
    for sub in ["_components", "components"] {
        let root = page_dir.join(sub);
        if !root.is_dir() {
            continue;
        }
        count += count_overlay_files_recursive(&root, 0);
    }
    count
}

fn count_overlay_files_recursive(dir: &Path, depth: usize) -> usize {
    if depth > 3 {
        return 0;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0_usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            count += count_overlay_files_recursive(&path, depth + 1);
            continue;
        }
        let ext_ok = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("tsx") || e.eq_ignore_ascii_case("jsx"));
        if !ext_ok {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.contains("modal")
            || name.contains("dialog")
            || name.contains("drawer")
            || name.contains("sheet")
            || name.contains("feuille")
        {
            count += 1;
        }
    }
    count
}

fn find_nearest_layout<'a>(
    app_root: &Path,
    page_dir: &Path,
    layouts: &'a BTreeMap<PathBuf, PathBuf>,
) -> Option<&'a PathBuf> {
    let mut current = Some(page_dir);
    while let Some(dir) = current {
        if let Some(layout_path) = layouts.get(dir) {
            return Some(layout_path);
        }
        if dir == app_root {
            break;
        }
        current = dir.parent();
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn collect_layout_chrome_edges(
    canonical_root: &Path,
    options: &ScanOptions,
    resolver: &ConfinedResolver,
    file_cache: &mut BTreeMap<PathBuf, Option<CachedFile>>,
    layout_path: &Path,
    raw_edges: &mut Vec<RawEdge>,
    error_boundary_hint: &mut bool,
    counters: &mut ScanCounters,
    warnings: &mut Vec<ScanWarning>,
) {
    let Some(layout_cached) = load_cached_file(
        canonical_root,
        options,
        layout_path,
        file_cache,
        counters,
        warnings,
    ) else {
        return;
    };
    *error_boundary_hint |= layout_cached.signals.has_error_boundary_hint;
    let layout_links = layout_cached.signals.links.clone();
    let layout_rel = layout_cached.rel_path.clone();
    let layout_imports = layout_cached.signals.local_imports.clone();

    if let Some(source_file) = layout_rel {
        for link in layout_links {
            raw_edges.push(RawEdge {
                target_route: link.target_route,
                kind: EdgeKind::NavigationChrome,
                trigger: link.trigger,
                source_file: source_file.clone(),
                confidence: link.confidence,
            });
        }
    }

    let mut visited = BTreeSet::new();
    visited.insert(layout_path.to_path_buf());
    for spec in layout_imports {
        let Some(imp_path) = resolver.resolve_local(layout_path, &spec) else {
            continue;
        };
        if !visited.insert(imp_path.clone()) {
            continue;
        }
        let Some(imp_cached) = load_cached_file(
            canonical_root,
            options,
            &imp_path,
            file_cache,
            counters,
            warnings,
        ) else {
            continue;
        };
        *error_boundary_hint |= imp_cached.signals.has_error_boundary_hint;
        if let Some(source_file) = &imp_cached.rel_path {
            for link in &imp_cached.signals.links {
                raw_edges.push(RawEdge {
                    target_route: link.target_route.clone(),
                    kind: EdgeKind::NavigationChrome,
                    trigger: link.trigger.clone(),
                    source_file: source_file.clone(),
                    confidence: link.confidence,
                });
            }
        }
    }
}

fn build_discovered_edges(
    raw_edges: Vec<RawEdge>,
    known_routes: &BTreeSet<String>,
) -> Vec<DiscoveredEdge> {
    let mut by_target: BTreeMap<String, DiscoveredEdge> = BTreeMap::new();
    for raw in raw_edges {
        let (mapped_target, mapped_conf) =
            match_route_pattern(&raw.target_route, known_routes, raw.confidence);
        let candidate = DiscoveredEdge {
            target_route: mapped_target.clone(),
            kind: raw.kind,
            trigger: raw.trigger,
            source_file: raw.source_file,
            confidence: mapped_conf,
        };
        match by_target.get(&mapped_target) {
            None => {
                by_target.insert(mapped_target, candidate);
            }
            Some(existing) => {
                // `Navigation` wins over `NavigationChrome`; within same kind prefer `Exact`.
                let nav_wins = existing.kind == EdgeKind::NavigationChrome
                    && candidate.kind == EdgeKind::Navigation;
                let same_kind_better =
                    existing.kind == candidate.kind && candidate.confidence < existing.confidence;
                if nav_wins || same_kind_better {
                    by_target.insert(mapped_target, candidate);
                }
            }
        }
    }
    by_target.into_values().collect()
}

pub(crate) fn match_route_pattern(
    raw_target: &str,
    known_routes: &BTreeSet<String>,
    base_confidence: BindingConfidence,
) -> (String, BindingConfidence) {
    if known_routes.contains(raw_target) {
        return (raw_target.to_owned(), base_confidence);
    }

    let raw_segments: Vec<&str> = raw_target.split('/').filter(|s| !s.is_empty()).collect();
    for candidate in known_routes {
        let cand_segments: Vec<&str> = candidate.split('/').filter(|s| !s.is_empty()).collect();
        if cand_segments.len() != raw_segments.len() {
            continue;
        }
        let all_match = cand_segments
            .iter()
            .zip(raw_segments.iter())
            .all(|(c, r)| c == r || (c.starts_with('[') && c.ends_with(']')));
        if all_match {
            return (candidate.clone(), BindingConfidence::Heuristic);
        }
    }

    (raw_target.to_owned(), base_confidence)
}

fn api_path_matches(raw_call: &str, endpoint_path: &str) -> bool {
    if raw_call == endpoint_path {
        return true;
    }
    let call_segs: Vec<&str> = raw_call.split('/').filter(|s| !s.is_empty()).collect();
    let end_segs: Vec<&str> = endpoint_path.split('/').filter(|s| !s.is_empty()).collect();
    if call_segs.len() != end_segs.len() {
        return false;
    }
    end_segs
        .iter()
        .zip(call_segs.iter())
        .all(|(e, c)| e == c || (e.starts_with('[') && e.ends_with(']')) || *c == "[*]")
}

pub(crate) fn to_posix_string(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Agnostic post-scan pass that splits large zones whenever a second-level static route prefix
/// forms a distinct sub-application (at least 4 pages, at least 3 distinct static child segments,
/// and at least 4 sibling pages remaining in the base zone).
///
/// Ordinary CRUD resources (e.g. `/workspace/items`, `/workspace/items/[id]`, `/workspace/items/new`)
/// stay inside their base zone because they have fewer than 3 static children or fewer than 4 pages.
pub(crate) fn refine_subzones(surfaces: &mut BTreeMap<String, DiscoveredSurface>) {
    let mut routes_by_zone: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (route, surface) in surfaces.iter() {
        if surface.kind != SurfaceKind::Page {
            continue;
        }
        let Some(zone) = &surface.zone else {
            continue;
        };
        if !zone.is_empty() && !zone.contains('/') {
            routes_by_zone
                .entry(zone.clone())
                .or_default()
                .push(route.clone());
        }
    }

    let mut updates: Vec<(String, String)> = Vec::new();
    for (zone, routes) in routes_by_zone {
        if routes.len() < 8 {
            continue;
        }
        let tokenized: Vec<(&String, Vec<&str>)> = routes
            .iter()
            .map(|r| (r, r.split('/').filter(|s| !s.is_empty()).collect()))
            .collect();

        // Compute the longest shared static prefix across all pages in the zone.
        let mut common_len = tokenized.first().map_or(0, |(_, segs)| segs.len());
        if let Some((_, first)) = tokenized.first() {
            for (_, segs) in &tokenized[1..] {
                let mut k = 0;
                while k < common_len
                    && k < segs.len()
                    && first[k] == segs[k]
                    && !is_dynamic_segment(first[k])
                {
                    k += 1;
                }
                common_len = k;
            }
        }

        let mut candidate_pages: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut candidate_children: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (route, segs) in &tokenized {
            if segs.len() <= common_len {
                continue;
            }
            let seg = segs[common_len];
            if is_dynamic_segment(seg) {
                continue;
            }
            candidate_pages
                .entry(seg.to_owned())
                .or_default()
                .push((*route).clone());
            if let Some(child) = segs.get(common_len + 1) {
                if !is_dynamic_segment(child) {
                    candidate_children
                        .entry(seg.to_owned())
                        .or_default()
                        .insert((*child).to_owned());
                }
            }
        }

        let mut chosen_prefixes: BTreeSet<String> = BTreeSet::new();
        let mut moved_total = 0_usize;
        let mut ranked_candidates: Vec<(String, usize, usize)> = candidate_pages
            .iter()
            .map(|(seg, pages)| {
                let children = candidate_children.get(seg).map_or(0, BTreeSet::len);
                (seg.clone(), pages.len(), children)
            })
            .filter(|(_, page_count, child_count)| *page_count >= 4 && *child_count >= 3)
            .collect();
        ranked_candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        for (seg, page_count, _) in ranked_candidates {
            if routes.len().saturating_sub(moved_total + page_count) >= 4 {
                chosen_prefixes.insert(seg);
                moved_total += page_count;
            }
        }

        for seg in chosen_prefixes {
            if let Some(pages) = candidate_pages.get(&seg) {
                let new_zone = format!("{zone}/{seg}");
                for route in pages {
                    updates.push((route.clone(), new_zone.clone()));
                }
            }
        }
    }

    for (route, new_zone) in updates {
        if let Some(surface) = surfaces.get_mut(&route) {
            surface.zone = Some(new_zone);
        }
    }
}

fn is_dynamic_segment(seg: &str) -> bool {
    seg.starts_with('[') && seg.ends_with(']')
}

#[cfg(test)]
mod subzone_tests {
    use super::*;
    use routeloom_model::SurfaceStates;

    fn dummy_surface(route: &str, zone: &str) -> DiscoveredSurface {
        DiscoveredSurface {
            title: route.to_owned(),
            kind: SurfaceKind::Page,
            channel: None,
            zone: Some(zone.to_owned()),
            external_entry: false,
            object_hints: Vec::new(),
            direct_object_hints: Vec::new(),
            route_pattern: route.to_owned(),
            entry_file: "app/page.tsx".parse().unwrap(),
            fingerprint: "00000000".to_owned(),
            origin: BindingOrigin::ScannerNextjs,
            confidence: BindingConfidence::Exact,
            states: SurfaceStates::default(),
            has_not_found: false,
            overlays: Vec::new(),
            edges: Vec::new(),
            complexity_warnings: Vec::new(),
            ui_texts: Vec::new(),
        }
    }

    #[test]
    fn splits_large_subapp_and_preserves_crud_resources() {
        let mut map = BTreeMap::new();
        for route in [
            "/workspace/home",
            "/workspace/billing",
            "/workspace/items",
            "/workspace/items/[id]",
            "/workspace/items/new",
            "/workspace/items/export",
            "/workspace/next/overview",
            "/workspace/next/invoices",
            "/workspace/next/clients",
            "/workspace/next/reports",
        ] {
            map.insert(route.to_owned(), dummy_surface(route, "app"));
        }

        refine_subzones(&mut map);

        assert_eq!(
            map["/workspace/next/overview"].zone.as_deref(),
            Some("app/next")
        );
        assert_eq!(
            map["/workspace/next/reports"].zone.as_deref(),
            Some("app/next")
        );
        // CRUD resource with only 2 static children (`new`, `export`) remains in `app`.
        assert_eq!(map["/workspace/items"].zone.as_deref(), Some("app"));
        assert_eq!(map["/workspace/items/[id]"].zone.as_deref(), Some("app"));
        assert_eq!(map["/workspace/home"].zone.as_deref(), Some("app"));
    }

    #[test]
    fn shared_hop1_module_is_excluded_from_direct_object_hints() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("src/app");
        let shared_dir = dir.path().join("src/components");
        fs::create_dir_all(&shared_dir).unwrap();
        fs::write(
            shared_dir.join("shared.ts"),
            "export const q = (db: any) => db.from('audit_events').select('*');",
        )
        .unwrap();
        fs::write(
            shared_dir.join("dedicated.ts"),
            "export const q2 = (db: any) => db.from('invoices').select('*');",
        )
        .unwrap();
        for name in ["p1", "p2", "p3", "p4"] {
            let pdir = app.join(name);
            fs::create_dir_all(&pdir).unwrap();
            let extra = if name == "p1" {
                "import { q2 } from '../../components/dedicated';\n"
            } else {
                ""
            };
            fs::write(
                pdir.join("page.tsx"),
                format!("import {{ q }} from '../../components/shared';\n{extra}export default function P() {{ return <div>{{String(q)}}</div>; }}"),
            )
            .unwrap();
        }

        let res = NextjsScanner
            .scan(dir.path(), &ScanOptions::default())
            .unwrap();
        let p1 = res
            .surfaces
            .iter()
            .find(|s| s.route_pattern == "/p1")
            .unwrap();
        assert!(p1.object_hints.contains(&"audit_events".to_owned()));
        assert!(!p1.direct_object_hints.contains(&"audit_events".to_owned()));
        assert!(p1.direct_object_hints.contains(&"invoices".to_owned()));
    }

    #[test]
    fn marks_redirect_and_showcase_routes_and_flags_monolithic_complexity() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        fs::create_dir_all(app.join("old")).unwrap();
        fs::create_dir_all(app.join("design-system")).unwrap();
        fs::create_dir_all(app.join("giant")).unwrap();
        fs::write(
            app.join("old/page.tsx"),
            "import { redirect } from 'next/navigation';\nexport default function Old() { redirect('/giant'); }\n",
        )
        .unwrap();
        fs::write(
            app.join("design-system/page.tsx"),
            "export default function DS() { return <section>Tokens</section>; }\n",
        )
        .unwrap();
        let mut giant_src =
            String::from("export default function Giant() {\n  return (\n    <div>\n");
        for i in 0..1005 {
            use std::fmt::Write as _;
            let _ = writeln!(giant_src, "      <span>{i}</span>");
        }
        giant_src.push_str("    </div>\n  );\n}\n");
        fs::write(app.join("giant/page.tsx"), giant_src).unwrap();

        let res = NextjsScanner
            .scan(dir.path(), &ScanOptions::default())
            .unwrap();
        let old = res
            .surfaces
            .iter()
            .find(|s| s.route_pattern == "/old")
            .unwrap();
        assert!(old.external_entry);
        assert_eq!(old.states.empty, StateCoverage::Na);
        assert_eq!(old.states.loading, StateCoverage::Na);
        assert_eq!(old.states.error, StateCoverage::Na);
        assert_eq!(old.states.unauthorized, StateCoverage::Na);

        let ds = res
            .surfaces
            .iter()
            .find(|s| s.route_pattern == "/design-system")
            .unwrap();
        assert!(ds.external_entry);
        assert_eq!(ds.states.empty, StateCoverage::Na);

        let giant = res
            .surfaces
            .iter()
            .find(|s| s.route_pattern == "/giant")
            .unwrap();
        assert!(giant
            .complexity_warnings
            .iter()
            .any(|w| w.contains("Écran monolithique")));
    }

    #[test]
    fn follows_barrel_reexport_and_delegated_component_links() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        let comp = dir.path().join("components");
        fs::create_dir_all(app.join("support")).unwrap();
        fs::create_dir_all(app.join("faq")).unwrap();
        fs::create_dir_all(app.join("contact")).unwrap();
        fs::create_dir_all(app.join("other")).unwrap();
        fs::create_dir_all(&comp).unwrap();

        fs::write(app.join("faq/page.tsx"), "export default () => <p>FAQ</p>;").unwrap();
        fs::write(
            app.join("contact/page.tsx"),
            "export default () => <p>Contact</p>;",
        )
        .unwrap();
        fs::write(
            app.join("other/page.tsx"),
            "export default () => <p>Other</p>;",
        )
        .unwrap();
        fs::write(
            comp.join("SubLinks.tsx"),
            "import Link from 'next/link'; export function SubLinks() { return <Link href=\"/contact\">Contact</Link>; }",
        )
        .unwrap();
        fs::write(
            comp.join("PublicView.tsx"),
            "import Link from 'next/link'; import { SubLinks } from './SubLinks'; export function PublicView() { return <div><Link href=\"/faq\">FAQ</Link><SubLinks /></div>; }",
        )
        .unwrap();
        fs::write(
            comp.join("OtherView.tsx"),
            "import Link from 'next/link'; export function OtherView() { return <Link href=\"/other\">Other</Link>; }",
        )
        .unwrap();
        fs::write(
            comp.join("index.ts"),
            "export { PublicView } from './PublicView';\nexport { OtherView } from './OtherView';\n",
        )
        .unwrap();
        fs::write(
            app.join("support/page.tsx"),
            "import { PublicView } from '../../components'; export default function SupportPage() { return <PublicView />; }",
        )
        .unwrap();

        let res = NextjsScanner
            .scan(dir.path(), &ScanOptions::default())
            .unwrap();
        let support = res
            .surfaces
            .iter()
            .find(|s| s.route_pattern == "/support")
            .unwrap();
        let targets: BTreeSet<&str> = support
            .edges
            .iter()
            .map(|e| e.target_route.as_str())
            .collect();
        assert!(targets.contains("/faq"), "expected /faq in {targets:?}");
        assert!(
            targets.contains("/contact"),
            "expected /contact in {targets:?}"
        );
        assert!(
            !targets.contains("/other"),
            "did not expect unrelated OtherView link /other in {targets:?}"
        );
    }
}
