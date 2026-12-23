use std::path::Path;

use routeloom_model::{StateCoverage, SurfaceStates};

/// File extensions recognized for Next.js App Router convention files.
pub const SCRIPT_EXTENSIONS: &[&str] = &["tsx", "ts", "jsx", "js"];

/// Recognized Next.js App Router special convention file kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConventionKind {
    Page,
    Loading,
    Error,
    NotFound,
    Unauthorized,
}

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
        if let std::path::Component::Normal(os_str) = component {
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

fn is_route_group(segment: &str) -> bool {
    segment.starts_with('(') && segment.ends_with(')') && segment.len() >= 2
}

/// Converts a route pattern into a clean human-readable Surface title.
#[must_use]
pub fn route_pattern_to_title(route: &str) -> String {
    if route == "/" {
        return "Home".to_owned();
    }
    let mut words = Vec::new();
    for segment in route.split('/').filter(|s| !s.is_empty()) {
        if segment.starts_with('[') && segment.ends_with(']') {
            words.push("Detail".to_owned());
        } else {
            for part in segment.split(['-', '_']).filter(|p| !p.is_empty()) {
                words.push(capitalize(part));
            }
        }
    }
    if words.is_empty() {
        "Home".to_owned()
    } else {
        words.join(" ")
    }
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
    loading_dirs: &std::collections::BTreeSet<std::path::PathBuf>,
    error_dirs: &std::collections::BTreeSet<std::path::PathBuf>,
    not_found_dirs: &std::collections::BTreeSet<std::path::PathBuf>,
    unauthorized_dirs: &std::collections::BTreeSet<std::path::PathBuf>,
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
