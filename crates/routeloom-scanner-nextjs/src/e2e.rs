use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, CallExpression, Expression, ImportDeclaration, RegExpLiteral, StringLiteral,
};
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_span::SourceType;
use routeloom_model::BindingConfidence;
use routeloom_ports::PortError;

use crate::resolver::ConfinedResolver;
use crate::scanner::{match_route_pattern, to_posix_string};
use crate::security::{confine_existing_path, is_denied_path, read_confined_file};

const MAX_STEPS_PER_SCENARIO: usize = 12;
const MAX_GOAL_CHARS: usize = 400;

const E2E_DIRS: &[&str] = &["e2e", "tests/e2e", "test/e2e", "playwright", "cypress/e2e"];
const SCRIPT_EXTS: &[&str] = &["ts", "tsx", "js", "mjs"];

/// Single ordered navigation step extracted statically from a Playwright E2E spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredScenarioStep {
    pub target_route: String,
    pub action: String,
    pub expected_outcome: String,
}

/// Usage Scenario discovered statically from an E2E spec file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredScenario {
    pub code: String,
    pub title: String,
    pub goal: String,
    pub source_file: String,
    pub steps: Vec<DiscoveredScenarioStep>,
}

/// Read-only static scanner discovering Playwright/E2E specs and mapping visited routes
/// (including 1-hop local helper modules) to known Next.js route patterns.
pub fn scan_e2e_scenarios(
    repo_root: &Path,
    known_routes: &BTreeSet<String>,
    exclude: &[String],
    max_file_bytes: u64,
) -> Result<Vec<DiscoveredScenario>, PortError> {
    let canonical_root =
        fs::canonicalize(repo_root).map_err(|_| PortError::InvalidRoot(repo_root.to_path_buf()))?;
    if !canonical_root.is_dir() {
        return Err(PortError::InvalidRoot(canonical_root));
    }
    if known_routes.is_empty() {
        return Ok(Vec::new());
    }

    let dirs = collect_e2e_dirs(&canonical_root, exclude);
    let mut spec_files = BTreeSet::new();
    for dir in dirs {
        collect_spec_files(&canonical_root, &dir, &mut spec_files);
    }

    let mut scenarios = Vec::new();
    for spec_path in spec_files {
        let Ok((confined, source)) =
            read_confined_file(&canonical_root, &spec_path, max_file_bytes)
        else {
            continue;
        };
        let rel = to_posix_string(confined.strip_prefix(&canonical_root).unwrap_or(&confined));
        let Some(mut scenario) = analyze_spec(
            &canonical_root,
            &confined,
            &source,
            &rel,
            known_routes,
            max_file_bytes,
        ) else {
            continue;
        };
        let idx = scenarios.len() + 1;
        scenario.code = format!("E2E-{idx:03}");
        scenarios.push(scenario);
    }

    Ok(scenarios)
}

fn collect_e2e_dirs(canonical_root: &Path, exclude: &[String]) -> Vec<PathBuf> {
    let mut dirs = BTreeSet::new();
    for rel in E2E_DIRS {
        let p = canonical_root.join(rel);
        if p.is_dir() {
            if let Ok(confined) = confine_existing_path(canonical_root, &p) {
                dirs.insert(confined);
            }
        }
    }

    let apps_dir = canonical_root.join("apps");
    if apps_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&apps_dir) {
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
                for sub in ["e2e", "tests/e2e", "test/e2e"] {
                    let target = child.join(sub);
                    if target.is_dir() {
                        if let Ok(confined) = confine_existing_path(canonical_root, &target) {
                            dirs.insert(confined);
                        }
                    }
                }
            }
        }
    }

    dirs.into_iter().collect()
}

