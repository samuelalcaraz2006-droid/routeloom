use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use routeloom_model::{
    DesignComponentRef, DesignContract, DesignToken, DesignTokenCategory, RevHash,
};
use routeloom_ports::PortError;

use crate::scanner::to_posix_string;
use crate::security::{confine_existing_path, is_denied_path, read_confined_file};

const MAX_TOKENS: usize = 250;
const MAX_COMPONENTS: usize = 100;
const MAX_THEME_SUMMARY_CHARS: usize = 800;

const fn category_quota(cat: DesignTokenCategory) -> usize {
    match cat {
        DesignTokenCategory::Color => 120,
        DesignTokenCategory::Spacing => 35,
        DesignTokenCategory::Font => 30,
        DesignTokenCategory::Radius => 25,
        DesignTokenCategory::Shadow | DesignTokenCategory::Other => 20,
    }
}

const KNOWN_CSS_FILENAMES: &[&str] = &[
    "globals.css",
    "global.css",
    "theme.css",
    "tokens.css",
    "variables.css",
    "styles.css",
    "design-tokens.css",
];

const SCRIPT_EXTENSIONS: &[&str] = &["ts", "tsx", "js", "jsx"];

/// Read-only static scanner extracting CSS custom properties, `DESIGN.md` summary,
/// and UI primitive component names into a canonical [`DesignContract`].
#[allow(clippy::too_many_lines)]
pub fn scan_design_contract(
    repo_root: &Path,
    extra_css_paths: &[String],
    exclude: &[String],
    max_file_bytes: u64,
) -> Result<Option<DesignContract>, PortError> {
    let canonical_root =
        fs::canonicalize(repo_root).map_err(|_| PortError::InvalidRoot(repo_root.to_path_buf()))?;
    if !canonical_root.is_dir() {
        return Err(PortError::InvalidRoot(canonical_root));
    }

    let candidate_dirs = collect_search_dirs(&canonical_root, exclude);
    let mut css_files = BTreeSet::new();

    for dir in &candidate_dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if !Path::new(&lower)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("css"))
            {
                continue;
            }
            let rel = path.strip_prefix(&canonical_root).unwrap_or(&path);
            if is_denied_path(rel) {
                continue;
            }
            if let Ok(confined) = confine_existing_path(&canonical_root, &path) {
                css_files.insert(confined);
            }
        }
    }

    for extra_rel in extra_css_paths {
        let rel_path = Path::new(extra_rel);
        if rel_path.is_absolute() || extra_rel.contains("..") || is_denied_path(rel_path) {
            continue;
        }
        let candidate = canonical_root.join(rel_path);
        if candidate.is_file() {
            if let Ok(confined) = confine_existing_path(&canonical_root, &candidate) {
                css_files.insert(confined);
            }
        }
    }

    let mut tokens_by_name: BTreeMap<String, DesignToken> = BTreeMap::new();
    let mut source_files = BTreeSet::new();

    for css_path in css_files {
        let Ok((confined, content)) =
            read_confined_file(&canonical_root, &css_path, max_file_bytes)
        else {
            continue;
        };
        let file_name = confined
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_known_name = KNOWN_CSS_FILENAMES.contains(&file_name.as_str());
        if !is_known_name && !content.contains(":root") && !content.contains("@theme") {
            continue;
        }

        let rel_str = to_posix_string(confined.strip_prefix(&canonical_root).unwrap_or(&confined));
        let parsed = parse_css_tokens(&content, &rel_str);
        if !parsed.is_empty() {
            source_files.insert(rel_str);
            for token in parsed {
                tokens_by_name.entry(token.name.clone()).or_insert(token);
            }
        }
    }

    let (theme_summary, design_md_rel) = read_design_md_summary(&canonical_root, max_file_bytes);
    if let Some(rel) = design_md_rel {
        source_files.insert(rel);
    }

    let components = scan_ui_components(&canonical_root, exclude);
    for comp in &components {
        if let Some(parent) = Path::new(&comp.source_file).parent() {
            let parent_str = to_posix_string(parent);
            if !parent_str.is_empty() {
                source_files.insert(parent_str);
            }
        }
    }

    if tokens_by_name.is_empty() && theme_summary.is_empty() && components.is_empty() {
        return Ok(None);
    }

    let tokens: Vec<DesignToken> = select_balanced_tokens(tokens_by_name);

    let placeholder_hash: RevHash = "00000000"
        .parse()
        .map_err(|err| PortError::Scanner(format!("invalid placeholder hash: {err}")))?;

    let mut contract = DesignContract {
        theme_summary,
        source_files: source_files.into_iter().collect(),
        canonical_glossary: Vec::new(),
        anti_patterns: Vec::new(),
        updated_at: Utc::now(),
        rev_hash: placeholder_hash,
        tokens,
        components,
        approved_registries: Vec::new(),
        expressiveness_by_zone: BTreeMap::new(),
        motion_profile: None,
        art_direction: None,
    };
    contract.normalize();
    contract
        .refresh_rev_hash()
        .map_err(|err| PortError::Scanner(err.to_string()))?;

    Ok(Some(contract))
}

