//! Pure-Rust WCAG 2.1 contrast calculator for CSS color tokens.

use std::collections::{BTreeMap, BTreeSet};

use routeloom_model::{ContrastCheckResult, DesignContract, DesignTokenCategory};

const MAX_CONTRAST_PAIRS: usize = 40;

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

/// Automatically pairs foreground and background color tokens in a [`DesignContract`]
/// and returns WCAG 2.1 contrast results sorted worst-first (capped at 40 pairs).
#[must_use]
pub fn compute_design_contrasts(design: &DesignContract) -> Vec<ContrastCheckResult> {
    let mut colors: BTreeMap<String, (String, Rgb)> = BTreeMap::new();
    for token in &design.tokens {
        if token.category != DesignTokenCategory::Color {
            continue;
        }
        if let Some(rgb) = parse_css_color(&token.value) {
            colors
                .entry(token.name.clone())
                .or_insert_with(|| (token.value.clone(), rgb));
        }
    }
    if colors.is_empty() {
        return Vec::new();
    }

    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut results: Vec<ContrastCheckResult> = Vec::new();

    // 1. Explicit `--<prefix>-foreground` / `--<prefix>` pairs (shadcn / Tailwind convention).
    for (name, (fg_val, fg_rgb)) in &colors {
        if let Some(prefix) = name.strip_suffix("-foreground") {
            let bg_name = if prefix == "-" || prefix.is_empty() {
                "--background".to_owned()
            } else {
                prefix.to_owned()
            };
            if let Some((bg_val, bg_rgb)) = colors.get(&bg_name) {
                if seen.insert((name.clone(), bg_name.clone())) {
                    results.push(build_result(
                        name, &bg_name, fg_val, bg_val, *fg_rgb, *bg_rgb,
                    ));
                }
            }
        }
    }

    // 2. Semantic `--text-*`, `--ink-*`, `--fg-*` tokens evaluated against primary background.
    let primary_bg_candidates = [
        "--background",
        "--bg",
        "--surface-0",
        "--surface-s0",
        "--bg-primary",
    ];
    let primary_bg = primary_bg_candidates.iter().find_map(|k| {
        colors
            .get(*k)
            .map(|(v, rgb)| ((*k).to_owned(), v.clone(), *rgb))
    });

    if let Some((bg_name, bg_val, bg_rgb)) = primary_bg {
        for (name, (fg_val, fg_rgb)) in &colors {
            if name == &bg_name {
                continue;
            }
            let is_text_token =
                name.starts_with("--text") || name.starts_with("--ink") || name.starts_with("--fg");
            if is_text_token && seen.insert((name.clone(), bg_name.clone())) {
                results.push(build_result(
                    name, &bg_name, fg_val, &bg_val, *fg_rgb, bg_rgb,
                ));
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
    use routeloom_model::{DesignToken, RevHash};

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
}
