use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;

use crate::security::{is_denied_path, read_confined_file};
use crate::{MultistackKind, MultistackRoute};

const HTTP_METHODS: &[&str] = &["get", "post", "put", "patch", "delete", "options", "head"];

/// Scans an `openapi.{json,yaml,yml}` specification file and extracts route paths + HTTP methods.
pub(crate) fn scan_openapi_file(
    canonical_root: &Path,
    path: &Path,
    out: &mut BTreeSet<MultistackRoute>,
) -> bool {
    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = file_name.to_ascii_lowercase();
    let is_json = lower == "openapi.json";
    let is_yaml = lower == "openapi.yaml" || lower == "openapi.yml";
    if !is_json && !is_yaml {
        return false;
    }
    let rel = path.strip_prefix(canonical_root).unwrap_or(path);
    if is_denied_path(rel) {
        return false;
    }
    let Some((source_file, content)) = read_confined_file(canonical_root, path) else {
        return false;
    };

    let routes = if is_json {
        parse_openapi_json(&content, &source_file)
    } else {
        parse_openapi_yaml(&content, &source_file)
    };
    for route in routes {
        out.insert(route);
    }
    true
}

fn parse_openapi_json(content: &str, source_file: &str) -> Vec<MultistackRoute> {
    let Ok(doc) = serde_json::from_str::<Value>(content) else {
        return Vec::new();
    };
    let Some(paths) = doc.get("paths").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut routes = Vec::new();
    for (route_path, item) in paths {
        if !route_path.starts_with('/') {
            continue;
        }
        let Some(item_obj) = item.as_object() else {
            continue;
        };
        let mut found_method = false;
        for (key, op) in item_obj {
            let lower = key.to_ascii_lowercase();
            if HTTP_METHODS.contains(&lower.as_str()) {
                found_method = true;
                let op_name = op
                    .get("operationId")
                    .or_else(|| op.get("summary"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                routes.push(MultistackRoute {
                    stack: MultistackKind::OpenApi,
                    path: route_path.clone(),
                    method: Some(lower.to_ascii_uppercase()),
                    source_file: source_file.to_owned(),
                    name: op_name,
                });
            }
        }
        if !found_method {
            routes.push(MultistackRoute {
                stack: MultistackKind::OpenApi,
                path: route_path.clone(),
                method: None,
                source_file: source_file.to_owned(),
                name: None,
            });
        }
    }
    routes
}

/// Minimal indentation-aware YAML parser for the `OpenAPI` `paths:` section (zero extra deps).
fn parse_openapi_yaml(content: &str, source_file: &str) -> Vec<MultistackRoute> {
    let mut routes = Vec::new();
    let mut in_paths = false;
    let mut paths_indent = 0usize;
    let mut current_path: Option<String> = None;
    let mut current_path_indent = 0usize;
    let mut current_method: Option<String> = None;
    let mut current_method_indent = 0usize;
    let mut current_op_name: Option<String> = None;

    let flush_method = |routes: &mut Vec<MultistackRoute>,
                        current_path: &Option<String>,
                        current_method: &mut Option<String>,
                        current_op_name: &mut Option<String>| {
        if let (Some(p), Some(m)) = (current_path.as_ref(), current_method.take()) {
            routes.push(MultistackRoute {
                stack: MultistackKind::OpenApi,
                path: p.clone(),
                method: Some(m),
                source_file: source_file.to_owned(),
                name: current_op_name.take(),
            });
        } else {
            *current_op_name = None;
        }
    };

    for raw_line in content.lines() {
        let without_comment = strip_yaml_comment(raw_line);
        let trimmed = without_comment.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = raw_line.bytes().take_while(|b| *b == b' ').count();

        if !in_paths {
            if trimmed == "paths:" || trimmed.starts_with("paths: ") {
                in_paths = true;
                paths_indent = indent;
            }
            continue;
        }

        if indent <= paths_indent {
            flush_method(
                &mut routes,
                &current_path,
                &mut current_method,
                &mut current_op_name,
            );
            break;
        }

        let Some((raw_key, raw_val)) = trimmed.split_once(':') else {
            continue;
        };
        let key = unquote_yaml(raw_key.trim());
        let val = unquote_yaml(raw_val.trim());

        if key.starts_with('/') {
            flush_method(
                &mut routes,
                &current_path,
                &mut current_method,
                &mut current_op_name,
            );
            current_path = Some(key);
            current_path_indent = indent;
            current_method = None;
            continue;
        }

        if current_path.is_some() && indent > current_path_indent {
            let key_lower = key.to_ascii_lowercase();
            if HTTP_METHODS.contains(&key_lower.as_str())
                && (current_method.is_none() || indent <= current_method_indent)
            {
                flush_method(
                    &mut routes,
                    &current_path,
                    &mut current_method,
                    &mut current_op_name,
                );
                current_method = Some(key_lower.to_ascii_uppercase());
                current_method_indent = indent;
                continue;
            }
            if current_method.is_some()
                && indent > current_method_indent
                && (key == "operationId" || (key == "summary" && current_op_name.is_none()))
                && !val.is_empty()
            {
                current_op_name = Some(val);
            }
        }
    }

    flush_method(
        &mut routes,
        &current_path,
        &mut current_method,
        &mut current_op_name,
    );
    routes
}

fn strip_yaml_comment(line: &str) -> &str {
    let mut in_quote: Option<char> = None;
    for (idx, ch) in line.char_indices() {
        if let Some(q) = in_quote {
            if ch == q {
                in_quote = None;
            }
        } else {
            match ch {
                '"' | '\'' => in_quote = Some(ch),
                '#' => return &line[..idx],
                _ => {}
            }
        }
    }
    line
}

fn unquote_yaml(s: &str) -> String {
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1].to_owned()
    } else {
        s.to_owned()
    }
}
