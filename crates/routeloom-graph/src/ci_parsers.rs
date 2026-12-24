//! Native read-only parsers for Playwright JSON and `JUnit` XML test reports,
//! with deterministic correlation onto RouteLoom Surfaces, `DomainObject`s, and Zones.

use std::collections::BTreeSet;
use std::path::Path;

use routeloom_model::{DiagnosticSeverity, ExternalAuditFinding, ExternalAuditFormat};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::external_audit::{correlate_external_findings, deterministic_external_finding_id};
use crate::graph::ProductGraph;

/// Normalized test case extracted from a Playwright JSON or `JUnit` XML report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedTestCase {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// One of `"passed"`, `"failed"`, `"flaky"`, or `"skipped"`.
    pub status: String,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(default)]
    pub route_hints: Vec<String>,
    #[serde(default)]
    pub rule_codes: Vec<String>,
    #[serde(default)]
    pub scenario_codes: Vec<String>,
}

/// Aggregated CI test suite report ready for signal ingestion and graph correlation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedTestSuiteReport {
    pub runner: String,
    pub total_tests: usize,
    pub passed: usize,
    pub failed: usize,
    pub flaky: usize,
    pub skipped: usize,
    pub cases: Vec<ParsedTestCase>,
}

/// Parses a Playwright `--reporter=json` output document.
pub fn parse_playwright_json(raw: &str) -> Result<ParsedTestSuiteReport, String> {
    let doc: Value =
        serde_json::from_str(raw).map_err(|err| format!("invalid Playwright JSON: {err}"))?;
    let suites = doc
        .get("suites")
        .and_then(Value::as_array)
        .ok_or_else(|| "Playwright JSON missing `suites` array".to_owned())?;

    let mut cases = Vec::new();
    for suite in suites {
        visit_playwright_suite(suite, &[], None, &mut cases);
    }

    Ok(summarize_cases("playwright", cases))
}

fn visit_playwright_suite(
    suite: &Value,
    parent_titles: &[String],
    parent_file: Option<&str>,
    cases: &mut Vec<ParsedTestCase>,
) {
    let mut titles = parent_titles.to_vec();
    if let Some(t) = suite
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        titles.push(t.to_owned());
    }
    let file = suite
        .get("file")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(parent_file);

    if let Some(specs) = suite.get("specs").and_then(Value::as_array) {
        for spec in specs {
            let spec_title = spec
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("unnamed test");
            let spec_file = spec
                .get("file")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(file)
                .map(|f| f.replace('\\', "/"));

            let mut full_parts = titles.clone();
            full_parts.push(spec_title.to_owned());
            let full_title = full_parts.join(" › ");

            let Some(tests) = spec.get("tests").and_then(Value::as_array) else {
                continue;
            };
            for test in tests {
                cases.push(parse_playwright_test(
                    test,
                    &full_title,
                    spec_file.as_deref(),
                ));
            }
        }
    }

    if let Some(children) = suite.get("suites").and_then(Value::as_array) {
        for child in children {
            visit_playwright_suite(child, &titles, file, cases);
        }
    }
}

fn parse_playwright_test(
    test: &Value,
    full_title: &str,
    spec_file: Option<&str>,
) -> ParsedTestCase {
    let results = test
        .get("results")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut had_failure = false;
    let mut had_pass = false;
    let mut had_skip = false;
    let mut duration_ms = 0_u64;
    let mut error_message: Option<String> = None;

    for res in results {
        let st = res
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("passed");
        duration_ms =
            duration_ms.saturating_add(res.get("duration").and_then(Value::as_u64).unwrap_or(0));
        match st {
            "passed" => had_pass = true,
            "skipped" => had_skip = true,
            "failed" | "timedOut" | "interrupted" => {
                had_failure = true;
                if error_message.is_none() {
                    error_message = extract_pw_error(res);
                }
            }
            _ => {}
        }
    }

    let explicit_status = test
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let status = if explicit_status == "flaky" || (had_failure && had_pass) {
        "flaky"
    } else if explicit_status == "unexpected" || had_failure {
        "failed"
    } else if explicit_status == "skipped" || (had_skip && !had_pass) {
        "skipped"
    } else {
        "passed"
    };

    let combined_text = format!(
        "{full_title} {} {}",
        spec_file.unwrap_or(""),
        error_message.as_deref().unwrap_or("")
    );
    let (route_hints, rule_codes, scenario_codes) = extract_hints(&combined_text);

    ParsedTestCase {
        title: full_title.to_owned(),
        file: spec_file.map(str::to_owned),
        status: status.to_owned(),
        duration_ms,
        error_message,
        route_hints,
        rule_codes,
        scenario_codes,
    }
}

