use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use routeloom_model::{StateCoverage, SurfaceStates};

/// File extensions recognized for Next.js App Router convention files.
pub const SCRIPT_EXTENSIONS: &[&str] = &["tsx", "ts", "jsx", "js"];

/// Recognized Next.js App Router special convention file kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConventionKind {
    Page,
    Layout,
    Loading,
    Error,
    NotFound,
    Unauthorized,
}

const EPHEMERAL_PARAMS: &[&str] = &[
    "sig",
    "signature",
    "token",
    "nonce",
    "code",
    "hash",
    "key",
    "secret",
];

const EXTERNAL_ENTRY_SUBSTRINGS: &[&str] = &[
    "confirm",
    "verify",
    "invit",
    "callback",
    "unsubscribe",
    "oauth",
];

const EXTERNAL_ENTRY_WORDS: &[&str] = &["token", "sig", "signature"];

const STATIC_PUBLIC_SEGMENTS: &[&str] = &[
    "cgu",
    "cgv",
    "terms",
    "privacy",
    "confidentialite",
    "mentions-legales",
    "legal",
    "faq",
    "pricing",
    "tarifs",
    "about",
    "notre-histoire",
    "landing",
    "fonctionnalites",
    "features",
    "prestations",
    "design-system",
    "aide",
    "help",
    "support",
];

const STATIC_PUBLIC_ZONES: &[&str] = &["site", "legal", "help", "docs", "vitrine"];

const AUTH_SEGMENTS: &[&str] = &[
    "login",
    "signin",
    "sign-in",
    "connexion",
    "se-connecter",
    "inscription",
    "signup",
    "sign-up",
    "register",
    "reset-password",
    "forgot-password",
    "mot-de-passe-oublie",
    "auth",
    "confirmation",
    "confirm-email",
];

/// Classifies a filename as a Next.js App Router convention file when applicable.
#[must_use]
pub fn classify_convention_file(path: &Path) -> Option<ConventionKind> {
    let ext = path.extension()?.to_str()?;
    if !SCRIPT_EXTENSIONS
        .iter()
        .any(|allowed| ext.eq_ignore_ascii_case(allowed))
    {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    match stem {
        "page" => Some(ConventionKind::Page),
        "layout" => Some(ConventionKind::Layout),
        "loading" => Some(ConventionKind::Loading),
        "error" | "global-error" => Some(ConventionKind::Error),
        "not-found" => Some(ConventionKind::NotFound),
        "unauthorized" | "forbidden" => Some(ConventionKind::Unauthorized),
        _ => None,
    }
}

/// Converts a directory inside a Next.js `app/` root into its canonical route pattern.
///
/// Strips route groups (`(marketing)`) and parallel slots (`@modal`), while preserving
/// dynamic segments (`[id]`, `[...slug]`, `[[...slug]]`).
#[must_use]
pub fn dir_to_route_pattern(app_root: &Path, dir: &Path) -> String {
    let Ok(rel) = dir.strip_prefix(app_root) else {
        return "/".to_owned();
    };
    let mut segments = Vec::new();
    for component in rel.components() {
        if let Component::Normal(os_str) = component {
            let seg = os_str.to_string_lossy();
            if is_route_group(&seg) || seg.starts_with('@') {
                continue;
            }
            segments.push(seg.into_owned());
        }
    }
    if segments.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", segments.join("/"))
    }
}

/// Extracts the logical zone for a route from its innermost Next.js Route Group `(group)`,
/// falling back to the first static route segment (`"root"` for `/`).
#[must_use]
pub fn extract_zone(app_root: &Path, page_dir: &Path, route_pattern: &str) -> Option<String> {
    if let Ok(rel) = page_dir.strip_prefix(app_root) {
        let mut innermost_group: Option<String> = None;
        for component in rel.components() {
            if let Component::Normal(os_str) = component {
                let seg = os_str.to_string_lossy();
                if let Some(group) = strip_route_group(&seg) {
                    if !group.is_empty() {
                        innermost_group = Some(group.to_ascii_lowercase());
                    }
                }
            }
        }
        if innermost_group.is_some() {
            return innermost_group;
        }
    }

    let first_static = route_pattern
        .split('/')
        .filter(|s| !s.is_empty())
        .find(|s| !is_dynamic_segment(s));

    match first_static {
        Some(seg) => Some(seg.to_ascii_lowercase()),
        None => Some("root".to_owned()),
    }
}