fn select_balanced_tokens(mut tokens_by_name: BTreeMap<String, DesignToken>) -> Vec<DesignToken> {
    promote_var_color_tokens(&mut tokens_by_name);

    let var_refs_by_token: BTreeMap<String, Vec<String>> = tokens_by_name
        .iter()
        .map(|(name, tok)| (name.clone(), extract_var_refs(&tok.value)))
        .collect();

    let mut all_var_targets: BTreeSet<String> = BTreeSet::new();
    let mut semantic_roots: Vec<String> = Vec::new();
    for (name, tok) in &tokens_by_name {
        if let Some(refs) = var_refs_by_token.get(name) {
            all_var_targets.extend(refs.iter().cloned());
        }
        if tok.category == DesignTokenCategory::Color && is_priority_semantic_color_token(name) {
            semantic_roots.push(name.clone());
        }
    }

    // Collect transitive `var(--...)` dependencies of semantic color tokens so base palette
    // targets (e.g. `--slate-900`, `--white`) are never evicted before their semantic aliases.
    let mut semantic_deps: BTreeSet<String> = BTreeSet::new();
    let mut stack = semantic_roots;
    while let Some(cur) = stack.pop() {
        if !semantic_deps.insert(cur.clone()) {
            continue;
        }
        if let Some(refs) = var_refs_by_token.get(&cur) {
            for r in refs {
                if tokens_by_name.contains_key(r) && !semantic_deps.contains(r) {
                    stack.push(r.clone());
                }
            }
        }
    }

    let mut by_cat: BTreeMap<DesignTokenCategory, Vec<DesignToken>> = BTreeMap::new();
    for token in tokens_by_name.into_values() {
        by_cat.entry(token.category).or_default().push(token);
    }
    let mut selected = Vec::with_capacity(MAX_TOKENS);
    for cat in [
        DesignTokenCategory::Color,
        DesignTokenCategory::Font,
        DesignTokenCategory::Radius,
        DesignTokenCategory::Spacing,
        DesignTokenCategory::Shadow,
        DesignTokenCategory::Other,
    ] {
        if let Some(mut list) = by_cat.remove(&cat) {
            if cat == DesignTokenCategory::Color {
                list.sort_by(|a, b| {
                    color_quota_rank(&a.name, &semantic_deps, &all_var_targets)
                        .cmp(&color_quota_rank(&b.name, &semantic_deps, &all_var_targets))
                        .then_with(|| a.name.cmp(&b.name))
                });
            } else {
                list.sort_by(|a, b| a.name.cmp(&b.name));
            }
            list.truncate(category_quota(cat));
            selected.extend(list);
        }
    }
    selected.sort_by(|a, b| {
        token_priority(a.category)
            .cmp(&token_priority(b.category))
            .then_with(|| a.name.cmp(&b.name))
    });
    selected.truncate(MAX_TOKENS);
    selected
}

fn promote_var_color_tokens(tokens_by_name: &mut BTreeMap<String, DesignToken>) {
    let snapshot: BTreeMap<String, (String, DesignTokenCategory)> = tokens_by_name
        .iter()
        .map(|(k, v)| (k.clone(), (v.value.clone(), v.category)))
        .collect();

    let to_promote: Vec<String> = snapshot
        .iter()
        .filter(|(_, (_, cat))| *cat != DesignTokenCategory::Color)
        .filter_map(|(name, (val, _))| {
            if val.contains("var(") && resolves_to_color(name, &snapshot, 8, &mut BTreeSet::new()) {
                Some(name.clone())
            } else {
                None
            }
        })
        .collect();

    for name in to_promote {
        if let Some(tok) = tokens_by_name.get_mut(&name) {
            tok.category = DesignTokenCategory::Color;
        }
    }
}

