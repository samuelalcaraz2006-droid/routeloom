use std::fs;
use std::path::{Component, Path, PathBuf};

const DENIED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    ".next",
    ".svelte-kit",
    ".nuxt",
    "target",
    "dist",
    "build",
];
const DENIED_FILENAMES: &[&str] = &[".npmrc", ".netrc", "id_rsa", "id_ed25519"];
const DENIED_EXTENSIONS: &[&str] = &["pem", "key", "p12", "pfx", "crt", "der", "jks"];

pub(crate) const MAX_SCAN_FILE_BYTES: u64 = 4 * 1024 * 1024;
pub(crate) const MAX_SCAN_DEPTH: usize = 12;

/// Returns `true` if `rel` matches a denied directory, secret file, or key extension.
#[must_use]
pub(crate) fn is_denied_path(rel: &Path) -> bool {
    let mut parts = Vec::new();
    for component in rel.components() {
        if let Component::Normal(os_str) = component {
            let s = os_str.to_string_lossy();
            if DENIED_DIRS.iter().any(|d| s.eq_ignore_ascii_case(d)) {
                return true;
            }
            parts.push(s.to_ascii_lowercase());
        }
    }

    if parts.len() >= 2 && parts[0] == ".routeloom" && parts[1] == "local" {
        return true;
    }

    if let Some(file_name) = rel.file_name().and_then(|n| n.to_str()) {
        let lower = file_name.to_ascii_lowercase();
        if lower.starts_with(".env") || DENIED_FILENAMES.contains(&lower.as_str()) {
            return true;
        }
    }

    if let Some(ext) = rel.extension().and_then(|e| e.to_str()) {
        let lower = ext.to_ascii_lowercase();
        if DENIED_EXTENSIONS.contains(&lower.as_str()) {
            return true;
        }
    }

    false
}

/// Canonicalizes `path` and verifies it remains confined within `canonical_root`.
pub(crate) fn confine_existing_path(canonical_root: &Path, path: &Path) -> Option<PathBuf> {
    let canonical = fs::canonicalize(path).ok()?;
    if canonical.starts_with(canonical_root) {
        Some(canonical)
    } else {
        None
    }
}

/// Reads a UTF-8 file strictly enforcing containment, denylist, and max size.
pub(crate) fn read_confined_file(canonical_root: &Path, path: &Path) -> Option<(String, String)> {
    let canonical = confine_existing_path(canonical_root, path)?;
    let rel = canonical.strip_prefix(canonical_root).ok()?;
    if is_denied_path(rel) {
        return None;
    }
    let meta = fs::metadata(&canonical).ok()?;
    if !meta.is_file() || meta.len() > MAX_SCAN_FILE_BYTES {
        return None;
    }
    let content = fs::read_to_string(&canonical).ok()?;
    Some((to_posix_string(rel), content))
}

#[must_use]
pub(crate) fn to_posix_string(path: &Path) -> String {
    let mut parts = Vec::new();
    for component in path.components() {
        if let Component::Normal(os_str) = component {
            parts.push(os_str.to_string_lossy().into_owned());
        }
    }
    parts.join("/")
}
