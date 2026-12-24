//! Pure-Rust WCAG 2.1 contrast calculator for CSS color tokens.

use std::collections::{BTreeMap, BTreeSet};

use routeloom_model::{ContrastCheckResult, DesignContract};

const MAX_CONTRAST_PAIRS: usize = 40;
const MAX_VAR_DEPTH: usize = 8;

/// Linearized-ready sRGB color with components normalized to `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl Rgb {
    /// Computes WCAG 2.1 relative luminance (`0.0` black to `1.0` white).
    #[must_use]
    pub fn relative_luminance(self) -> f64 {
        fn linearize(c: f64) -> f64 {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linearize(self.r.clamp(0.0, 1.0))
            + 0.7152 * linearize(self.g.clamp(0.0, 1.0))
            + 0.0722 * linearize(self.b.clamp(0.0, 1.0))
    }
}

/// Computes the WCAG 2.1 contrast ratio (`1.0..=21.0`) between two sRGB colors.
#[must_use]
pub fn contrast_ratio(fg: Rgb, bg: Rgb) -> f64 {
    let l1 = fg.relative_luminance();
    let l2 = bg.relative_luminance();
    let (light, dark) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (light + 0.05) / (dark + 0.05)
}

/// Parses `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(...)`, `rgba(...)`, `hsl(...)`, `hsla(...)`,
/// `oklch(...)`, and basic named colors (`black`, `white`).
#[must_use]
pub fn parse_css_color(raw: &str) -> Option<Rgb> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.contains("var(") || trimmed.contains("url(") {
        return None;
    }
    match trimmed.as_str() {
        "white" => {
            return Some(Rgb {
                r: 1.0,
                g: 1.0,
                b: 1.0,
            });
        }
        "black" => {
            return Some(Rgb {
                r: 0.0,
                g: 0.0,
                b: 0.0,
            });
        }
        _ => {}
    }

    if let Some(hex) = trimmed.strip_prefix('#') {
        return parse_hex(hex);
    }
    if let Some(inner) = strip_func(&trimmed, "rgb(").or_else(|| strip_func(&trimmed, "rgba(")) {
        return parse_rgb_fn(inner);
    }
    if let Some(inner) = strip_func(&trimmed, "hsl(").or_else(|| strip_func(&trimmed, "hsla(")) {
        return parse_hsl_fn(inner);
    }
    if let Some(inner) = strip_func(&trimmed, "oklch(") {
        return parse_oklch_fn(inner);
    }
    None
}