fn resolves_to_color(
    name: &str,
    snapshot: &BTreeMap<String, (String, DesignTokenCategory)>,
    remaining_depth: usize,
    visiting: &mut BTreeSet<String>,
) -> bool {
    if remaining_depth == 0 || !visiting.insert(name.to_owned()) {
        return false;
    }
    let found = if let Some((value, cat)) = snapshot.get(name) {
        if *cat == DesignTokenCategory::Color {
            true
        } else {
            extract_var_refs(value)
                .into_iter()
                .any(|r| resolves_to_color(&r, snapshot, remaining_depth - 1, visiting))
        }
    } else {
        false
    };
    visiting.remove(name);
    found
}

fn extract_var_refs(value: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let mut rest = value;
    while let Some(idx) = rest.find("var(") {
        let after = &rest[idx + 4..];
        let trimmed = after.trim_start();
        if let Some(after_dashes) = trimmed.strip_prefix("--") {
            let end = after_dashes
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                .unwrap_or(after_dashes.len());
            if end > 0 {
                refs.push(format!("--{}", &after_dashes[..end]));
            }
            rest = &after_dashes[end..];
        } else {
            rest = after;
        }
    }
    refs
}

fn is_priority_semantic_color_token(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if n.contains("-canon-") {
        return false;
    }
    n.starts_with("--action-")
        || n.starts_with("--surface-")
        || n.starts_with("--text-")
        || n == "--text"
        || n == "--background"
        || n == "--foreground"
        || n.starts_with("--primary")
        || n.starts_with("--secondary")
        || n.starts_with("--accent")
        || n.starts_with("--muted")
        || n.starts_with("--danger")
        || n.starts_with("--warning")
        || n.starts_with("--success")
        || n.starts_with("--info")
        || n.starts_with("--card")
}

fn color_quota_rank(
    name: &str,
    semantic_deps: &BTreeSet<String>,
    all_var_targets: &BTreeSet<String>,
) -> u8 {
    let n = name.to_ascii_lowercase();
    if n.contains("-canon-") {
        return 3;
    }
    if is_priority_semantic_color_token(&n) || semantic_deps.contains(name) {
        return 0;
    }
    if all_var_targets.contains(name)
        || n.starts_with("--ink")
        || n.ends_with("-foreground")
        || n.ends_with("-fg")
        || n.ends_with("-bg")
        || n.ends_with("-text")
        || n.ends_with("-dark")
        || n.ends_with("-pale")
        || n.ends_with("-tint")
    {
        return 1;
    }
    2
}

fn token_priority(cat: DesignTokenCategory) -> u8 {
    match cat {
        DesignTokenCategory::Color => 0,
        DesignTokenCategory::Font => 1,
        DesignTokenCategory::Radius => 2,
        DesignTokenCategory::Spacing => 3,
        DesignTokenCategory::Shadow => 4,
        DesignTokenCategory::Other => 5,
    }
}

fn collect_search_dirs(canonical_root: &Path, exclude: &[String]) -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    for rel in ["", "src", "styles", "app", "src/app", "packages/ui/src"] {
        let p = if rel.is_empty() {
            canonical_root.to_path_buf()
        } else {
            canonical_root.join(rel)
        };
        if p.is_dir() {
            if let Ok(confined) = confine_existing_path(canonical_root, &p) {
                dirs.insert(confined);
            }
        }
    }

    for container in ["apps", "packages"] {
        let container_dir = canonical_root.join(container);
        if !container_dir.is_dir() {
            continue;
        }
        let Ok(confined_container) = confine_existing_path(canonical_root, &container_dir) else {
            continue;
        };
        let Ok(entries) = fs::read_dir(&confined_container) else {
            continue;
        };
        for entry in entries.flatten() {
            let child = entry.path();
            if !child.is_dir() {
                continue;
            }
            let Some(name) = child.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') || exclude.iter().any(|ex| ex == name) {
                continue;
            }
            for sub in ["", "src", "styles", "app", "src/app", "src/styles"] {
                let target = if sub.is_empty() {
                    child.clone()
                } else {
                    child.join(sub)
                };
                if target.is_dir() {
                    if let Ok(confined) = confine_existing_path(canonical_root, &target) {
                        dirs.insert(confined);
                    }
                }
            }
        }
    }

    dirs.into_iter().collect()
}