fn extract_pw_error(result: &Value) -> Option<String> {
    if let Some(msg) = result
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
    {
        return Some(first_clean_line(msg));
    }
    if let Some(errors) = result.get("errors").and_then(Value::as_array) {
        for err in errors {
            if let Some(msg) = err.get("message").and_then(Value::as_str) {
                return Some(first_clean_line(msg));
            }
        }
    }
    None
}

/// Parses a `JUnit` XML report (`<testcase>`, `<failure>`, `<error>`, `<skipped>`).
pub fn parse_junit_xml(raw: &str) -> Result<ParsedTestSuiteReport, String> {
    if !raw.contains("<testcase") && !raw.contains("<testsuite") && !raw.contains("<testsuites") {
        return Err("JUnit XML does not contain <testsuite> or <testcase> elements".to_owned());
    }

    let mut cases = Vec::new();
    let mut cursor = 0_usize;

    while let Some(rel_start) = raw[cursor..].find("<testcase") {
        let start = cursor + rel_start;
        let after_tag = &raw[start + "<testcase".len()..];
        // Guard against tags like `<testcaseFoo>`.
        if let Some(ch) = after_tag.chars().next() {
            if !ch.is_whitespace() && ch != '>' && ch != '/' {
                cursor = start + "<testcase".len();
                continue;
            }
        }
        let Some(open_end_rel) = after_tag.find('>') else {
            break;
        };
        let open_end = start + "<testcase".len() + open_end_rel;
        let attr_str = &raw[start + "<testcase".len()..open_end];
        let self_closing = attr_str.trim_end().ends_with('/');

        let classname = xml_attr(attr_str, "classname").unwrap_or_default();
        let name = xml_attr(attr_str, "name").unwrap_or_else(|| "unnamed".to_owned());
        let file = xml_attr(attr_str, "file").map(|f| f.replace('\\', "/"));
        let duration_ms = xml_attr(attr_str, "time")
            .and_then(|t| t.parse::<f64>().ok())
            .map_or(0, |secs| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let ms = (secs * 1000.0).round().max(0.0) as u64;
                ms
            });

        let body = if self_closing {
            cursor = open_end + 1;
            ""
        } else if let Some(close_rel) = raw[open_end + 1..].find("</testcase>") {
            let body_end = open_end + 1 + close_rel;
            cursor = body_end + "</testcase>".len();
            &raw[open_end + 1..body_end]
        } else {
            cursor = open_end + 1;
            ""
        };

        let (status, error_message) = if body.contains("<failure") {
            ("failed", extract_xml_element_message(body, "failure"))
        } else if body.contains("<error") {
            ("failed", extract_xml_element_message(body, "error"))
        } else if body.contains("<skipped") {
            ("skipped", extract_xml_element_message(body, "skipped"))
        } else {
            ("passed", None)
        };

        let title = if classname.is_empty() {
            name
        } else {
            format!("{classname} › {name}")
        };
        let combined = format!(
            "{title} {} {}",
            file.as_deref().unwrap_or(""),
            error_message.as_deref().unwrap_or("")
        );
        let (route_hints, rule_codes, scenario_codes) = extract_hints(&combined);

        cases.push(ParsedTestCase {
            title,
            file,
            status: status.to_owned(),
            duration_ms,
            error_message,
            route_hints,
            rule_codes,
            scenario_codes,
        });
    }

    Ok(summarize_cases("junit", cases))
}