/// Returns `true` when a route pattern represents an external entry point (magic links,
/// signatures, invitations, callbacks, verification, unsubscribe, or OAuth).
#[must_use]
pub fn is_external_entry_route(route_pattern: &str) -> bool {
    for segment in route_pattern.split('/').filter(|s| !s.is_empty()) {
        if let Some(param) = strip_dynamic_param(segment) {
            let lower = param.to_ascii_lowercase();
            if EXTERNAL_ENTRY_WORDS.iter().any(|w| lower == *w)
                || lower.contains("token")
                || lower.contains("signature")
                || split_identifier_words(&lower)
                    .iter()
                    .any(|w| EXTERNAL_ENTRY_WORDS.contains(&w.as_str()))
            {
                return true;
            }
            continue;
        }

        let lower = segment.to_ascii_lowercase();
        if EXTERNAL_ENTRY_SUBSTRINGS
            .iter()
            .any(|sub| lower.contains(sub))
        {
            return true;
        }
        if lower
            .split(['-', '_'])
            .any(|part| EXTERNAL_ENTRY_WORDS.contains(&part))
        {
            return true;
        }
    }
    false
}

/// Returns `true` when a route belongs to the authentication flow.
#[must_use]
pub fn is_auth_route(zone: Option<&str>, route_pattern: &str) -> bool {
    if zone.is_some_and(|z| z.eq_ignore_ascii_case("auth")) {
        return true;
    }
    route_pattern
        .split('/')
        .filter(|s| !s.is_empty())
        .any(|seg| {
            if is_dynamic_segment(seg) {
                return false;
            }
            let lower = seg.to_ascii_lowercase();
            AUTH_SEGMENTS.contains(&lower.as_str())
        })
}

/// Returns `true` when a route represents a static public page (marketing, legal, help, docs).
#[must_use]
pub fn is_static_public_route(zone: Option<&str>, route_pattern: &str) -> bool {
    if is_auth_route(zone, route_pattern) || is_external_entry_route(route_pattern) {
        return false;
    }

    let has_static_segment = route_pattern
        .split('/')
        .filter(|s| !s.is_empty())
        .any(|seg| {
            !is_dynamic_segment(seg)
                && STATIC_PUBLIC_SEGMENTS.contains(&seg.to_ascii_lowercase().as_str())
        });
    if has_static_segment {
        return true;
    }

    let has_dynamic = route_pattern
        .split('/')
        .filter(|s| !s.is_empty())
        .any(is_dynamic_segment);
    if !has_dynamic {
        if let Some(z) = zone {
            let lower = z.to_ascii_lowercase();
            if STATIC_PUBLIC_ZONES.contains(&lower.as_str()) {
                return true;
            }
        }
    }

    false
}

fn is_route_group(segment: &str) -> bool {
    segment.starts_with('(') && segment.ends_with(')') && segment.len() >= 2
}

fn strip_route_group(segment: &str) -> Option<&str> {
    if is_route_group(segment) {
        Some(&segment[1..segment.len() - 1])
    } else {
        None
    }
}

fn is_dynamic_segment(segment: &str) -> bool {
    segment.starts_with('[') && segment.ends_with(']') && segment.len() >= 2
}

fn strip_dynamic_param(segment: &str) -> Option<&str> {
    if let Some(inner) = segment
        .strip_prefix("[[...")
        .and_then(|s| s.strip_suffix("]]"))
    {
        return Some(inner);
    }
    if let Some(inner) = segment
        .strip_prefix("[...")
        .and_then(|s| s.strip_suffix(']'))
    {
        return Some(inner);
    }
    if is_dynamic_segment(segment) {
        return Some(&segment[1..segment.len() - 1]);
    }
    None
}

