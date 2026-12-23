use std::fs;
use std::path::{Component, Path, PathBuf};

const DENIED_DIRS: &[&str] = &[".git", "node_modules", ".next"];
const DENIED_FILENAMES: &[&str] = &[".npmrc", ".netrc", "id_rsa", "id_ed25519"];
const DENIED_EXTENSIONS: &[&str] = &["pem", "key", "p12", "pfx", "crt", "der", "jks"];

/// Immutable hardcoded denylist matching `SECURITY.md`.
///
/// Rejects `.git/`, `node_modules/`, `.next/`, `.routeloom/local/`, `.env*`,
/// credential files, and private key/certificate extensions.
#[must_use]
pub fn is_denied_path(rel: &Path) -> bool {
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

/// Returns `true` if any normal directory/file component in `rel` matches `exclude`
/// (case-insensitive).
#[must_use]
pub fn is_excluded_path(rel: &Path, exclude: &[String]) -> bool {
    for component in rel.components() {
        if let Component::Normal(os_str) = component {
            let s = os_str.to_string_lossy();
            if exclude.iter().any(|ex| s.eq_ignore_ascii_case(ex)) {
                return true;
            }
        }
    }
    false
}

/// Validates and confines a configured relative directory inside `canonical_repo_root`.
///
/// Returns `Ok(None)` if the directory simply does not exist.
pub fn confine_optional_relative_dir(
    canonical_repo_root: &Path,
    dir_rel: &str,
) -> Result<Option<PathBuf>, String> {
    let rel_path = Path::new(dir_rel);
    if dir_rel.is_empty() || rel_path.is_absolute() || dir_rel.starts_with('\\') {
        return Err(format!("migration_dir `{dir_rel}` must be a relative path"));
    }
    let bytes = dir_rel.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!(
            "migration_dir `{dir_rel}` cannot contain a Windows drive prefix"
        ));
    }
    if rel_path.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err(format!(
            "migration_dir `{dir_rel}` cannot traverse parent directories (`..`)"
        ));
    }
    if is_denied_path(rel_path) {
        return Err(format!(
            "migration_dir `{dir_rel}` is denied by security policy"
        ));
    }

    let joined = canonical_repo_root.join(rel_path);
    if !joined.exists() && fs::symlink_metadata(&joined).is_err() {
        return Ok(None);
    }

    let canonical = confine_existing_path(canonical_repo_root, &joined)?;
    if !canonical.is_dir() {
        return Err(format!("migration_dir `{dir_rel}` is not a directory"));
    }
    Ok(Some(canonical))
}

/// Canonicalizes an existing path and enforces strict containment inside `canonical_repo_root`.
pub fn confine_existing_path(canonical_repo_root: &Path, path: &Path) -> Result<PathBuf, String> {
    let _meta = fs::symlink_metadata(path)
        .map_err(|err| format!("cannot stat `{}`: {err}", path.display()))?;
    let canonical = fs::canonicalize(path)
        .map_err(|err| format!("cannot canonicalize `{}`: {err}", path.display()))?;
    if !canonical.starts_with(canonical_repo_root) {
        return Err(format!(
            "resolved path `{}` escapes repository root",
            path.display()
        ));
    }
    Ok(canonical)
}

/// Reads a UTF-8 source file strictly enforcing confinement, denylist, and byte limit.
pub fn read_confined_file(
    canonical_repo_root: &Path,
    path: &Path,
    max_bytes: u64,
) -> Result<(PathBuf, String), String> {
    let canonical = confine_existing_path(canonical_repo_root, path)?;
    let rel = canonical
        .strip_prefix(canonical_repo_root)
        .map_err(|_| "resolved path escapes repository root".to_owned())?;
    if is_denied_path(rel) {
        return Err(format!(
            "path `{}` is denied by security policy",
            rel.display()
        ));
    }

    let meta = fs::metadata(&canonical)
        .map_err(|err| format!("cannot read metadata for `{}`: {err}", rel.display()))?;
    if !meta.is_file() {
        return Err(format!("path `{}` is not a regular file", rel.display()));
    }
    if meta.len() > max_bytes {
        return Err(format!(
            "file `{}` exceeds max size ({} > {} bytes)",
            rel.display(),
            meta.len(),
            max_bytes
        ));
    }

    let content = fs::read_to_string(&canonical)
        .map_err(|err| format!("failed to read `{}` as UTF-8: {err}", rel.display()))?;
    Ok((canonical, content))
}