/// Converts failed, flaky, and skipped CI tests into correlated [`ExternalAuditFinding`]s
/// on the `e2e` axis.
#[must_use]
pub fn test_report_to_external_findings(
    graph: &ProductGraph,
    repo_root: Option<&Path>,
    report: &ParsedTestSuiteReport,
) -> Vec<ExternalAuditFinding> {
    let mut raw_findings = Vec::new();
    for case in &report.cases {
        let (severity, rule_id) = match case.status.as_str() {
            "failed" => (DiagnosticSeverity::Error, "e2e-failed"),
            "flaky" => (DiagnosticSeverity::Warning, "e2e-flaky"),
            "skipped" => (DiagnosticSeverity::Warning, "e2e-skipped"),
            _ => continue,
        };
        let msg = case.error_message.as_deref().map_or_else(
            || format!("{} ({})", case.title, case.status),
            |err| format!("{}: {err}", case.title),
        );
        let id = deterministic_external_finding_id(
            "playwright",
            rule_id,
            case.file.as_deref(),
            case.route_hints.first().map(String::as_str),
            None,
            &msg,
        );
        let mut surface_ids = BTreeSet::new();
        for rc in &case.rule_codes {
            for rule in graph.rules().values() {
                if rule.code.eq_ignore_ascii_case(rc) {
                    surface_ids.extend(rule.surface_ids.iter().cloned());
                }
            }
        }
        for sc in &case.scenario_codes {
            for scenario in graph.scenarios().values() {
                if scenario.code.eq_ignore_ascii_case(sc) {
                    for step in &scenario.steps {
                        surface_ids.insert(step.surface_id.clone());
                    }
                }
            }
        }
        raw_findings.push(ExternalAuditFinding {
            id,
            tool: "playwright".to_owned(),
            format: ExternalAuditFormat::Sarif,
            rule_id: rule_id.to_owned(),
            axis: "e2e".to_owned(),
            severity,
            message: msg,
            file_path: case.file.clone(),
            line: None,
            url: case.route_hints.first().cloned(),
            help_url: None,
            surface_ids: surface_ids.into_iter().collect(),
            object_ids: Vec::new(),
            zones: Vec::new(),
        });
    }

    correlate_external_findings(graph, repo_root, raw_findings)
}

fn summarize_cases(runner: &str, cases: Vec<ParsedTestCase>) -> ParsedTestSuiteReport {
    let mut passed = 0_usize;
    let mut failed = 0_usize;
    let mut flaky = 0_usize;
    let mut skipped = 0_usize;
    for c in &cases {
        match c.status.as_str() {
            "passed" => passed += 1,
            "failed" => failed += 1,
            "flaky" => flaky += 1,
            "skipped" => skipped += 1,
            _ => {}
        }
    }
    ParsedTestSuiteReport {
        runner: runner.to_owned(),
        total_tests: cases.len(),
        passed,
        failed,
        flaky,
        skipped,
        cases,
    }
}

/// Extracts `route_hints`, `RM-XXX` rule codes, and `SC-XXX` scenario codes without regex.
fn extract_hints(text: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut routes = BTreeSet::new();
    let mut rules = BTreeSet::new();
    let mut scenarios = BTreeSet::new();

    for raw_tok in text.split(|c: char| {
        c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | ',' | ';' | '"' | '\'' | '`')
    }) {
        let tok = raw_tok.trim_start_matches('@').trim_end_matches([':', '.']);
        if tok.is_empty() {
            continue;
        }
        if let Some(code) = match_prefixed_code(tok, "RM-") {
            rules.insert(code);
        } else if let Some(code) = match_prefixed_code(tok, "SC-") {
            scenarios.insert(code);
        } else if tok.starts_with('/')
            && tok.len() >= 2
            && !tok.starts_with("//")
            && tok.bytes().skip(1).all(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'/' | b'[' | b']' | b':')
            })
        {
            routes.insert(tok.trim_end_matches('/').to_owned());
        }
    }

    (
        routes.into_iter().collect(),
        rules.into_iter().collect(),
        scenarios.into_iter().collect(),
    )
}

fn match_prefixed_code(token: &str, prefix: &str) -> Option<String> {
    let upper = token.to_ascii_uppercase();
    let rest = upper.strip_prefix(prefix)?;
    if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
        Some(upper)
    } else {
        None
    }
}

