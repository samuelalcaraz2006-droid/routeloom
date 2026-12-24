//! Deterministic design-glossary and banned-UI-term rule parsing and matching.

use std::collections::{BTreeMap, BTreeSet};

use routeloom_model::DesignContract;

const ARROW_DELIMITERS: &[&str] = &["->", "=>", "→"];

const LEFT_TERM_PREFIXES: &[&str] = &[
    "ne pas dire",
    "ne pas afficher",
    "éviter",
    "eviter",
    "jargon",
    "terme banni",
    "banni",
    "interdit",
    "avoid",
    "banned",
    "forbidden",
    "pas",
    "non",
];

const ANTI_PATTERN_PREFIXES: &[&str] = &[
    "terme banni:",
    "ne pas afficher:",
    "avoid term:",
    "forbidden:",
    "interdit:",
    "banni:",
    "jargon:",
    "éviter:",
    "eviter:",
    "banned:",
];

const PAREN_BANNED_PREFIXES: &[&str] = &["ne pas dire", "éviter", "eviter", "pas", "non"];

const MAX_SAMPLE_CHARS: usize = 80;

/// Single banned UI term rule extracted from [`DesignContract`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GlossaryRule {
    pub banned: String,
    pub replacement: Option<String>,
    pub raw_rule: String,
}

/// Aggregated violation of a [`GlossaryRule`] detected across visible UI texts of a surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlossaryViolation {
    pub banned: String,
    pub replacement: Option<String>,
    pub sample: String,
    pub count: usize,
}

/// Parses explicit banned-term rules from `DesignContract.canonical_glossary` and
/// `DesignContract.anti_patterns`.
///
/// Prose design rules without explicit prefixes/arrows (e.g. `"Carrousel auto"`) are ignored to
/// avoid false positives.
#[must_use]
pub fn parse_design_glossary_rules(contract: &DesignContract) -> Vec<GlossaryRule> {
    let mut by_key: BTreeMap<String, GlossaryRule> = BTreeMap::new();

    for entry in &contract.canonical_glossary {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((left, right)) = split_first_arrow(trimmed) {
            let replacement = clean_term(right);
            let replacement_opt = if replacement.is_empty() {
                None
            } else {
                Some(replacement)
            };
            for part in split_term_list(left) {
                let banned = strip_leading_prefix(part, LEFT_TERM_PREFIXES);
                let banned = clean_term(banned);
                insert_rule(&mut by_key, banned, replacement_opt.clone(), trimmed);
            }
            continue;
        }

        if let Some((canonical, banned_list)) = parse_parenthesized_avoid(trimmed) {
            let replacement_opt = if canonical.is_empty() {
                None
            } else {
                Some(canonical)
            };
            for raw_banned in banned_list {
                let banned = clean_term(&raw_banned);
                insert_rule(&mut by_key, banned, replacement_opt.clone(), trimmed);
            }
        }
    }

    for entry in &contract.anti_patterns {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        let Some(prefix) = ANTI_PATTERN_PREFIXES
            .iter()
            .find(|p| lower.starts_with(**p))
        else {
            continue;
        };
        let Some(rest) = strip_prefix_chars(trimmed, prefix.chars().count()) else {
            continue;
        };
        for part in split_term_list(rest) {
            let banned = clean_term(part);
            insert_rule(&mut by_key, banned, None, trimmed);
        }
    }

    let mut rules: Vec<GlossaryRule> = by_key.into_values().collect();
    rules.sort_by(|a, b| {
        a.banned
            .to_lowercase()
            .cmp(&b.banned.to_lowercase())
            .then_with(|| a.banned.cmp(&b.banned))
    });
    rules
}