/// Normalizes a path relative to the repository root to forward-slash UTF-8 text.
#[must_use]
pub fn to_forward_slash_rel(canonical_repo_root: &Path, canonical_path: &Path) -> Option<String> {
    let rel = canonical_path.strip_prefix(canonical_repo_root).ok()?;
    let mut parts = Vec::new();
    for component in rel.components() {
        if let Component::Normal(os_str) = component {
            parts.push(os_str.to_string_lossy().into_owned());
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

/// Validates a candidate application role literal extracted from SQL or TypeScript.
#[must_use]
pub fn is_valid_role_candidate(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 40 || trimmed.starts_with('/') {
        return false;
    }
    if trimmed.chars().any(char::is_whitespace) {
        return false;
    }
    if !trimmed
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        return false;
    }
    if !trimmed.chars().any(char::is_alphabetic) {
        return false;
    }
    // Reject UUID-like strings (36 chars with hyphens at standard positions).
    if trimmed.len() == 36
        && trimmed.as_bytes()[8] == b'-'
        && trimmed.as_bytes()[13] == b'-'
        && trimmed.as_bytes()[18] == b'-'
        && trimmed.as_bytes()[23] == b'-'
    {
        return false;
    }
    true
}

/// Returns `true` if `role` is a built-in Postgres/Supabase SQL role rather than an app role.
#[must_use]
pub fn is_sql_builtin_role(role: &str) -> bool {
    matches!(
        role.to_ascii_lowercase().as_str(),
        "authenticated"
            | "anon"
            | "service_role"
            | "public"
            | "postgres"
            | "supabase_admin"
            | "supabase_auth_admin"
            | "supabase_storage_admin"
            | "authenticator"
            | "dashboard_user"
            | "pgbouncer"
    )
}

/// Converts a `snake_case` or kebab-case identifier into a human-friendly display name.
///
/// Examples: `"chef_equipe"` -> `"Chef equipe"`, `"admin"` -> `"Admin"`.
#[must_use]
pub fn humanize_identifier(raw: &str) -> String {
    let normalized: String = raw
        .split(['_', '-'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut chars = normalized.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(normalized.len());
    for ch in first.to_uppercase() {
        out.push(ch);
    }
    out.push_str(chars.as_str());
    out
}

/// Splits an identifier or path on separators (`_`, `-`, `/`, `.`) and camelCase boundaries
/// and returns lowercase word tokens.
fn split_identifier_words(raw: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = raw.chars().collect();

    for (idx, &ch) in chars.iter().enumerate() {
        if matches!(ch, '_' | '-' | '/' | '.' | '\\' | ' ') {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        if !ch.is_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        let prev_is_lower_or_digit =
            idx > 0 && (chars[idx - 1].is_ascii_lowercase() || chars[idx - 1].is_ascii_digit());
        let next_is_lower = idx + 1 < chars.len() && chars[idx + 1].is_ascii_lowercase();
        let prev_is_upper = idx > 0 && chars[idx - 1].is_ascii_uppercase();
        if ch.is_ascii_uppercase()
            && !current.is_empty()
            && (prev_is_lower_or_digit || (prev_is_upper && next_is_lower))
        {
            words.push(std::mem::take(&mut current));
        }
        current.push(ch.to_ascii_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Returns `true` if `raw` contains the standalone word `role` or `roles`
/// (avoiding false matches like `controle`, `controller`, `payroll`, `patrol`, `scroller`).
#[must_use]
pub fn contains_role_word(raw: &str) -> bool {
    split_identifier_words(raw)
        .iter()
        .any(|w| matches!(w.as_str(), "role" | "roles"))
}

/// Returns `true` if `raw` contains the standalone word `auth`.
#[must_use]
pub fn contains_auth_word(raw: &str) -> bool {
    split_identifier_words(raw).iter().any(|w| w == "auth")
}