fn collect_spec_files(canonical_root: &Path, dir: &Path, out: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('_') || name.starts_with('.') {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !SCRIPT_EXTS.iter().any(|e| ext.eq_ignore_ascii_case(e)) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if !lower.contains(".spec.") && !lower.contains(".e2e.") {
            continue;
        }
        let rel = path.strip_prefix(canonical_root).unwrap_or(&path);
        if is_denied_path(rel) {
            continue;
        }
        if let Ok(confined) = confine_existing_path(canonical_root, &path) {
            out.insert(confined);
        }
    }
}

fn analyze_spec(
    canonical_root: &Path,
    spec_path: &Path,
    source: &str,
    rel_path: &str,
    known_routes: &BTreeSet<String>,
    max_file_bytes: u64,
) -> Option<DiscoveredScenario> {
    let parsed = extract_ast_info(spec_path, source);
    let mut raw_steps = parsed.raw_steps;

    let app_dir = spec_path.parent().unwrap_or(canonical_root);
    let resolver = ConfinedResolver::for_app_root(canonical_root.to_path_buf(), app_dir);
    let mut visited = BTreeSet::new();
    visited.insert(spec_path.to_path_buf());

    for imp in &parsed.local_imports {
        let Some(helper_path) = resolver.resolve_local(spec_path, imp) else {
            continue;
        };
        if !visited.insert(helper_path.clone()) {
            continue;
        }
        if let Ok((confined, helper_src)) =
            read_confined_file(canonical_root, &helper_path, max_file_bytes)
        {
            let helper_info = extract_ast_info(&confined, &helper_src);
            raw_steps.extend(helper_info.raw_steps);
        }
    }

    let steps = resolve_and_dedup_steps(raw_steps, known_routes);
    if steps.is_empty() {
        return None;
    }

    let stem = spec_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("scenario");
    let is_mobile = rel_path.to_ascii_lowercase().contains(".mobile.");
    let mut title = parsed
        .describe_title
        .or_else(|| parsed.test_titles.first().cloned())
        .unwrap_or_else(|| humanize_spec_stem(stem));
    if is_mobile && !title.to_ascii_lowercase().contains("mobile") {
        title.push_str(" (mobile)");
    }

    let goal_raw = extract_leading_jsdoc(source).unwrap_or_else(|| {
        parsed
            .test_titles
            .iter()
            .take(4)
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ")
    });
    let goal = truncate_cleanly(goal_raw.trim(), MAX_GOAL_CHARS);

    Some(DiscoveredScenario {
        code: String::new(),
        title,
        goal,
        source_file: rel_path.to_owned(),
        steps,
    })
}

fn resolve_and_dedup_steps(
    raw_steps: Vec<(String, String)>,
    known_routes: &BTreeSet<String>,
) -> Vec<DiscoveredScenarioStep> {
    let mut steps: Vec<DiscoveredScenarioStep> = Vec::new();
    for (raw_route, action) in raw_steps {
        let Some(clean) = normalize_route_candidate(&raw_route) else {
            continue;
        };
        let (mapped, _) = match_route_pattern(&clean, known_routes, BindingConfidence::Heuristic);
        if !known_routes.contains(&mapped) {
            continue;
        }
        if steps.last().is_some_and(|last| last.target_route == mapped) {
            continue;
        }
        let step_action = if action.trim().is_empty() {
            format!("Visiter {mapped}")
        } else {
            truncate_cleanly(action.trim(), 160)
        };
        steps.push(DiscoveredScenarioStep {
            expected_outcome: format!("Écran `{mapped}` accessible et cohérent"),
            target_route: mapped,
            action: step_action,
        });
        if steps.len() >= MAX_STEPS_PER_SCENARIO {
            break;
        }
    }
    steps
}

fn normalize_route_candidate(raw: &str) -> Option<String> {
    let mut s = raw.trim().replace("**", "").replace('\\', "");
    if let Some(idx) = s.find(['?', '#']) {
        s.truncate(idx);
    }
    if let Some(pos) = s.find("://") {
        let after = &s[pos + 3..];
        let slash = after.find('/')?;
        s = after[slash..].to_owned();
    }
    let s = s.trim();
    if !s.starts_with('/') {
        return None;
    }
    let trimmed = if s.len() > 1 {
        s.trim_end_matches('/')
    } else {
        s
    };
    if trimmed.contains("/api/") || trimmed.starts_with("/_next/") || trimmed.contains('.') {
        return None;
    }
    Some(trimmed.to_owned())
}