/// Converts a route pattern into a clean human-readable Surface title.
///
/// Deduplicates consecutive identical words (preventing `Detail Detail` on multi-param routes)
/// and derives readable labels from named dynamic parameters (e.g. `[orderId]` -> `Order`),
/// omitting ephemeral params like `[sig]` or `[token]`.
#[must_use]
pub fn route_pattern_to_title(route: &str) -> String {
    if route == "/" {
        return "Home".to_owned();
    }
    let mut words: Vec<String> = Vec::new();
    for segment in route.split('/').filter(|s| !s.is_empty()) {
        if let Some(param) = strip_dynamic_param(segment) {
            for word in param_to_title_words(param) {
                push_dedup_consecutive(&mut words, word);
            }
        } else {
            for part in segment.split(['-', '_']).filter(|p| !p.is_empty()) {
                push_dedup_consecutive(&mut words, capitalize(part));
            }
        }
    }
    if words.is_empty() {
        "Detail".to_owned()
    } else {
        words.join(" ")
    }
}

fn param_to_title_words(param: &str) -> Vec<String> {
    let trimmed = param.trim();
    if trimmed.is_empty() {
        return vec!["Detail".to_owned()];
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "id" || lower == "slug" {
        return vec!["Detail".to_owned()];
    }
    if EPHEMERAL_PARAMS.contains(&lower.as_str()) {
        return Vec::new();
    }

    // Strip common trailing `Id` / `_id` / `-id` suffix when a semantic stem remains.
    let stem = trimmed
        .strip_suffix("_id")
        .or_else(|| trimmed.strip_suffix("-id"))
        .or_else(|| trimmed.strip_suffix("_ID"))
        .or_else(|| trimmed.strip_suffix("-ID"))
        .or_else(|| {
            if trimmed.len() > 2 && (trimmed.ends_with("Id") || trimmed.ends_with("ID")) {
                Some(&trimmed[..trimmed.len() - 2])
            } else {
                None
            }
        })
        .unwrap_or(trimmed);

    let words = split_identifier_words(stem);
    if words.is_empty() {
        return vec!["Detail".to_owned()];
    }
    words
        .into_iter()
        .filter(|w| !EPHEMERAL_PARAMS.contains(&w.to_ascii_lowercase().as_str()))
        .map(|w| capitalize(&w))
        .collect()
}

fn split_identifier_words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    for part in input.split(['-', '_']).filter(|p| !p.is_empty()) {
        let mut current = String::new();
        for ch in part.chars() {
            if ch.is_uppercase() && !current.is_empty() && !current.ends_with(char::is_uppercase) {
                words.push(current.to_ascii_lowercase());
                current = String::new();
            }
            current.push(ch);
        }
        if !current.is_empty() {
            words.push(current.to_ascii_lowercase());
        }
    }
    words
}

fn push_dedup_consecutive(words: &mut Vec<String>, word: String) {
    if words
        .last()
        .is_some_and(|prev| prev.eq_ignore_ascii_case(&word))
    {
        return;
    }
    words.push(word);
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = first.to_uppercase().to_string();
    out.push_str(chars.as_str());
    out
}

/// Computes inherited App Router boundary state coverage for a `page.*` directory.
#[must_use]
pub fn compute_inherited_states(
    app_root: &Path,
    page_dir: &Path,
    loading_dirs: &BTreeSet<PathBuf>,
    error_dirs: &BTreeSet<PathBuf>,
    not_found_dirs: &BTreeSet<PathBuf>,
    unauthorized_dirs: &BTreeSet<PathBuf>,
) -> (SurfaceStates, bool) {
    let mut states = SurfaceStates {
        normal: StateCoverage::Covered,
        empty: StateCoverage::Missing,
        loading: StateCoverage::Missing,
        error: StateCoverage::Missing,
        unauthorized: StateCoverage::Missing,
    };
    let mut has_not_found = false;

    let mut current = Some(page_dir);
    while let Some(dir) = current {
        if loading_dirs.contains(dir) {
            states.loading = StateCoverage::Covered;
        }
        if error_dirs.contains(dir) {
            states.error = StateCoverage::Covered;
        }
        if not_found_dirs.contains(dir) {
            has_not_found = true;
        }
        if unauthorized_dirs.contains(dir) {
            states.unauthorized = StateCoverage::Covered;
        }
        if dir == app_root {
            break;
        }
        current = dir.parent();
    }

    (states, has_not_found)
}