/// Automatically pairs foreground and background color tokens in a [`DesignContract`],
/// recursively resolving `var(--...)` references (max depth 8, cycle-safe), and returns
/// WCAG 2.1 contrast results sorted worst-first (capped at 40 pairs).
#[must_use]
pub fn compute_design_contrasts(design: &DesignContract) -> Vec<ContrastCheckResult> {
    let raw_tokens: BTreeMap<&str, &str> = design
        .tokens
        .iter()
        .map(|t| (t.name.as_str(), t.value.as_str()))
        .collect();

    let mut colors: BTreeMap<String, (String, Rgb)> = BTreeMap::new();
    for token in &design.tokens {
        if let Some((resolved_css, rgb)) = resolve_css_color(&token.value, &raw_tokens) {
            colors
                .entry(token.name.clone())
                .or_insert((resolved_css, rgb));
        }
    }
    if colors.is_empty() {
        return Vec::new();
    }

    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut results: Vec<ContrastCheckResult> = Vec::new();

    let mut push_pair = |fg_name: &str, bg_name: &str| {
        if fg_name == bg_name {
            return;
        }
        let Some((fg_val, fg_rgb)) = colors.get(fg_name) else {
            return;
        };
        let Some((bg_val, bg_rgb)) = colors.get(bg_name) else {
            return;
        };
        if seen.insert((fg_name.to_owned(), bg_name.to_owned())) {
            results.push(build_result(
                fg_name, bg_name, fg_val, bg_val, *fg_rgb, *bg_rgb,
            ));
        }
    };

    let names: Vec<String> = colors.keys().cloned().collect();

    // 1. `--<prefix>-foreground` / `--<prefix>` pairs (shadcn / Tailwind convention).
    for name in &names {
        if let Some(prefix) = name.strip_suffix("-foreground") {
            let bg_name = if prefix == "-" || prefix.is_empty() {
                "--background"
            } else {
                prefix
            };
            push_pair(name, bg_name);
        }
    }

    // 2. `--<prefix>-fg` / `--<prefix>-bg` (and `--<prefix>-pale-fg` / `--<prefix>-pale`).
    // 3. `--<prefix>-text` / `--<prefix>-bg` | `--<prefix>-tint` | `--<prefix>-surface`.
    // 4. `--<prefix>-dark` / `--<prefix>-pale` | `--<prefix>-tint`.
    for name in &names {
        for (fg_suffix, bg_suffixes) in [
            ("-fg", ["-bg"].as_slice()),
            ("-text", ["-bg", "-tint", "-surface"].as_slice()),
            ("-dark", ["-pale", "-tint"].as_slice()),
        ] {
            if let Some(prefix) = name.strip_suffix(fg_suffix) {
                for bg_suffix in bg_suffixes {
                    push_pair(name, &format!("{prefix}{bg_suffix}"));
                }
                if fg_suffix == "-fg" && (prefix.ends_with("-pale") || prefix.ends_with("-tint")) {
                    push_pair(name, prefix);
                }
            }
        }
    }

    // 5. Semantic `--text*`, `--ink*`, `--fg*` tokens evaluated against primary background.
    let primary_bg_candidates = [
        "--background",
        "--bg",
        "--surface-0",
        "--surface-s0",
        "--paper",
        "--white",
        "--bg-primary",
    ];
    if let Some(bg_name) = primary_bg_candidates
        .iter()
        .copied()
        .find(|k| colors.contains_key(*k))
    {
        for name in &names {
            if name != bg_name
                && (name.starts_with("--text")
                    || name.starts_with("--ink")
                    || name.starts_with("--fg"))
            {
                push_pair(name, bg_name);
            }
        }
    }

    results.sort_by(|a, b| {
        a.ratio_x100
            .cmp(&b.ratio_x100)
            .then_with(|| a.fg_token.cmp(&b.fg_token))
            .then_with(|| a.bg_token.cmp(&b.bg_token))
    });
    results.truncate(MAX_CONTRAST_PAIRS);
    results
}

/// Resolves a CSS color expression, recursively expanding `var(--foo)` and `var(--foo, fallback)`
/// against `tokens` up to `MAX_VAR_DEPTH` levels with cycle detection.
/// Returns the concrete resolved CSS color value (never containing `var(`) and parsed [`Rgb`].
#[must_use]
pub fn resolve_css_color(raw: &str, tokens: &BTreeMap<&str, &str>) -> Option<(String, Rgb)> {
    let mut visiting = BTreeSet::new();
    resolve_css_color_inner(raw, tokens, MAX_VAR_DEPTH, &mut visiting)
}

fn resolve_css_color_inner(
    raw: &str,
    tokens: &BTreeMap<&str, &str>,
    remaining_depth: usize,
    visiting: &mut BTreeSet<String>,
) -> Option<(String, Rgb)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(inner) = strip_func_case_insensitive(trimmed, "var(") {
        if remaining_depth == 0 {
            return None;
        }
        let (var_name, fallback) = split_var_args(inner);
        let var_name = var_name.trim();
        if var_name.starts_with("--") && visiting.insert(var_name.to_owned()) {
            let resolved = tokens.get(var_name).and_then(|target| {
                resolve_css_color_inner(target, tokens, remaining_depth - 1, visiting)
            });
            visiting.remove(var_name);
            if resolved.is_some() {
                return resolved;
            }
        }
        return fallback
            .and_then(|fb| resolve_css_color_inner(fb, tokens, remaining_depth - 1, visiting));
    }

    let rgb = parse_css_color(trimmed)?;
    let concrete = normalize_concrete_css(trimmed, rgb);
    Some((concrete, rgb))
}