/// Finds case-insensitive, Unicode word-boundary matches of `rules` in `ui_texts`.
#[must_use]
pub fn find_glossary_violations(
    ui_texts: &[String],
    rules: &[GlossaryRule],
) -> Vec<GlossaryViolation> {
    if ui_texts.is_empty() || rules.is_empty() {
        return Vec::new();
    }

    let lowered_texts: Vec<(&str, String)> = ui_texts
        .iter()
        .map(|t| (t.as_str(), t.to_lowercase()))
        .collect();

    let mut violations = Vec::new();
    for rule in rules {
        let needle = rule.banned.to_lowercase();
        if needle.chars().count() < 2 {
            continue;
        }

        let mut count = 0_usize;
        let mut first_sample: Option<String> = None;

        for (original, hay) in &lowered_texts {
            let hits = count_word_boundary_matches(hay, &needle);
            if hits > 0 {
                count += hits;
                if first_sample.is_none() {
                    first_sample = Some(truncate_utf8(original, MAX_SAMPLE_CHARS));
                }
            }
        }

        if count > 0 {
            violations.push(GlossaryViolation {
                banned: rule.banned.clone(),
                replacement: rule.replacement.clone(),
                sample: first_sample.unwrap_or_default(),
                count,
            });
        }
    }

    violations.sort_by(|a, b| {
        a.banned
            .to_lowercase()
            .cmp(&b.banned.to_lowercase())
            .then_with(|| a.banned.cmp(&b.banned))
    });
    violations
}

fn insert_rule(
    by_key: &mut BTreeMap<String, GlossaryRule>,
    banned: String,
    replacement: Option<String>,
    raw_rule: &str,
) {
    if banned.chars().count() < 2 {
        return;
    }
    let key = banned.to_lowercase();
    match by_key.get_mut(&key) {
        Some(existing) => {
            if existing.replacement.is_none() && replacement.is_some() {
                existing.replacement = replacement;
            }
        }
        None => {
            by_key.insert(
                key,
                GlossaryRule {
                    banned,
                    replacement,
                    raw_rule: raw_rule.to_owned(),
                },
            );
        }
    }
}

fn split_first_arrow(input: &str) -> Option<(&str, &str)> {
    let mut best: Option<(usize, usize)> = None;
    for delim in ARROW_DELIMITERS {
        if let Some(pos) = input.find(delim) {
            if best.is_none_or(|(best_pos, _)| pos < best_pos) {
                best = Some((pos, delim.len()));
            }
        }
    }
    let (pos, len) = best?;
    Some((input[..pos].trim(), input[pos + len..].trim()))
}

fn parse_parenthesized_avoid(input: &str) -> Option<(String, Vec<String>)> {
    let open = input.find('(')?;
    let close_rel = input[open + 1..].find(')')?;
    let inside = input[open + 1..open + 1 + close_rel].trim();
    let inside_lower = inside.to_lowercase();
    let matched_prefix = PAREN_BANNED_PREFIXES
        .iter()
        .find(|p| inside_lower.starts_with(**p))?;
    let after = strip_prefix_chars(inside, matched_prefix.chars().count())?;
    if let Some(first_ch) = after.chars().next() {
        if first_ch.is_alphanumeric() {
            return None;
        }
    }
    let after = after.trim_start_matches([':', ' ', '\t', '-']);
    let banned_list: Vec<String> = split_term_list(after)
        .into_iter()
        .map(clean_term)
        .filter(|t| t.chars().count() >= 2)
        .collect();
    if banned_list.is_empty() {
        return None;
    }
    let canonical = clean_term(input[..open].trim());
    Some((canonical, banned_list))
}

