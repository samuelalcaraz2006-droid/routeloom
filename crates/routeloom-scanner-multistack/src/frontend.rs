use std::collections::BTreeSet;
use std::path::Path;

use crate::security::{is_denied_path, read_confined_file, to_posix_string};
use crate::{MultistackKind, MultistackRoute};

/// Scans a single file for Vite / React Router routes (`<Route path="...">`,
/// `createBrowserRouter([...])`, `createHashRouter([...])`, `createMemoryRouter([...])`,
/// and `routes = [...]` route object arrays).
pub(crate) fn scan_react_router_file(
    canonical_root: &Path,
    path: &Path,
    out: &mut BTreeSet<MultistackRoute>,
) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if !matches!(
        ext.to_ascii_lowercase().as_str(),
        "ts" | "tsx" | "js" | "jsx" | "mts" | "mjs"
    ) {
        return false;
    }
    let rel = path.strip_prefix(canonical_root).unwrap_or(path);
    if is_denied_path(rel) {
        return false;
    }
    let rel_lower = to_posix_string(rel).to_ascii_lowercase();
    if rel_lower.ends_with(".d.ts") || rel_lower.contains(".test.") || rel_lower.contains(".spec.")
    {
        return false;
    }
    let Some((source_file, content)) = read_confined_file(canonical_root, path) else {
        return false;
    };

    let has_jsx_route = content.contains("<Route");
    let has_router_fn = content.contains("createBrowserRouter")
        || content.contains("createHashRouter")
        || content.contains("createMemoryRouter");
    let has_routes_array = content.contains("routes") && content.contains("path");

    if !has_jsx_route && !has_router_fn && !has_routes_array {
        return true;
    }

    if has_jsx_route {
        for route_path in extract_jsx_route_paths(&content) {
            out.insert(MultistackRoute {
                stack: MultistackKind::ViteReactRouter,
                path: normalize_route_path(&route_path),
                method: None,
                source_file: source_file.clone(),
                name: None,
            });
        }
    }

    if has_router_fn {
        for fn_name in [
            "createBrowserRouter",
            "createHashRouter",
            "createMemoryRouter",
        ] {
            for route_path in extract_router_call_paths(&content, fn_name) {
                out.insert(MultistackRoute {
                    stack: MultistackKind::ViteReactRouter,
                    path: normalize_route_path(&route_path),
                    method: None,
                    source_file: source_file.clone(),
                    name: Some(fn_name.to_owned()),
                });
            }
        }
    }

    if has_routes_array {
        for route_path in extract_named_routes_array_paths(&content) {
            out.insert(MultistackRoute {
                stack: MultistackKind::ViteReactRouter,
                path: normalize_route_path(&route_path),
                method: None,
                source_file: source_file.clone(),
                name: None,
            });
        }
    }

    true
}

/// Detects `SvelteKit` `src/routes/**/+page.svelte` files and maps them to routes.
pub(crate) fn scan_sveltekit_file(
    canonical_root: &Path,
    path: &Path,
    out: &mut BTreeSet<MultistackRoute>,
) -> bool {
    let rel = path.strip_prefix(canonical_root).unwrap_or(path);
    if is_denied_path(rel) {
        return false;
    }
    let rel_str = to_posix_string(rel);
    if !rel_str.ends_with("/+page.svelte") {
        return false;
    }
    let Some(rest) = rel_str.strip_prefix("src/routes/").or_else(|| {
        rel_str
            .find("/src/routes/")
            .map(|idx| &rel_str[idx + "/src/routes/".len()..])
    }) else {
        return false;
    };

    let dir_part = rest.strip_suffix("+page.svelte").unwrap_or(rest);
    let mut segments = Vec::new();
    for seg in dir_part.split('/').filter(|s| !s.is_empty()) {
        // Skip SvelteKit route groups like `(app)` or `(marketing)`.
        if seg.starts_with('(') && seg.ends_with(')') && seg.len() >= 2 {
            continue;
        }
        segments.push(seg);
    }
    let route_path = if segments.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", segments.join("/"))
    };

    out.insert(MultistackRoute {
        stack: MultistackKind::SvelteKit,
        path: route_path,
        method: None,
        source_file: rel_str,
        name: None,
    });
    true
}

