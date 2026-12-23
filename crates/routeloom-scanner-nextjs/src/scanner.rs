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

use crate::ast::analyze_source;
use crate::resolver::ConfinedResolver;
use crate::routes::{
    classify_convention_file, compute_inherited_states, dir_to_route_pattern,
    route_pattern_to_title, ConventionKind,
};
use crate::security::{
    confine_existing_path, confine_relative_root, is_denied_path, read_confined_file,
};

/// Read-only static Next.js App Router scanner (`ADR-0012`, `SECURITY.md`).
#[derive(Debug, Default, Clone, Copy)]
pub struct NextjsScanner;

struct DiscoveredTree {
    pages: Vec<(PathBuf, PathBuf, String)>,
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
            loading_dirs: BTreeSet::new(),
            error_dirs: BTreeSet::new(),
            not_found_dirs: BTreeSet::new(),
            unauthorized_dirs: BTreeSet::new(),
            warnings: Vec::new(),
            skipped_files: 0,
        }
    }
}

struct ScanCounters {
    scanned_files: usize,
    skipped_files: usize,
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
        let mut tree = discover_conventions(&canonical_root, options);
        tree.pages
            .sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.1.cmp(&b.1)));
        let known_routes: BTreeSet<String> = tree.pages.iter().map(|(_, _, r)| r.clone()).collect();

        let mut counters = ScanCounters {
            scanned_files: 0,
            skipped_files: tree.skipped_files,
        };
        let mut warnings = std::mem::take(&mut tree.warnings);
        let mut surfaces_by_route: BTreeMap<String, DiscoveredSurface> = BTreeMap::new();

        for (app_root, page_path, route_pattern) in &tree.pages {
            let resolver = resolvers.entry(app_root.clone()).or_insert_with(|| {
                ConfinedResolver::for_app_root(canonical_root.clone(), app_root)
            });
            if let Some(surface) = analyze_page(
                &canonical_root,
                resolver,
                options,
                &tree,
                &known_routes,
                app_root,
                page_path,
                route_pattern,
                &mut counters,
                &mut warnings,
            ) {
                surfaces_by_route
                    .entry(route_pattern.clone())
                    .or_insert(surface);
            }
        }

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

#[allow(clippy::too_many_arguments)]
fn analyze_page(
    canonical_root: &Path,
    resolver: &ConfinedResolver,
    options: &ScanOptions,
    tree: &DiscoveredTree,
    known_routes: &BTreeSet<String>,
    app_root: &Path,
    page_path: &Path,
    route_pattern: &str,
    counters: &mut ScanCounters,
    warnings: &mut Vec<ScanWarning>,
) -> Option<DiscoveredSurface> {
    let page_rel = page_path.strip_prefix(canonical_root).unwrap_or(page_path);
    let page_rel_str = to_posix_string(page_rel);

    let (canonical_page, source) =
        match read_confined_file(canonical_root, page_path, options.max_file_bytes) {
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
        &options.link_components,
        &options.overlay_components,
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

    let mut overlays = signals.overlays;
    let mut auth_hint = signals.has_auth_guard_hint;
    let mut raw_edges: Vec<(String, Option<String>, RelativePath, BindingConfidence)> = signals
        .links
        .into_iter()
        .map(|link| {
            (
                link.target_route,
                link.trigger,
                entry_file.clone(),
                link.confidence,
            )
        })
        .collect();

    resolve_one_hop_imports(
        canonical_root,
        resolver,
        options,
        &canonical_page,
        &signals.local_imports,
        &mut overlays,
        &mut auth_hint,
        &mut raw_edges,
        counters,
        warnings,
    );

    let page_dir = canonical_page.parent().unwrap_or(app_root);
    let (mut states, has_not_found) = compute_inherited_states(
        app_root,
        page_dir,
        &tree.loading_dirs,
        &tree.error_dirs,
        &tree.not_found_dirs,
        &tree.unauthorized_dirs,
    );
    if auth_hint && states.unauthorized == StateCoverage::Missing {
        states.unauthorized = StateCoverage::Draft;
    }

    let edges = build_discovered_edges(raw_edges, known_routes);

    Some(DiscoveredSurface {
        title: route_pattern_to_title(route_pattern),
        kind: SurfaceKind::Page,
        route_pattern: route_pattern.to_owned(),
        entry_file,
        fingerprint,
        origin: BindingOrigin::ScannerNextjs,
        confidence: BindingConfidence::Exact,
        states,
        has_not_found,
        overlays: overlays.into_iter().collect(),
        edges,
    })
}

fn build_discovered_edges(
    raw_edges: Vec<(String, Option<String>, RelativePath, BindingConfidence)>,
    known_routes: &BTreeSet<String>,
) -> Vec<DiscoveredEdge> {
    let mut edge_set = BTreeSet::new();
    for (target_raw, trigger, source_file, confidence) in raw_edges {
        let (mapped_target, mapped_conf) =
            match_route_pattern(&target_raw, known_routes, confidence);
        edge_set.insert(DiscoveredEdge {
            target_route: mapped_target,
            kind: EdgeKind::Navigation,
            trigger,
            source_file,
            confidence: mapped_conf,
        });
    }
    edge_set.into_iter().collect()
}

#[allow(clippy::too_many_arguments)]
fn resolve_one_hop_imports(
    canonical_root: &Path,
    resolver: &ConfinedResolver,
    options: &ScanOptions,
    canonical_page: &Path,
    local_imports: &[String],
    overlays: &mut BTreeSet<String>,
    auth_hint: &mut bool,
    raw_edges: &mut Vec<(String, Option<String>, RelativePath, BindingConfidence)>,
    counters: &mut ScanCounters,
    warnings: &mut Vec<ScanWarning>,
) {
    let mut visited_imports = BTreeSet::new();
    visited_imports.insert(canonical_page.to_path_buf());

    for specifier in local_imports {
        let Some(target_file) = resolver.resolve_local(canonical_page, specifier) else {
            continue;
        };
        if !visited_imports.insert(target_file.clone()) {
            continue;
        }
        let imp_rel = target_file
            .strip_prefix(canonical_root)
            .unwrap_or(&target_file);
        let imp_rel_str = to_posix_string(imp_rel);
        let (_, imp_src) =
            match read_confined_file(canonical_root, &target_file, options.max_file_bytes) {
                Ok(res) => res,
                Err(reason) => {
                    counters.skipped_files += 1;
                    warnings.push(ScanWarning {
                        path: Some(imp_rel_str),
                        message: reason,
                    });
                    continue;
                }
            };
        counters.scanned_files += 1;

        let imp_signals = analyze_source(
            &target_file,
            &imp_src,
            &options.link_components,
            &options.overlay_components,
        );
        overlays.extend(imp_signals.overlays);
        *auth_hint |= imp_signals.has_auth_guard_hint;

        if let Ok(imp_rel_path) = imp_rel_str.parse::<RelativePath>() {
            for link in imp_signals.links {
                raw_edges.push((
                    link.target_route,
                    link.trigger,
                    imp_rel_path.clone(),
                    link.confidence,
                ));
            }
        }
    }
}

fn match_route_pattern(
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

fn to_posix_string(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