fn strip_func_case_insensitive<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let trimmed = s.trim();
    if trimmed.len() <= prefix.len() || !trimmed.ends_with(')') {
        return None;
    }
    let head = trimmed.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&trimmed[prefix.len()..trimmed.len() - 1])
    } else {
        None
    }
}

fn split_var_args(inner: &str) -> (&str, Option<&str>) {
    let mut depth = 0usize;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                return (&inner[..idx], Some(inner[idx + 1..].trim()));
            }
            _ => {}
        }
    }
    (inner, None)
}

fn normalize_concrete_css(trimmed: &str, rgb: Rgb) -> String {
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with('#') || lower.starts_with("rgb(") || lower.starts_with("rgba(") {
        lower
    } else {
        rgb_to_hex(rgb)
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rgb_to_hex(rgb: Rgb) -> String {
    let r = (rgb.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn build_result(
    fg_token: &str,
    bg_token: &str,
    fg_value: &str,
    bg_value: &str,
    fg_rgb: Rgb,
    bg_rgb: Rgb,
) -> ContrastCheckResult {
    let ratio = contrast_ratio(fg_rgb, bg_rgb);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ratio_x100 = (ratio * 100.0).round().max(0.0) as u32;
    ContrastCheckResult {
        fg_token: fg_token.to_owned(),
        bg_token: bg_token.to_owned(),
        fg_value: fg_value.to_owned(),
        bg_value: bg_value.to_owned(),
        ratio_x100,
        aa_normal: ratio >= 4.5,
        aa_large: ratio >= 3.0,
        aaa_normal: ratio >= 7.0,
    }
}

fn strip_func<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.strip_prefix(prefix)?.strip_suffix(')')
}

fn parse_hex(hex: &str) -> Option<Rgb> {
    let bytes = hex.as_bytes();
    match bytes.len() {
        3 | 4 => {
            let r = hex_digit(bytes[0])? * 17;
            let g = hex_digit(bytes[1])? * 17;
            let b = hex_digit(bytes[2])? * 17;
            Some(Rgb {
                r: f64::from(r) / 255.0,
                g: f64::from(g) / 255.0,
                b: f64::from(b) / 255.0,
            })
        }
        6 | 8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Rgb {
                r: f64::from(r) / 255.0,
                g: f64::from(g) / 255.0,
                b: f64::from(b) / 255.0,
            })
        }
        _ => None,
    }
}

const fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

fn split_color_args(inner: &str) -> Vec<&str> {
    let without_alpha = inner.split('/').next().unwrap_or(inner);
    without_alpha
        .split([',', ' ', '\t'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_rgb_fn(inner: &str) -> Option<Rgb> {
    let parts = split_color_args(inner);
    if parts.len() < 3 {
        return None;
    }
    let parse_chan = |s: &str| -> Option<f64> {
        if let Some(pct) = s.strip_suffix('%') {
            Some((pct.parse::<f64>().ok()? / 100.0).clamp(0.0, 1.0))
        } else {
            Some((s.parse::<f64>().ok()? / 255.0).clamp(0.0, 1.0))
        }
    };
    Some(Rgb {
        r: parse_chan(parts[0])?,
        g: parse_chan(parts[1])?,
        b: parse_chan(parts[2])?,
    })
}

fn parse_angle_deg(s: &str) -> Option<f64> {
    if let Some(v) = s.strip_suffix("deg") {
        v.parse::<f64>().ok()
    } else if let Some(v) = s.strip_suffix("rad") {
        Some(v.parse::<f64>().ok()?.to_degrees())
    } else if let Some(v) = s.strip_suffix("turn") {
        Some(v.parse::<f64>().ok()? * 360.0)
    } else if let Some(v) = s.strip_suffix("grad") {
        Some(v.parse::<f64>().ok()? * 0.9)
    } else {
        s.parse::<f64>().ok()
    }
}

#[allow(clippy::many_single_char_names)]
fn parse_hsl_fn(inner: &str) -> Option<Rgb> {
    let parts = split_color_args(inner);
    if parts.len() < 3 {
        return None;
    }
    let h = parse_angle_deg(parts[0])?.rem_euclid(360.0);
    let s = (parts[1].strip_suffix('%')?.parse::<f64>().ok()? / 100.0).clamp(0.0, 1.0);
    let l = (parts[2].strip_suffix('%')?.parse::<f64>().ok()? / 100.0).clamp(0.0, 1.0);

    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r1, g1, b1) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Some(Rgb {
        r: (r1 + m).clamp(0.0, 1.0),
        g: (g1 + m).clamp(0.0, 1.0),
        b: (b1 + m).clamp(0.0, 1.0),
    })
}

fn parse_oklch_fn(inner: &str) -> Option<Rgb> {
    let parts = split_color_args(inner);
    if parts.len() < 3 {
        return None;
    }
    let l = if let Some(pct) = parts[0].strip_suffix('%') {
        pct.parse::<f64>().ok()? / 100.0
    } else {
        parts[0].parse::<f64>().ok()?
    };
    let c = parts[1].parse::<f64>().ok()?;
    let h_rad = parse_angle_deg(parts[2])?.to_radians();

    let a = c * h_rad.cos();
    let b = c * h_rad.sin();

    // OKLab -> LMS -> linear sRGB (Bjorn Ottosson reference matrix).
    let l_ = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m_ = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s_ = (l - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);

    let r_lin = 4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_;
    let g_lin = -1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_;
    let b_lin = -0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701_0 * s_;

    let encode = |v: f64| -> f64 {
        let clamped = v.clamp(0.0, 1.0);
        if clamped <= 0.003_130_8 {
            12.92 * clamped
        } else {
            1.055 * clamped.powf(1.0 / 2.4) - 0.055
        }
    };
    Some(Rgb {
        r: encode(r_lin),
        g: encode(g_lin),
        b: encode(b_lin),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use routeloom_model::{DesignToken, DesignTokenCategory, RevHash};

    #[test]
    fn black_white_contrast_is_21() {
        let black = parse_css_color("#000").expect("black");
        let white = parse_css_color("#ffffff").expect("white");
        let ratio = contrast_ratio(black, white);
        assert!((ratio - 21.0).abs() < 0.01);
    }

    #[test]
    fn parses_rgb_hsl_and_oklch() {
        assert!(parse_css_color("rgb(255, 255, 255)").is_some());
        assert!(parse_css_color("rgba(15 23 42 / 0.9)").is_some());
        let hsl_black = parse_css_color("hsl(0 0% 0%)").expect("hsl black");
        let hsl_white = parse_css_color("hsl(0, 0%, 100%)").expect("hsl white");
        assert!((contrast_ratio(hsl_black, hsl_white) - 21.0).abs() < 0.01);

        let oklch_white = parse_css_color("oklch(1 0 0)").expect("oklch white");
        let oklch_black = parse_css_color("oklch(0 0 0)").expect("oklch black");
        assert!(contrast_ratio(oklch_white, oklch_black) > 20.0);
    }

    #[test]
    fn detects_low_contrast_token_pairs_worst_first() {
        let tok = |name: &str, value: &str| DesignToken {
            name: name.to_owned(),
            value: value.to_owned(),
            category: DesignTokenCategory::Color,
            source_file: "globals.css".to_owned(),
        };
        let design = DesignContract {
            theme_summary: String::new(),
            source_files: vec!["globals.css".to_owned()],
            canonical_glossary: Vec::new(),
            anti_patterns: Vec::new(),
            updated_at: Utc::now(),
            rev_hash: RevHash::try_from("00000000".to_owned()).expect("hash"),
            tokens: vec![
                tok("--background", "#ffffff"),
                tok("--foreground", "#0f172a"),
                tok("--muted", "#f1f5f9"),
                tok("--muted-foreground", "#cbd5e1"),
                tok("--text-weak", "#d1d5db"),
            ],
            components: Vec::new(),
            approved_registries: Vec::new(),
            expressiveness_by_zone: std::collections::BTreeMap::new(),
            motion_profile: None,
            art_direction: None,
        };

        let checks = compute_design_contrasts(&design);
        assert_eq!(checks.len(), 3);
        assert_eq!(checks[0].fg_token, "--muted-foreground");
        assert!(!checks[0].aa_normal);
        assert_eq!(checks[2].fg_token, "--foreground");
        assert!(checks[2].aaa_normal);
    }

    #[test]
    fn resolves_chained_var_fallbacks_cycles_and_extended_conventions() {
        let tok = |name: &str, value: &str, category: DesignTokenCategory| DesignToken {
            name: name.to_owned(),
            value: value.to_owned(),
            category,
            source_file: "tokens.css".to_owned(),
        };
        let design = DesignContract {
            theme_summary: String::new(),
            source_files: vec!["tokens.css".to_owned()],
            canonical_glossary: Vec::new(),
            anti_patterns: Vec::new(),
            updated_at: Utc::now(),
            rev_hash: RevHash::try_from("00000000".to_owned()).expect("hash"),
            tokens: vec![
                // Chained var across categories: --a -> --b -> #14294a
                tok("--b", "#14294a", DesignTokenCategory::Other),
                tok("--a", "var(--b)", DesignTokenCategory::Other),
                tok(
                    "--action-primary-bg",
                    "var(--a)",
                    DesignTokenCategory::Color,
                ),
                tok(
                    "--action-primary-fg",
                    "var(--missing-white, #ffffff)",
                    DesignTokenCategory::Color,
                ),
                // Dark/pale convention
                tok("--amber-dark", "#8a5a00", DesignTokenCategory::Color),
                tok("--amber-pale", "#fcefd2", DesignTokenCategory::Color),
                // Text/tint convention
                tok("--badge-text", "#1b3563", DesignTokenCategory::Color),
                tok("--badge-tint", "#edf2fa", DesignTokenCategory::Color),
                // Cycle must not loop or panic
                tok("--cycle-a", "var(--cycle-b)", DesignTokenCategory::Color),
                tok("--cycle-b", "var(--cycle-a)", DesignTokenCategory::Color),
                // Fallback after cycle/missing
                tok(
                    "--ink-body",
                    "var(--cycle-a, #14171f)",
                    DesignTokenCategory::Color,
                ),
                tok("--paper", "#ffffff", DesignTokenCategory::Other),
            ],
            components: Vec::new(),
            approved_registries: Vec::new(),
            expressiveness_by_zone: std::collections::BTreeMap::new(),
            motion_profile: None,
            art_direction: None,
        };

        let checks = compute_design_contrasts(&design);
        assert!(checks
            .iter()
            .all(|c| !c.fg_value.contains("var(") && !c.bg_value.contains("var(")));

        let action = checks
            .iter()
            .find(|c| c.fg_token == "--action-primary-fg" && c.bg_token == "--action-primary-bg")
            .expect("expected --action-primary-fg / --action-primary-bg pair");
        assert_eq!(action.fg_value, "#ffffff");
        assert_eq!(action.bg_value, "#14294a");
        assert!(action.aaa_normal);

        let amber = checks
            .iter()
            .find(|c| c.fg_token == "--amber-dark" && c.bg_token == "--amber-pale")
            .expect("expected --amber-dark / --amber-pale pair");
        assert_eq!(amber.fg_value, "#8a5a00");
        assert_eq!(amber.bg_value, "#fcefd2");
        assert!(amber.aa_normal);

        let badge = checks
            .iter()
            .find(|c| c.fg_token == "--badge-text" && c.bg_token == "--badge-tint")
            .expect("expected --badge-text / --badge-tint pair");
        assert!(badge.aaa_normal);

        let ink = checks
            .iter()
            .find(|c| c.fg_token == "--ink-body" && c.bg_token == "--paper")
            .expect("expected --ink-body / --paper pair");
        assert_eq!(ink.fg_value, "#14171f");
        assert_eq!(ink.bg_value, "#ffffff");
    }
}