/// Detects Nuxt `pages/**/*.vue` (and `app/pages/**/*.vue`) files and maps them to routes.
pub(crate) fn scan_nuxt_file(
    canonical_root: &Path,
    path: &Path,
    out: &mut BTreeSet<MultistackRoute>,
) -> bool {
    let rel = path.strip_prefix(canonical_root).unwrap_or(path);
    if is_denied_path(rel) {
        return false;
    }
    let rel_str = to_posix_string(rel);
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("vue"))
    {
        return false;
    }
    let Some(rest) = rel_str
        .strip_prefix("pages/")
        .or_else(|| rel_str.strip_prefix("app/pages/"))
        .or_else(|| {
            rel_str
                .find("/pages/")
                .map(|idx| &rel_str[idx + "/pages/".len()..])
        })
    else {
        return false;
    };

    let without_ext = rest.strip_suffix(".vue").unwrap_or(rest);
    let mut segments = Vec::new();
    for seg in without_ext.split('/').filter(|s| !s.is_empty()) {
        if seg == "index" {
            continue;
        }
        segments.push(seg);
    }
    let route_path = if segments.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", segments.join("/"))
    };

    out.insert(MultistackRoute {
        stack: MultistackKind::Nuxt,
        path: route_path,
        method: None,
        source_file: rel_str,
        name: None,
    });
    true
}

fn extract_jsx_route_paths(source: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut cursor = 0;
    while let Some(rel_idx) = source[cursor..].find("<Route") {
        let start = cursor + rel_idx + "<Route".len();
        let after = source.as_bytes().get(start).copied();
        if let Some(b) = after {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'$' {
                cursor = start;
                continue;
            }
        }
        let Some(tag_end_rel) = source[start..].find('>') else {
            break;
        };
        let tag_body = &source[start..start + tag_end_rel];
        if let Some(value) = extract_attr_string(tag_body, "path") {
            paths.push(value);
        }
        cursor = start + tag_end_rel + 1;
    }
    paths
}

fn extract_attr_string(tag_body: &str, attr: &str) -> Option<String> {
    let mut idx = 0;
    while let Some(pos) = tag_body[idx..].find(attr) {
        let abs = idx + pos;
        let prev_ok = abs == 0
            || tag_body.as_bytes()[abs - 1].is_ascii_whitespace()
            || tag_body.as_bytes()[abs - 1] == b'\n';
        let after_idx = abs + attr.len();
        if !prev_ok {
            idx = after_idx;
            continue;
        }
        let rest = tag_body[after_idx..].trim_start();
        if let Some(after_eq) = rest.strip_prefix('=') {
            let trimmed = after_eq.trim_start();
            if let Some((val, _)) = parse_quoted_string(trimmed) {
                return Some(val);
            }
            if let Some(inner) = trimmed.strip_prefix('{') {
                let inner_trimmed = inner.trim_start();
                if let Some((val, _)) = parse_quoted_string(inner_trimmed) {
                    return Some(val);
                }
            }
        }
        idx = after_idx;
    }
    None
}

fn extract_router_call_paths(source: &str, fn_name: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut cursor = 0;
    while let Some(rel_idx) = source[cursor..].find(fn_name) {
        let start = cursor + rel_idx + fn_name.len();
        let rest = source[start..].trim_start();
        let Some(after_paren) = rest.strip_prefix('(') else {
            cursor = start;
            continue;
        };
        let trimmed = after_paren.trim_start();
        if trimmed.starts_with('[') {
            if let Some(bracket_content) = extract_balanced(trimmed, '[', ']') {
                collect_route_object_paths(bracket_content, None, &mut paths);
            }
        }
        cursor = start;
    }
    paths
}

fn extract_named_routes_array_paths(source: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut cursor = 0;
    while let Some(rel_idx) = source[cursor..].find("routes") {
        let abs = cursor + rel_idx;
        let prev_ok = abs == 0 || !is_ident_char(source.as_bytes()[abs - 1]);
        let after_idx = abs + "routes".len();
        let next_ok = source
            .as_bytes()
            .get(after_idx)
            .is_none_or(|b| !is_ident_char(*b));
        if !prev_ok || !next_ok {
            cursor = after_idx;
            continue;
        }
        // Allow optional TypeScript type annotation like `const routes: RouteObject[] = [...]`.
        let after = &source[after_idx..];
        let Some(eq_rel) = after.find('=') else {
            cursor = after_idx;
            continue;
        };
        let before_eq = &after[..eq_rel];
        if before_eq.contains('\n') || before_eq.contains(';') {
            cursor = after_idx;
            continue;
        }
        let rhs = after[eq_rel + 1..].trim_start();
        if rhs.starts_with('[') {
            if let Some(bracket_content) = extract_balanced(rhs, '[', ']') {
                collect_route_object_paths(bracket_content, None, &mut paths);
            }
        }
        cursor = after_idx;
    }
    paths
}

