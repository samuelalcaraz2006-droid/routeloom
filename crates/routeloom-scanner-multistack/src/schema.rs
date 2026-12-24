use std::collections::BTreeSet;
use std::path::Path;

use crate::security::{is_denied_path, read_confined_file, to_posix_string};
use crate::{MultistackEntity, MultistackKind};

/// Scans a Prisma schema file (`prisma/schema.prisma` or `**/*.prisma`) for `model Name { ... }`.
pub(crate) fn scan_prisma_file(
    canonical_root: &Path,
    path: &Path,
    out: &mut BTreeSet<MultistackEntity>,
) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if !ext.eq_ignore_ascii_case("prisma") {
        return false;
    }
    let rel = path.strip_prefix(canonical_root).unwrap_or(path);
    if is_denied_path(rel) {
        return false;
    }
    let Some((source_file, content)) = read_confined_file(canonical_root, path) else {
        return false;
    };
    for entity in parse_prisma_models(&content, &source_file) {
        out.insert(entity);
    }
    true
}

/// Scans a TypeScript/JavaScript file for Drizzle `pgTable("name", { ... })` declarations.
pub(crate) fn scan_drizzle_file(
    canonical_root: &Path,
    path: &Path,
    out: &mut BTreeSet<MultistackEntity>,
) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if !matches!(
        ext.to_ascii_lowercase().as_str(),
        "ts" | "tsx" | "js" | "jsx" | "mts" | "mjs" | "cjs"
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
    if !content.contains("pgTable") {
        return false;
    }
    let entities = parse_drizzle_tables(&content, &source_file);
    let found = !entities.is_empty();
    for entity in entities {
        out.insert(entity);
    }
    found
}

fn parse_prisma_models(content: &str, source_file: &str) -> Vec<MultistackEntity> {
    let mut entities = Vec::new();
    let mut current_name: Option<String> = None;
    let mut current_table: Option<String> = None;
    let mut current_fields: Vec<String> = Vec::new();

    for raw_line in content.lines() {
        let line = raw_line.split("//").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = current_name.as_ref() {
            if line.starts_with('}') {
                entities.push(MultistackEntity {
                    stack: MultistackKind::Prisma,
                    name: name.clone(),
                    table_name: current_table.take(),
                    fields: std::mem::take(&mut current_fields),
                    source_file: source_file.to_owned(),
                });
                current_name = None;
                continue;
            }
            if let Some(mapped) = parse_prisma_map_attr(line) {
                current_table = Some(mapped);
                continue;
            }
            if line.starts_with("@@") {
                continue;
            }
            if let Some(field_name) = line.split_whitespace().next() {
                if is_valid_identifier(field_name) {
                    current_fields.push(field_name.to_owned());
                }
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("model") {
            let after_kw = rest.trim_start();
            if rest.len() == after_kw.len() {
                continue;
            }
            if let Some(name) = after_kw
                .split(|c: char| c.is_whitespace() || c == '{')
                .next()
                .filter(|n| is_valid_identifier(n))
            {
                if after_kw.contains('{') {
                    current_name = Some(name.to_owned());
                    current_table = None;
                    current_fields.clear();
                }
            }
        }
    }

    entities
}

fn parse_prisma_map_attr(line: &str) -> Option<String> {
    let rest = line.strip_prefix("@@map(")?;
    let trimmed = rest.trim_start();
    let quote = trimmed.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let after_quote = &trimmed[quote.len_utf8()..];
    let end = after_quote.find(quote)?;
    Some(after_quote[..end].to_owned())
}

fn parse_drizzle_tables(content: &str, source_file: &str) -> Vec<MultistackEntity> {
    let mut entities = Vec::new();
    let mut cursor = 0;

    while let Some(rel_idx) = content[cursor..].find("pgTable") {
        let abs = cursor + rel_idx;
        let prev_ok = abs == 0 || !is_ident_byte(content.as_bytes()[abs - 1]);
        let after_kw = abs + "pgTable".len();
        if !prev_ok {
            cursor = after_kw;
            continue;
        }
        let rest = content[after_kw..].trim_start();
        let Some(after_paren) = rest.strip_prefix('(') else {
            cursor = after_kw;
            continue;
        };
        let args = after_paren.trim_start();
        let Some((table_name, consumed)) = parse_quoted_string(args) else {
            cursor = after_kw;
            continue;
        };

        // Optional variable name immediately before `= pgTable(`.
        let var_name =
            extract_preceding_var_name(&content[..abs]).unwrap_or_else(|| table_name.clone());

        let after_name = args[consumed..].trim_start();
        let fields = if let Some(after_comma) = after_name.strip_prefix(',') {
            let col_start = after_comma.trim_start();
            if col_start.starts_with('{') {
                extract_balanced_braces(col_start).map_or_default(extract_object_keys)
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };

        entities.push(MultistackEntity {
            stack: MultistackKind::Drizzle,
            name: var_name,
            table_name: Some(table_name),
            fields,
            source_file: source_file.to_owned(),
        });

        cursor = after_kw;
    }

    entities
}

fn extract_preceding_var_name(before: &str) -> Option<String> {
    let trimmed = before.trim_end();
    let before_eq = trimmed.strip_suffix('=')?.trim_end();
    let token = before_eq
        .rsplit(|c: char| c.is_whitespace() || c == ':' || c == ';')
        .next()?;
    if is_valid_identifier(token) {
        Some(token.to_owned())
    } else {
        None
    }
}

fn extract_object_keys(body: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut depth_paren = 0usize;
    let mut depth_brace = 0usize;
    let mut depth_bracket = 0usize;
    let bytes = body.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // Skip line comments.
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        match bytes[i] {
            b'"' | b'\'' | b'`' => {
                if depth_paren == 0 && depth_brace == 0 && depth_bracket == 0 {
                    if let Some((key, consumed)) = parse_quoted_string(&body[i..]) {
                        let after = body[i + consumed..].trim_start();
                        if after.starts_with(':') && !key.is_empty() {
                            keys.push(key);
                        }
                        i += consumed;
                        continue;
                    }
                } else if let Some((_, consumed)) = parse_quoted_string(&body[i..]) {
                    i += consumed;
                    continue;
                }
            }
            b'(' => depth_paren += 1,
            b')' => depth_paren = depth_paren.saturating_sub(1),
            b'{' => depth_brace += 1,
            b'}' => depth_brace = depth_brace.saturating_sub(1),
            b'[' => depth_bracket += 1,
            b']' => depth_bracket = depth_bracket.saturating_sub(1),
            b if depth_paren == 0
                && depth_brace == 0
                && depth_bracket == 0
                && (b.is_ascii_alphabetic() || b == b'_') =>
            {
                let start = i;
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                let ident = &body[start..i];
                let after = body[i..].trim_start();
                if after.starts_with(':') {
                    keys.push(ident.to_owned());
                }
                continue;
            }
            _ => {}
        }
        i += 1;
    }

    keys
}

fn extract_balanced_braces(input: &str) -> Option<&str> {
    let mut chars = input.char_indices();
    let (_, first) = chars.next()?;
    if first != '{' {
        return None;
    }
    let mut depth = 1usize;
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
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&input[1..idx]);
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

fn is_valid_identifier(s: &str) -> bool {
    let mut bytes = s.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_') && bytes.all(is_ident_byte)
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}
