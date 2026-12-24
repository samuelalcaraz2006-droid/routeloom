use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use oxc_allocator::Allocator;
use oxc_ast::ast::TemplateLiteral;
use oxc_ast_visit::{walk, Visit};
use oxc_parser::Parser;
use oxc_span::SourceType;
use routeloom_model::{
    BindingConfidence, BindingOrigin, EdgeKind, OffAppChannel, RelativePath, StateCoverage,
    SurfaceKind, SurfaceStates,
};
use routeloom_ports::{DiscoveredEdge, DiscoveredSurface, PortError, ScanOptions};
use serde::{Deserialize, Serialize};

use crate::ast::{analyze_source, normalize_internal_route};
use crate::resolver::ConfinedResolver;
use crate::routes::{dir_to_route_pattern, SCRIPT_EXTENSIONS};
use crate::scanner::{discover_app_roots, match_route_pattern, to_posix_string};
use crate::security::{confine_existing_path, is_denied_path, read_confined_file};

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
            &mut endpoints,
        );
    }

    Ok(endpoints.into_values().collect())
}

fn scan_app_root_api_endpoints(
    canonical_root: &Path,
    app_root: &Path,
    resolver: &ConfinedResolver,
    options: &ScanOptions,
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
        for endpoint in parse_api_route_file(canonical_root, app_root, resolver, path, options) {
            endpoints
                .entry((endpoint.path.clone(), endpoint.method.clone()))
                .or_insert(endpoint);
        }
    }
}

fn parse_api_route_file(
    canonical_root: &Path,
    app_root: &Path,
    resolver: &ConfinedResolver,
    path: &Path,
    options: &ScanOptions,
) -> Vec<DiscoveredApiEndpoint> {
    let Some(parent) = path.parent() else {
        return Vec::new();
    };
    let route_path = dir_to_route_pattern(app_root, parent);
    if !has_api_segment(&route_path) {
        return Vec::new();
    }

    let Ok((canonical_file, source)) =
        read_confined_file(canonical_root, path, options.max_file_bytes)
    else {
        return Vec::new();
    };
    let signals = analyze_source(
        &canonical_file,
        &source,
        &options.link_components,
        &options.overlay_components,
    );
    if signals.exported_http_methods.is_empty() {
        return Vec::new();
    }

    let mut tables = signals.table_refs;
    let mut auth_guard = detect_auth_guard(&source);
    let mut uses_admin_client = detect_admin_client(&source);
    let mut is_public_webhook = detect_public_webhook(&route_path, &source);
    let mut visited = BTreeSet::new();
    visited.insert(canonical_file.clone());
    for spec in &signals.local_imports {
        let Some(imp_path) = resolver.resolve_local(&canonical_file, spec) else {
            continue;
        };
        if !visited.insert(imp_path.clone()) {
            continue;
        }
        let Ok((_, imp_src)) =
            read_confined_file(canonical_root, &imp_path, options.max_file_bytes)
        else {
            continue;
        };
        let imp_signals = analyze_source(
            &imp_path,
            &imp_src,
            &options.link_components,
            &options.overlay_components,
        );
        tables.extend(imp_signals.table_refs);
        if auth_guard.is_none() {
            auth_guard = detect_auth_guard(&imp_src);
        }
        if !uses_admin_client {
            uses_admin_client = detect_admin_client(&imp_src);
        }
        if !is_public_webhook {
            is_public_webhook = detect_public_webhook(&route_path, &imp_src);
        }
    }

    let rel_str = to_posix_string(
        canonical_file
            .strip_prefix(canonical_root)
            .unwrap_or(&canonical_file),
    );
    let Ok(source_file) = rel_str.parse::<RelativePath>() else {
        return Vec::new();
    };
    let tables_vec: Vec<String> = tables.into_iter().collect();

    signals
        .exported_http_methods
        .into_iter()
        .map(|method| DiscoveredApiEndpoint {
            method,
            path: route_path.clone(),
            tables: tables_vec.clone(),
            source_file: source_file.clone(),
            auth_guard: auth_guard.clone(),
            uses_admin_client,
            is_public_webhook,
        })
        .collect()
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
            error: StateCoverage::Missing,
            unauthorized: StateCoverage::Na,
        },
        has_not_found: false,
        overlays: Vec::new(),
        edges: edges_by_target.into_values().collect(),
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
        assert_eq!(orders.auth_guard.as_deref(), Some("requireAuth"));
        assert!(!orders.uses_admin_client);

        let hook = endpoints
            .iter()
            .find(|e| e.path == "/api/public-hook" && e.method == "POST")
            .expect("hook endpoint");
        assert_eq!(hook.auth_guard, None);
        assert!(hook.uses_admin_client);
        assert!(!hook.is_public_webhook);
    }
}