fn xml_attr(attrs: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=");
    let mut search_from = 0_usize;
    let pos = loop {
        let rel = attrs[search_from..].find(&needle)?;
        let candidate = search_from + rel;
        let boundary_ok = candidate == 0 || attrs.as_bytes()[candidate - 1].is_ascii_whitespace();
        if boundary_ok {
            break candidate;
        }
        search_from = candidate + 1;
    };
    let rest = attrs[pos + needle.len()..].trim_start();
    let quote = rest.as_bytes().first().copied()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let inner = &rest[1..];
    let end = inner.find(char::from(quote))?;
    Some(xml_unescape(&inner[..end]))
}

fn extract_xml_element_message(body: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let pos = body.find(&open)?;
    let after = &body[pos + open.len()..];
    let gt = after.find('>')?;
    let attrs = &after[..gt];
    if let Some(msg) = xml_attr(attrs, "message") {
        if !msg.trim().is_empty() {
            return Some(first_clean_line(&msg));
        }
    }
    let close = format!("</{tag}>");
    if let Some(close_pos) = after[gt + 1..].find(&close) {
        let inner = xml_unescape(after[gt + 1..gt + 1 + close_pos].trim());
        if !inner.is_empty() {
            return Some(first_clean_line(&inner));
        }
    }
    None
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn first_clean_line(raw: &str) -> String {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if line.chars().count() > 180 {
        let prefix: String = line.chars().take(177).collect();
        format!("{prefix}…")
    } else {
        line.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_playwright_json_with_flaky_failed_skipped_and_hints() {
        let raw = r#"{
            "suites": [{
                "title": "billing.spec.ts",
                "file": "tests/e2e/billing.spec.ts",
                "suites": [{
                    "title": "Invoices",
                    "specs": [
                        {
                            "title": "@SC-001 @RM-042 opens /factures and exports PDF",
                            "tests": [{
                                "status": "unexpected",
                                "results": [{ "status": "failed", "duration": 420, "error": { "message": "Timeout waiting for button\nstack" } }]
                            }]
                        },
                        {
                            "title": "retries cleanly on /devis",
                            "tests": [{
                                "status": "flaky",
                                "results": [
                                    { "status": "failed", "duration": 100 },
                                    { "status": "passed", "duration": 200 }
                                ]
                            }]
                        },
                        {
                            "title": "skipped legacy check",
                            "tests": [{
                                "status": "skipped",
                                "results": [{ "status": "skipped", "duration": 0 }]
                            }]
                        }
                    ]
                }]
            }]
        }"#;

        let report = parse_playwright_json(raw).expect("parse pw");
        assert_eq!(report.total_tests, 3);
        assert_eq!(report.failed, 1);
        assert_eq!(report.flaky, 1);
        assert_eq!(report.skipped, 1);
        assert_eq!(report.cases[0].rule_codes, vec!["RM-042"]);
        assert_eq!(report.cases[0].scenario_codes, vec!["SC-001"]);
        assert_eq!(report.cases[0].route_hints, vec!["/factures"]);
        assert_eq!(
            report.cases[0].error_message.as_deref(),
            Some("Timeout waiting for button")
        );
    }

    #[test]
    fn parses_junit_xml_failures_skipped_and_entities() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuites>
  <testsuite name="e2e" tests="3">
    <testcase classname="billing" name="loads /factures @RM-007" file="e2e/billing.spec.ts" time="1.25"/>
    <testcase classname="auth" name="login fails" time="0.50">
      <failure message="Expected &quot;200&quot; &amp; got 401">stack</failure>
    </testcase>
    <testcase classname="legacy" name="old flow" time="0.00">
      <skipped message="disabled"/>
    </testcase>
  </testsuite>
</testsuites>"#;

        let report = parse_junit_xml(xml).expect("parse junit");
        assert_eq!(report.total_tests, 3);
        assert_eq!(report.passed, 1);
        assert_eq!(report.failed, 1);
        assert_eq!(report.skipped, 1);
        assert_eq!(report.cases[0].duration_ms, 1250);
        assert_eq!(report.cases[0].rule_codes, vec!["RM-007"]);
        assert_eq!(
            report.cases[1].error_message.as_deref(),
            Some("Expected \"200\" & got 401")
        );
    }
}