fn read_design_md_summary(canonical_root: &Path, max_file_bytes: u64) -> (String, Option<String>) {
    for rel in ["DESIGN.md", "docs/DESIGN.md", "apps/web/DESIGN.md"] {
        let candidate = canonical_root.join(rel);
        if !candidate.is_file() {
            continue;
        }
        if is_denied_path(Path::new(rel)) {
            continue;
        }
        if let Ok((_, content)) = read_confined_file(canonical_root, &candidate, max_file_bytes) {
            let trimmed: String = content
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with("<!--"))
                .take(12)
                .collect::<Vec<_>>()
                .join("\n");
            let summary = truncate_cleanly(&trimmed, MAX_THEME_SUMMARY_CHARS);
            if !summary.is_empty() {
                return (summary, Some(rel.to_owned()));
            }
        }
    }
    (String::new(), None)
}

fn truncate_cleanly(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_owned();
    }
    let prefix: String = input.chars().take(max_chars).collect();
    let cut = prefix
        .rfind('\n')
        .filter(|&i| i >= prefix.len() / 2)
        .or_else(|| prefix.rfind(' ').filter(|&i| i >= prefix.len() / 2))
        .unwrap_or(prefix.len());
    let trimmed = prefix[..cut].trim_end();
    format!("{trimmed}…")
}

fn scan_ui_components(canonical_root: &Path, exclude: &[String]) -> Vec<DesignComponentRef> {
    let mut ui_dirs = BTreeSet::new();
    for rel in [
        "components/ui",
        "src/components/ui",
        "packages/ui/src/components",
        "packages/ui/src/ui",
        "packages/ui/src",
    ] {
        let p = canonical_root.join(rel);
        if p.is_dir() {
            if let Ok(confined) = confine_existing_path(canonical_root, &p) {
                ui_dirs.insert(confined);
            }
        }
    }

    let apps_dir = canonical_root.join("apps");
    if apps_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&apps_dir) {
            for entry in entries.flatten() {
                let child = entry.path();
                let Some(name) = child.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if name.starts_with('.') || exclude.iter().any(|ex| ex == name) {
                    continue;
                }
                for sub in ["src/components/ui", "components/ui"] {
                    let target = child.join(sub);
                    if target.is_dir() {
                        if let Ok(confined) = confine_existing_path(canonical_root, &target) {
                            ui_dirs.insert(confined);
                        }
                    }
                }
            }
        }
    }

    let mut found: BTreeMap<String, DesignComponentRef> = BTreeMap::new();
    for dir in ui_dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !SCRIPT_EXTENSIONS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
            {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let lower = stem.to_ascii_lowercase();
            if lower == "index"
                || lower == "utils"
                || Path::new(&lower)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("test"))
                || Path::new(&lower)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("spec"))
                || lower.ends_with(".stories")
                || lower.starts_with("use-")
                || lower.starts_with("use")
            {
                continue;
            }
            let rel = path.strip_prefix(canonical_root).unwrap_or(&path);
            if is_denied_path(rel) {
                continue;
            }
            let name = kebab_to_pascal(stem);
            if name.is_empty() {
                continue;
            }
            found
                .entry(name.clone())
                .or_insert_with(|| DesignComponentRef {
                    name,
                    source_file: to_posix_string(rel),
                    kind: "primitive".to_owned(),
                });
        }
    }

    found.into_values().take(MAX_COMPONENTS).collect()
}