struct AstSpecInfo {
    describe_title: Option<String>,
    test_titles: Vec<String>,
    raw_steps: Vec<(String, String)>,
    local_imports: Vec<String>,
}

struct SpecVisitor {
    describe_title: Option<String>,
    test_titles: Vec<String>,
    current_test_title: Option<String>,
    raw_steps: Vec<(String, String)>,
    local_imports: Vec<String>,
}

impl<'a> Visit<'a> for SpecVisitor {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        if let Some(spec) = it.source.value.as_str() {
            if spec.starts_with("./") || spec.starts_with("../") {
                self.local_imports.push(spec.to_owned());
            }
        }
    }

    fn visit_call_expression(&mut self, expr: &CallExpression<'a>) {
        let mut entered_test = false;
        let prev_title = self.current_test_title.clone();

        if let Some(method_name) = callee_method_name(&expr.callee) {
            if method_name == "describe" {
                if self.describe_title.is_none() {
                    if let Some(label) = first_string_arg(&expr.arguments) {
                        self.describe_title = Some(label);
                    }
                }
            } else if matches!(method_name, "goto" | "waitForURL" | "toHaveURL") {
                if let Some(route) = first_route_arg(&expr.arguments) {
                    let action = self.current_test_title.clone().unwrap_or_default();
                    self.raw_steps.push((route, action));
                }
            } else if !is_ignored_helper_method(method_name) {
                if let Some(route) = helper_route_arg(&expr.arguments) {
                    let action = self.current_test_title.clone().unwrap_or_default();
                    self.raw_steps.push((route, action));
                }
            }
        } else if is_identifier_callee(&expr.callee, "test") {
            if let Some(label) = first_string_arg(&expr.arguments) {
                self.test_titles.push(label.clone());
                self.current_test_title = Some(label);
                entered_test = true;
            }
        } else if let Expression::Identifier(id) = &expr.callee {
            let fn_name = id.name.as_str();
            if !is_ignored_helper_fn(fn_name) {
                if let Some(route) = helper_route_arg(&expr.arguments) {
                    let action = self.current_test_title.clone().unwrap_or_default();
                    self.raw_steps.push((route, action));
                }
            }
        }

        oxc_ast_visit::walk::walk_call_expression(self, expr);

        if entered_test {
            self.current_test_title = prev_title;
        }
    }
}

fn extract_ast_info(path: &Path, source: &str) -> AstSpecInfo {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let parsed = Parser::new(&allocator, source, source_type).parse();
    let mut visitor = SpecVisitor {
        describe_title: None,
        test_titles: Vec::new(),
        current_test_title: None,
        raw_steps: Vec::new(),
        local_imports: Vec::new(),
    };
    visitor.visit_program(&parsed.program);
    AstSpecInfo {
        describe_title: visitor.describe_title,
        test_titles: visitor.test_titles,
        raw_steps: visitor.raw_steps,
        local_imports: visitor.local_imports,
    }
}

fn is_identifier_callee(callee: &Expression<'_>, name: &str) -> bool {
    matches!(callee, Expression::Identifier(id) if id.name.as_str() == name)
}

fn callee_method_name<'a>(callee: &'a Expression<'a>) -> Option<&'a str> {
    match callee {
        Expression::StaticMemberExpression(member) => Some(member.property.name.as_str()),
        _ => None,
    }
}