fn collect_route_object_paths(array_body: &str, prefix: Option<&str>, out: &mut Vec<String>) {
    let mut pos = 0;
    let bytes = array_body.as_bytes();
    while pos < bytes.len() {
        if bytes[pos] == b'{' {
            if let Some(obj_body) = extract_balanced(&array_body[pos..], '{', '}') {
                let own_path = extract_top_level_path_prop(obj_body);
                let effective = match (prefix, own_path.as_deref()) {
                    (_, Some(p)) if p.starts_with('/') => Some(p.to_owned()),
                    (Some(parent), Some(child)) => Some(join_route_segments(parent, child)),
                    (None, Some(p)) => Some(p.to_owned()),
                    (Some(parent), None) => Some(parent.to_owned()),
                    (None, None) => None,
                };
                if let Some(p) = own_path {
                    let full = match prefix {
                        Some(parent) if !p.starts_with('/') => join_route_segments(parent, &p),
                        _ => p,
                    };
                    out.push(full);
                }
                if let Some(children_body) = extract_top_level_array_prop(obj_body, "children") {
                    collect_route_object_paths(children_body, effective.as_deref(), out);
                }
                pos += obj_body.len() + 2;
                continue;
            }
        }
        pos += 1;
    }
}

fn extract_top_level_path_prop(obj_body: &str) -> Option<String> {
    let mut depth_brace = 0usize;
    let mut depth_bracket = 0usize;
    let bytes = obj_body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' | b'`' => {
                if let Some((_, consumed)) = parse_quoted_string(&obj_body[i..]) {
                    i += consumed;
                    continue;
                }
            }
            b'{' => depth_brace += 1,
            b'}' => depth_brace = depth_brace.saturating_sub(1),
            b'[' => depth_bracket += 1,
            b']' => depth_bracket = depth_bracket.saturating_sub(1),
            _ if depth_brace == 0 && depth_bracket == 0 && obj_body[i..].starts_with("path") => {
                let prev_ok = i == 0 || !is_ident_char(bytes[i - 1]);
                let after = i + 4;
                let next_ok = bytes.get(after).is_none_or(|b| !is_ident_char(*b));
                if prev_ok && next_ok {
                    let rest = obj_body[after..].trim_start();
                    if let Some(after_colon) = rest.strip_prefix(':') {
                        let val_start = after_colon.trim_start();
                        if let Some((val, _)) = parse_quoted_string(val_start) {
                            return Some(val);
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn extract_top_level_array_prop<'a>(obj_body: &'a str, key: &str) -> Option<&'a str> {
    let mut depth_brace = 0usize;
    let mut depth_bracket = 0usize;
    let bytes = obj_body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' | b'`' => {
                if let Some((_, consumed)) = parse_quoted_string(&obj_body[i..]) {
                    i += consumed;
                    continue;
                }
            }
            b'{' => depth_brace += 1,
            b'}' => depth_brace = depth_brace.saturating_sub(1),
            b'[' => depth_bracket += 1,
            b']' => depth_bracket = depth_bracket.saturating_sub(1),
            _ if depth_brace == 0 && depth_bracket == 0 && obj_body[i..].starts_with(key) => {
                let prev_ok = i == 0 || !is_ident_char(bytes[i - 1]);
                let after = i + key.len();
                let next_ok = bytes.get(after).is_none_or(|b| !is_ident_char(*b));
                if prev_ok && next_ok {
                    let rest = obj_body[after..].trim_start();
                    if let Some(after_colon) = rest.strip_prefix(':') {
                        let val_start = after_colon.trim_start();
                        if val_start.starts_with('[') {
                            return extract_balanced(val_start, '[', ']');
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn extract_balanced(input: &str, open: char, close: char) -> Option<&str> {
    let mut chars = input.char_indices();
    let (_, first) = chars.next()?;
    if first != open {
        return None;
    }
    let mut depth = 1usize;
    let start = first.len_utf8();
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in chars {
        if let Some(q) = in_quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                in_quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' | '`' => in_quote = Some(ch),
            c if c == open => depth += 1,
            c if c == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(&input[start..idx]);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_quoted_string(input: &str) -> Option<(String, usize)> {
    let mut chars = input.char_indices();
    let (_, quote) = chars.next()?;
    if !matches!(quote, '"' | '\'' | '`') {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for (idx, ch) in chars {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == quote {
            return Some((out, idx + ch.len_utf8()));
        }
        out.push(ch);
    }
    None
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

fn join_route_segments(parent: &str, child: &str) -> String {
    let p = parent.trim_end_matches('/');
    let c = child.trim_start_matches('/');
    if p.is_empty() || p == "/" {
        format!("/{c}")
    } else if c.is_empty() {
        p.to_owned()
    } else {
        format!("{p}/{c}")
    }
}

fn normalize_route_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "/" {
        "/".to_owned()
    } else if trimmed.starts_with('/') || trimmed == "*" {
        trimmed.to_owned()
    } else {
        format!("/{trimmed}")
    }
}