fn kebab_to_pascal(stem: &str) -> String {
    stem.split(['-', '_', '.'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// Pure-Rust CSS custom property extractor (`--name: value;`).
///
/// Strips `/* ... */` comments and extracts variables from token-bearing blocks
/// (`:root`, `@theme`, `.dark`, `[data-theme...]`, or top-level custom property declarations).
#[must_use]
pub fn parse_css_tokens(source: &str, source_file: &str) -> Vec<DesignToken> {
    let cleaned = strip_css_comments(source);
    let mut tokens = Vec::new();
    let mut seen = BTreeSet::new();

    for raw_decl in cleaned.split([';', '{', '}']) {
        let trimmed = raw_decl.trim();
        if !trimmed.starts_with("--") {
            continue;
        }
        let Some((name_part, value_part)) = trimmed.split_once(':') else {
            continue;
        };
        let name = name_part.trim();
        let value = value_part.trim();
        if name.len() < 3 || value.is_empty() || value.len() > 200 {
            continue;
        }
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        if !seen.insert(name.to_owned()) {
            continue;
        }
        let category = classify_token(name, value);
        tokens.push(DesignToken {
            name: name.to_owned(),
            value: value.to_owned(),
            category,
            source_file: source_file.to_owned(),
        });
    }

    tokens
}

fn strip_css_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push(' ');
        } else {
            let ch = input[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn classify_token(name: &str, value: &str) -> DesignTokenCategory {
    let n = name.to_ascii_lowercase();
    let v = value.to_ascii_lowercase();

    let is_explicit_color_value = v.starts_with('#')
        || v.starts_with("rgb(")
        || v.starts_with("rgba(")
        || v.starts_with("hsl(")
        || v.starts_with("hsla(")
        || v.starts_with("oklch(")
        || v.starts_with("oklab(");

    let is_non_color_motion_value = !is_explicit_color_value
        && (v.starts_with("cubic-bezier(")
            || v.starts_with("blur(")
            || v.starts_with("linear(")
            || v.starts_with("steps(")
            || is_duration_value(&v));

    if is_explicit_color_value || (!is_non_color_motion_value && has_color_token_name(&n)) {
        DesignTokenCategory::Color
    } else if n.contains("font") || n.contains("leading") || n.contains("tracking") {
        DesignTokenCategory::Font
    } else if n.contains("radius") || n.contains("rounded") {
        DesignTokenCategory::Radius
    } else if n.contains("shadow") || n.contains("elev") {
        DesignTokenCategory::Shadow
    } else if n.contains("space")
        || n.contains("spacing")
        || n.contains("gap")
        || n.contains("pad")
        || n.contains("width")
        || n.contains("height")
        || n.contains("size")
    {
        DesignTokenCategory::Spacing
    } else {
        DesignTokenCategory::Other
    }
}

fn is_duration_value(v: &str) -> bool {
    let num = v.strip_suffix("ms").or_else(|| v.strip_suffix('s'));
    num.is_some_and(|s| !s.is_empty() && s.trim().parse::<f64>().is_ok())
}

fn has_color_token_name(n: &str) -> bool {
    const SUBSTRINGS: &[&str] = &[
        "color",
        "-fg",
        "-bg",
        "-text",
        "-ink",
        "-border",
        "-tint",
        "-pale",
        "-surface",
        "-accent",
        "-muted",
        "-primary",
        "-secondary",
        "-danger",
        "-warning",
        "-success",
        "-info",
        "background",
        "foreground",
        "destructive",
        "outline",
        "brand",
    ];
    if SUBSTRINGS.iter().any(|s| n.contains(s)) {
        return true;
    }
    let body = n.strip_prefix("--").unwrap_or(n);
    body.split(['-', '_']).any(|seg| {
        matches!(
            seg,
            "bg" | "fg"
                | "ink"
                | "text"
                | "border"
                | "ring"
                | "surface"
                | "accent"
                | "muted"
                | "primary"
                | "secondary"
                | "danger"
                | "warning"
                | "success"
                | "info"
                | "white"
                | "black"
                | "paper"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_root_and_theme_css_tokens_and_components() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src/app")).unwrap();
        fs::create_dir_all(dir.path().join("src/components/ui")).unwrap();

        fs::write(
            dir.path().join("src/app/globals.css"),
            r#"
            /* comment with --ignored-token: #000; */
            @theme inline {
              --color-brand: #0f766e;
              --font-sans: "Inter", sans-serif;
              --radius-card: 12px;
            }
            :root {
              --surface-base: oklch(0.98 0 0);
              --spacing-unit: 4px;
              --shadow-card: 0 2px 8px rgba(0, 0, 0, 0.08);
            }
            "#,
        )
        .unwrap();

        fs::write(
            dir.path().join("DESIGN.md"),
            "# Theme\nCalm operational workspace.",
        )
        .unwrap();
        fs::write(
            dir.path().join("src/components/ui/data-table.tsx"),
            "export function DataTable() { return null; }",
        )
        .unwrap();
        fs::write(dir.path().join(".env.local"), "SECRET_TOKEN=nope").unwrap();

        let contract = scan_design_contract(dir.path(), &[], &[], 512 * 1024)
            .unwrap()
            .expect("expected design contract");

        assert!(contract
            .theme_summary
            .contains("Calm operational workspace"));
        assert!(contract
            .tokens
            .iter()
            .any(|t| t.name == "--color-brand" && t.category == DesignTokenCategory::Color));
        assert!(contract
            .tokens
            .iter()
            .any(|t| t.name == "--font-sans" && t.category == DesignTokenCategory::Font));
        assert!(contract
            .tokens
            .iter()
            .any(|t| t.name == "--radius-card" && t.category == DesignTokenCategory::Radius));
        assert!(!contract.tokens.iter().any(|t| t.name == "--ignored-token"));
        assert!(contract.components.iter().any(|c| c.name == "DataTable"));
    }

    #[test]
    fn balanced_quotas_preserve_fonts_and_radii_when_colors_exceed_cap() {
        use std::fmt::Write as _;
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src/app")).unwrap();
        let mut css = String::from(":root {\n");
        for i in 0..160 {
            let _ = writeln!(css, "  --color-swatch-{i:03}: #123456;");
        }
        css.push_str("  --font-display: \"Inter\", sans-serif;\n");
        css.push_str("  --radius-card: 12px;\n");
        css.push_str("  --spacing-section: 24px;\n");
        css.push_str("}\n");
        fs::write(dir.path().join("src/app/globals.css"), css).unwrap();
        let long_md = format!("# Theme\n{}", "word ".repeat(220));
        fs::write(dir.path().join("DESIGN.md"), long_md).unwrap();

        let contract = scan_design_contract(dir.path(), &[], &[], 512 * 1024)
            .unwrap()
            .expect("expected design contract");

        let colors = contract
            .tokens
            .iter()
            .filter(|t| t.category == DesignTokenCategory::Color)
            .count();
        assert_eq!(colors, 120);
        assert!(contract.tokens.iter().any(|t| t.name == "--font-display"));
        assert!(contract.tokens.iter().any(|t| t.name == "--radius-card"));
        assert!(contract
            .tokens
            .iter()
            .any(|t| t.name == "--spacing-section"));
        assert!(contract.theme_summary.ends_with('…'));
        assert!(!contract.theme_summary.ends_with("wor…"));
    }

    #[test]
    fn prioritizes_semantic_tokens_and_var_targets_and_skips_motion_false_positives() {
        use std::fmt::Write as _;
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src/app")).unwrap();
        let mut css = String::from(":root {\n");
        for i in 0..140 {
            let _ = writeln!(css, "  --zz-raw-{i:03}: #abcdef;");
        }
        css.push_str("  --z-brand-dark: #14294a;\n");
        css.push_str("  --z-paper: #ffffff;\n");
        css.push_str("  --action-primary-bg: var(--z-brand-dark);\n");
        css.push_str("  --action-primary-fg: var(--z-paper);\n");
        css.push_str("  --action-tertiary-fg: var(--z-brand-dark);\n");
        css.push_str("  --amber-dark: #8a5a00;\n");
        css.push_str("  --amber-pale: #fcefd2;\n");
        css.push_str("  --ink-strong: #14171f;\n");
        css.push_str("  --aui-spring-bounce-dur: 800ms;\n");
        css.push_str("  --aui-ease-t-color: cubic-bezier(0.25, 0.1, 0.25, 1);\n");
        css.push_str("}\n");
        fs::write(dir.path().join("src/app/globals.css"), css).unwrap();

        let contract = scan_design_contract(dir.path(), &[], &[], 512 * 1024)
            .unwrap()
            .expect("expected design contract");

        let by_name: BTreeMap<&str, DesignTokenCategory> = contract
            .tokens
            .iter()
            .map(|t| (t.name.as_str(), t.category))
            .collect();

        assert_eq!(
            by_name.get("--action-primary-bg"),
            Some(&DesignTokenCategory::Color)
        );
        assert_eq!(
            by_name.get("--action-primary-fg"),
            Some(&DesignTokenCategory::Color)
        );
        assert_eq!(
            by_name.get("--action-tertiary-fg"),
            Some(&DesignTokenCategory::Color)
        );
        assert_eq!(
            by_name.get("--z-brand-dark"),
            Some(&DesignTokenCategory::Color)
        );
        assert_eq!(by_name.get("--z-paper"), Some(&DesignTokenCategory::Color));
        assert_eq!(
            by_name.get("--amber-dark"),
            Some(&DesignTokenCategory::Color)
        );
        assert_eq!(
            by_name.get("--amber-pale"),
            Some(&DesignTokenCategory::Color)
        );
        assert_eq!(
            by_name.get("--ink-strong"),
            Some(&DesignTokenCategory::Color)
        );
        assert_ne!(
            by_name.get("--aui-spring-bounce-dur"),
            Some(&DesignTokenCategory::Color)
        );
        assert_ne!(
            by_name.get("--aui-ease-t-color"),
            Some(&DesignTokenCategory::Color)
        );
    }
}