fn split_term_list(input: &str) -> Vec<&str> {
    input
        .split([',', ';', '|'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

fn strip_leading_prefix<'a>(input: &'a str, prefixes: &[&str]) -> &'a str {
    let mut current = input.trim();
    let lower = current.to_lowercase();
    for prefix in prefixes {
        if lower.starts_with(prefix) {
            if let Some(rest) = strip_prefix_chars(current, prefix.chars().count()) {
                let first_rest = rest.chars().next();
                if first_rest.is_none_or(|c| !c.is_alphanumeric()) {
                    current = rest.trim_start_matches([':', ' ', '\t', '-']);
                    break;
                }
            }
        }
    }
    current
}

fn strip_prefix_chars(input: &str, count: usize) -> Option<&str> {
    let byte_idx = input
        .char_indices()
        .nth(count)
        .map_or(input.len(), |(idx, _)| idx);
    input.get(byte_idx..)
}

fn clean_term(raw: &str) -> String {
    raw.trim()
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | '«' | '»' | '“' | '”'))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn count_word_boundary_matches(hay_lower: &str, needle_lower: &str) -> usize {
    let mut count = 0_usize;
    let mut seen_ends = BTreeSet::new();
    for (idx, _) in hay_lower.match_indices(needle_lower) {
        let end = idx + needle_lower.len();
        if !seen_ends.insert(end) {
            continue;
        }
        let before_ok = hay_lower[..idx]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after_ok = hay_lower[end..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok && after_ok {
            count += 1;
        }
    }
    count
}

fn truncate_utf8(input: &str, max_chars: usize) -> String {
    let mut chars = input.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_contract(canonical_glossary: Vec<&str>, anti_patterns: Vec<&str>) -> DesignContract {
        DesignContract {
            theme_summary: String::new(),
            source_files: Vec::new(),
            canonical_glossary: canonical_glossary.into_iter().map(str::to_owned).collect(),
            anti_patterns: anti_patterns.into_iter().map(str::to_owned).collect(),
            updated_at: Utc::now(),
            rev_hash: "00000000".parse().unwrap(),
            tokens: Vec::new(),
            components: Vec::new(),
            approved_registries: Vec::new(),
            expressiveness_by_zone: BTreeMap::new(),
            motion_profile: None,
            art_direction: None,
        }
    }

    #[test]
    fn parses_arrows_parentheses_and_prefixed_anti_patterns_only() {
        let contract = make_contract(
            vec![
                "tenant -> entreprise",
                "org, organisation => espace",
                "locataire → client",
                "Dossier (éviter: ticket, case)",
                "Ton direct et humain",
                "x -> y",
            ],
            vec![
                "jargon: RLS, multi-tenant",
                "terme banni: `webhook`",
                "Carrousel auto",
                "Ombre portée excessive",
            ],
        );

        let rules = parse_design_glossary_rules(&contract);
        let banned: Vec<&str> = rules.iter().map(|r| r.banned.as_str()).collect();
        assert_eq!(
            banned,
            vec![
                "case",
                "locataire",
                "multi-tenant",
                "org",
                "organisation",
                "RLS",
                "tenant",
                "ticket",
                "webhook",
            ]
        );

        let tenant_rule = rules.iter().find(|r| r.banned == "tenant").unwrap();
        assert_eq!(tenant_rule.replacement.as_deref(), Some("entreprise"));

        let case_rule = rules.iter().find(|r| r.banned == "case").unwrap();
        assert_eq!(case_rule.replacement.as_deref(), Some("Dossier"));

        let rls_rule = rules.iter().find(|r| r.banned == "RLS").unwrap();
        assert_eq!(rls_rule.replacement, None);
    }

    #[test]
    fn matches_case_insensitively_with_unicode_word_boundaries() {
        let contract = make_contract(
            vec!["tenant -> entreprise", "société -> organisation"],
            vec!["jargon: RLS"],
        );
        let rules = parse_design_glossary_rules(&contract);
        let texts = vec![
            "Voir maintenant".to_owned(),
            "Le contenant est vide".to_owned(),
            "Créer un Tenant: nouveau".to_owned(),
            "Un tenant et un autre tenant".to_owned(),
            "Politique RLS active".to_owned(),
            "Fiche SOCIÉTÉ archivée".to_owned(),
        ];

        let violations = find_glossary_violations(&texts, &rules);
        assert_eq!(violations.len(), 3);

        let rls = violations.iter().find(|v| v.banned == "RLS").unwrap();
        assert_eq!(rls.count, 1);
        assert_eq!(rls.sample, "Politique RLS active");

        let societe = violations.iter().find(|v| v.banned == "société").unwrap();
        assert_eq!(societe.count, 1);
        assert_eq!(societe.replacement.as_deref(), Some("organisation"));

        let tenant = violations.iter().find(|v| v.banned == "tenant").unwrap();
        assert_eq!(tenant.count, 3);
        assert_eq!(tenant.replacement.as_deref(), Some("entreprise"));
        assert_eq!(tenant.sample, "Créer un Tenant: nouveau");
    }

    #[test]
    fn returns_empty_for_prose_only_design_contract() {
        let contract = make_contract(
            vec!["Voix professionnelle et claire"],
            vec!["Carrousel auto", "Néons saturés"],
        );
        let rules = parse_design_glossary_rules(&contract);
        assert_eq!(rules, Vec::<GlossaryRule>::new());
        let texts = vec!["Carrousel auto en action".to_owned()];
        assert_eq!(
            find_glossary_violations(&texts, &rules),
            Vec::<GlossaryViolation>::new()
        );
    }
}