fn first_string_arg(args: &[Argument<'_>]) -> Option<String> {
    match args.first()? {
        Argument::StringLiteral(s) => Some(string_literal_value(s)),
        _ => None,
    }
}

fn is_ignored_helper_fn(name: &str) -> bool {
    matches!(
        name,
        "describe"
            | "test"
            | "it"
            | "expect"
            | "fetch"
            | "require"
            | "import"
            | "console"
            | "Promise"
            | "Array"
            | "Object"
            | "JSON"
            | "setTimeout"
            | "setInterval"
            | "RegExp"
            | "URL"
    )
}

fn is_ignored_helper_method(name: &str) -> bool {
    name.starts_with("getBy")
        || matches!(
            name,
            "describe"
                | "test"
                | "skip"
                | "only"
                | "fixme"
                | "slow"
                | "use"
                | "step"
                | "locator"
                | "frameLocator"
                | "filter"
                | "expect"
                | "toBe"
                | "toEqual"
                | "toContain"
                | "toMatch"
                | "toBeVisible"
                | "toHaveText"
                | "toContainText"
                | "toHaveAttribute"
                | "toHaveClass"
                | "fill"
                | "click"
                | "press"
                | "type"
                | "selectOption"
                | "setInputFiles"
                | "route"
                | "unroute"
                | "fetch"
                | "request"
                | "get"
                | "post"
                | "put"
                | "patch"
                | "delete"
                | "log"
                | "warn"
                | "error"
                | "info"
                | "debug"
                | "join"
                | "resolve"
                | "startsWith"
                | "endsWith"
                | "includes"
                | "split"
                | "replace"
                | "match"
                | "push"
                | "map"
                | "forEach"
                | "some"
                | "every"
                | "find"
        )
}

fn route_from_single_arg(arg: &Argument<'_>) -> Option<String> {
    match arg {
        Argument::StringLiteral(s) => Some(string_literal_value(s)),
        Argument::RegExpLiteral(re) => Some(regexp_route_hint(re)),
        Argument::TemplateLiteral(tpl) => {
            if tpl.expressions.is_empty() {
                tpl.quasis.first().map(|q| q.value.raw.to_string())
            } else {
                let mut out = String::new();
                for (idx, quasi) in tpl.quasis.iter().enumerate() {
                    let raw = quasi.value.raw.as_str();
                    if idx == 0 && raw.is_empty() {
                        // Leading `${baseUrl}/path` — skip the dynamic origin placeholder.
                        continue;
                    }
                    if idx > 0 {
                        let next_starts_with_slash = raw.starts_with('/');
                        if idx == 1 && tpl.quasis[0].value.raw.is_empty() && next_starts_with_slash
                        {
                            // Already skipped leading origin placeholder.
                        } else {
                            out.push_str("[param]");
                        }
                    }
                    out.push_str(raw);
                }
                (!out.is_empty()).then_some(out)
            }
        }
        _ => None,
    }
}

fn first_route_arg(args: &[Argument<'_>]) -> Option<String> {
    route_from_single_arg(args.first()?)
}

fn helper_route_arg(args: &[Argument<'_>]) -> Option<String> {
    for arg in args.iter().take(2) {
        if let Some(candidate) = route_from_single_arg(arg) {
            if let Some(norm) = normalize_route_candidate(&candidate) {
                if norm.starts_with('/') && norm.len() > 1 {
                    return Some(norm);
                }
            }
        }
    }
    None
}

fn string_literal_value(s: &StringLiteral<'_>) -> String {
    s.value.as_str().unwrap_or("").to_owned()
}

fn regexp_route_hint(re: &RegExpLiteral<'_>) -> String {
    re.regex.pattern.text.to_string()
}

fn extract_leading_jsdoc(source: &str) -> Option<String> {
    let start = source.find("/**")?;
    if start > 400 {
        return None;
    }
    let end = source[start + 3..].find("*/")?;
    let body = &source[start + 3..start + 3 + end];
    let lines: Vec<&str> = body
        .lines()
        .map(|l| l.trim().trim_start_matches('*').trim())
        .filter(|l| !l.is_empty())
        .take(3)
        .collect();
    if lines.is_empty() {
        None
    } else {
        Some(lines.join(" "))
    }
}

fn humanize_spec_stem(stem: &str) -> String {
    let cleaned = stem
        .replace(".spec", "")
        .replace(".e2e", "")
        .replace(".mobile", "");
    let words: Vec<String> = cleaned
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .enumerate()
        .map(|(i, w)| {
            if i == 0 {
                let mut chars = w.chars();
                chars.next().map_or_else(String::new, |c| {
                    c.to_uppercase().collect::<String>() + chars.as_str()
                })
            } else {
                w.to_owned()
            }
        })
        .collect();
    if words.is_empty() {
        stem.to_owned()
    } else {
        words.join(" ")
    }
}

fn truncate_cleanly(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_owned();
    }
    let prefix: String = input.chars().take(max_chars).collect();
    let cut = prefix
        .rfind(' ')
        .filter(|&i| i >= prefix.len() / 2)
        .unwrap_or(prefix.len());
    format!("{}…", prefix[..cut].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn extracts_ordered_routes_with_1hop_helper_and_dynamic_matching() {
        let dir = tempdir().unwrap();
        let e2e = dir.path().join("tests/e2e");
        fs::create_dir_all(&e2e).unwrap();

        fs::write(
            e2e.join("_helpers.ts"),
            "export async function openItem(page: any) { await page.goto('/items/42'); }",
        )
        .unwrap();
        fs::write(
            e2e.join("checkout.spec.ts"),
            r"
            import { test, expect } from '@playwright/test';
            import { openItem } from './_helpers';

            /** Checkout user journey across list and item detail. */
            test.describe('Checkout flow', () => {
              test('opens login then dashboard', async ({ page }) => {
                await page.goto('/login');
                await page.goto('/login');
                await page.waitForURL('**/dashboard');
                await openItem(page);
              });
            });
            ",
        )
        .unwrap();
        fs::write(
            e2e.join("no-routes.spec.ts"),
            "test('unit check', () => { expect(1).toBe(1); });",
        )
        .unwrap();

        let known: BTreeSet<String> = ["/login", "/dashboard", "/items/[id]"]
            .into_iter()
            .map(str::to_owned)
            .collect();

        let scenarios = scan_e2e_scenarios(dir.path(), &known, &[], 512 * 1024).unwrap();
        assert_eq!(scenarios.len(), 1);
        let sc = &scenarios[0];
        assert_eq!(sc.code, "E2E-001");
        assert_eq!(sc.title, "Checkout flow");
        assert!(sc.goal.contains("Checkout user journey"));
        let routes: Vec<&str> = sc.steps.iter().map(|s| s.target_route.as_str()).collect();
        assert_eq!(routes, vec!["/login", "/dashboard", "/items/[id]"]);
    }

    #[test]
    fn extracts_dynamic_template_literals_and_helper_calls() {
        let dir = tempdir().unwrap();
        let e2e = dir.path().join("tests/e2e");
        fs::create_dir_all(&e2e).unwrap();

        fs::write(
            e2e.join("dynamic.spec.ts"),
            r"
            import { test } from '@playwright/test';
            const loginAndOpen = async (page: any, path: string) => { await page.goto(path); };

            test('visits dynamic edit route and helper route', async ({ page }) => {
              const itemId = '42';
              const baseUrl = 'http://127.0.0.1:3000';
              await page.goto(`/items/${itemId}/edit`);
              await page.goto(`${baseUrl}/dashboard`);
              await loginAndOpen(page, '/settings');
            });
            ",
        )
        .unwrap();

        let known: BTreeSet<String> = ["/items/[id]/edit", "/dashboard", "/settings"]
            .into_iter()
            .map(str::to_owned)
            .collect();

        let scenarios = scan_e2e_scenarios(dir.path(), &known, &[], 512 * 1024).unwrap();
        assert_eq!(scenarios.len(), 1);
        let routes: Vec<&str> = scenarios[0]
            .steps
            .iter()
            .map(|s| s.target_route.as_str())
            .collect();
        assert_eq!(routes, vec!["/items/[id]/edit", "/dashboard", "/settings"]);
    }
}
