//! Real headless Chrome CDP DOM probe runner (`pure std` + existing workspace deps).
//!
//! Spawns a local headless Chromium/Chrome instance with `--remote-debugging-port=0`,
//! speaks minimal RFC 6455 WebSocket + Chrome `DevTools` Protocol directly over loopback
//! `TcpStream`, and audits both mobile (`375x812`) and desktop (`1280x800`) viewports
//! for horizontal overflow, touch targets, basic accessibility, and computed WCAG 2.1 contrast.

use std::env;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use rand::RngCore;
use routeloom_model::DomProbeFinding;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tempfile::TempDir;

use crate::error::ServerError;

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_WS_MESSAGE_BYTES: usize = 16 * 1024 * 1024;
const DEVTOOLS_PREFIX: &str = "DevTools listening on ";
const DEFAULT_STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_IO_TIMEOUT: Duration = Duration::from_secs(15);
const PAGE_LOAD_TIMEOUT: Duration = Duration::from_secs(10);

const MOBILE_WIDTH: u32 = 375;
const MOBILE_HEIGHT: u32 = 812;
const DESKTOP_WIDTH: u32 = 1280;
const DESKTOP_HEIGHT: u32 = 800;
const MAX_AXE_SCRIPT_BYTES: u64 = 2 * 1024 * 1024;

/// Structured report produced by [`run_dom_probe`] or [`run_dom_probe_with_root`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeRunReport {
    pub url: String,
    pub viewport_mobile_overflow_px: u32,
    pub viewport_desktop_overflow_px: u32,
    pub findings: Vec<DomProbeFinding>,
    pub duration_ms: u64,
    #[serde(default)]
    pub engine: String,
}

/// Validated loopback HTTP target URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedProbeUrl {
    pub url: String,
    pub host: String,
    pub port: u16,
    pub path: String,
}

/// Validates that `raw` is strictly an `http://127.0.0.1:<port>/...` or
/// `http://localhost:<port>/...` URL to prevent SSRF and unsafe schemes.
pub fn validate_loopback_probe_url(raw: &str) -> Result<ValidatedProbeUrl, ServerError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ServerError::BadRequest(
            "probe URL cannot be empty".to_owned(),
        ));
    }
    if trimmed.chars().any(char::is_control) || trimmed.chars().any(char::is_whitespace) {
        return Err(ServerError::BadRequest(
            "probe URL must not contain whitespace or control characters".to_owned(),
        ));
    }

    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return Err(ServerError::BadRequest(format!(
            "probe URL `{trimmed}` must start with http://127.0.0.1:<port> or http://localhost:<port>"
        )));
    };
    if !scheme.eq_ignore_ascii_case("http") {
        return Err(ServerError::BadRequest(format!(
            "probe URL scheme `{scheme}` is forbidden; only plain http:// loopback URLs are allowed"
        )));
    }

    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };

    if authority.contains('@') || authority.contains('[') || authority.contains(']') {
        return Err(ServerError::BadRequest(
            "probe URL must not contain userinfo or non-IPv4 host literals".to_owned(),
        ));
    }

    let Some((host_raw, port_raw)) = authority.split_once(':') else {
        return Err(ServerError::BadRequest(format!(
            "probe URL `{trimmed}` must include an explicit loopback port"
        )));
    };
    if port_raw.is_empty() || !port_raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ServerError::BadRequest(format!(
            "probe URL port `{port_raw}` is invalid"
        )));
    }
    let port: u16 = port_raw.parse().map_err(|_| {
        ServerError::BadRequest(format!("probe URL port `{port_raw}` is out of range"))
    })?;
    if port == 0 {
        return Err(ServerError::BadRequest(
            "probe URL port must be between 1 and 65535".to_owned(),
        ));
    }

    let host_lower = host_raw.to_ascii_lowercase();
    if host_lower != "127.0.0.1" && host_lower != "localhost" {
        return Err(ServerError::BadRequest(format!(
            "probe URL host `{host_raw}` is forbidden; only loopback hosts (127.0.0.1, localhost) are allowed"
        )));
    }

    let path = if tail.is_empty() {
        "/".to_owned()
    } else if tail.starts_with('?') || tail.starts_with('#') {
        format!("/{tail}")
    } else {
        tail.to_owned()
    };

    let normalized_url = if tail == "/" && !rest.contains('/') {
        format!("http://{host_lower}:{port}/")
    } else {
        format!("http://{host_lower}:{port}{path}")
    };

    Ok(ValidatedProbeUrl {
        url: normalized_url,
        host: host_lower,
        port,
        path,
    })
}

/// Locates a Chrome/Chromium executable using `ROUTELOOM_CHROME_BIN`, `PATH`,
/// or common system paths.
pub fn find_chrome_binary() -> Result<PathBuf, ServerError> {
    if let Ok(explicit) = env::var("ROUTELOOM_CHROME_BIN") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            if path.is_file() {
                return Ok(path);
            }
            return Err(ServerError::BadRequest(format!(
                "ROUTELOOM_CHROME_BIN points to `{trimmed}`, which does not exist or is not a file"
            )));
        }
    }

    let candidates = ["google-chrome", "chromium", "chromium-browser"];
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            for name in candidates {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }

    for fallback in [
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ] {
        let path = PathBuf::from(fallback);
        if path.is_file() {
            return Ok(path);
        }
    }

    Err(ServerError::Conflict(
        "no headless Chrome/Chromium binary found (checked ROUTELOOM_CHROME_BIN, PATH, and /usr/bin/google-chrome)".to_owned(),
    ))
}

struct ChromeGuard {
    child: Option<Child>,
    _temp_dir: TempDir,
}

impl Drop for ChromeGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Locates an optional local `axe-core` script (`axe.min.js`) via `ROUTELOOM_AXE_CORE_PATH`,
/// target repo `node_modules`, or off-repo cache `$XDG_DATA_HOME/routeloom/tools/axe.min.js`.
#[must_use]
pub fn find_axe_core_script(repo_root: Option<&Path>) -> Option<PathBuf> {
    if let Ok(explicit) = env::var("ROUTELOOM_AXE_CORE_PATH") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if is_valid_axe_script(&p) {
                return Some(p);
            }
        }
    }

    if let Some(root) = repo_root {
        let direct = root.join("node_modules/axe-core/axe.min.js");
        if is_valid_axe_script(&direct) {
            return Some(direct);
        }
        let apps_dir = root.join("apps");
        if let Ok(entries) = std::fs::read_dir(apps_dir) {
            for entry in entries.flatten() {
                let candidate = entry.path().join("node_modules/axe-core/axe.min.js");
                if is_valid_axe_script(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    if let Ok(xdg) = env::var("XDG_DATA_HOME") {
        let p = PathBuf::from(xdg).join("routeloom/tools/axe.min.js");
        if is_valid_axe_script(&p) {
            return Some(p);
        }
    }
    if let Ok(home) = env::var("HOME") {
        let p = PathBuf::from(home).join(".local/share/routeloom/tools/axe.min.js");
        if is_valid_axe_script(&p) {
            return Some(p);
        }
    }

    None
}

fn is_valid_axe_script(path: &Path) -> bool {
    path.is_file()
        && path
            .metadata()
            .is_ok_and(|m| m.len() > 0 && m.len() <= MAX_AXE_SCRIPT_BYTES)
}

/// Runs a real headless Chrome CDP probe against a loopback URL and returns findings for both
/// mobile (`375x812`) and desktop (`1280x800`) viewports.
pub fn run_dom_probe(raw_url: &str) -> Result<ProbeRunReport, ServerError> {
    run_dom_probe_with_root(raw_url, None)
}

/// Runs a real headless Chrome CDP probe against a loopback URL, injecting local `axe-core`
/// automatically when available in `ROUTELOOM_AXE_CORE_PATH`, `repo_root/node_modules`, or cache.
pub fn run_dom_probe_with_root(
    raw_url: &str,
    repo_root: Option<&Path>,
) -> Result<ProbeRunReport, ServerError> {
    let started = Instant::now();
    let target = validate_loopback_probe_url(raw_url)?;
    let chrome_bin = find_chrome_binary()?;

    let (guard, debug_port) = spawn_headless_chrome(&chrome_bin)?;
    let _chrome_guard = guard;

    let page_ws_path = fetch_page_ws_path(debug_port)?;
    let mut cdp = CdpClient::connect(debug_port, &page_ws_path)?;

    let _ = cdp.call("Page.enable", &json!({}))?;
    let _ = cdp.call("Runtime.enable", &json!({}))?;

    let _ = cdp.call("Page.navigate", &json!({ "url": target.url }))?;
    wait_for_page_ready(&mut cdp);

    let mut findings = Vec::new();

    // Mobile 375x812 probe
    let _ = cdp.call(
        "Emulation.setDeviceMetricsOverride",
        &json!({
            "width": MOBILE_WIDTH,
            "height": MOBILE_HEIGHT,
            "deviceScaleFactor": 2,
            "mobile": true,
        }),
    )?;
    thread::sleep(Duration::from_millis(180));
    let mobile_result = cdp.evaluate_json(MOBILE_PROBE_JS)?;
    let mobile_overflow_px = collect_mobile_findings(&mobile_result, &mut findings);

    // Desktop 1280x800 probe
    let _ = cdp.call(
        "Emulation.setDeviceMetricsOverride",
        &json!({
            "width": DESKTOP_WIDTH,
            "height": DESKTOP_HEIGHT,
            "deviceScaleFactor": 1,
            "mobile": false,
        }),
    )?;
    thread::sleep(Duration::from_millis(180));
    let desktop_result = cdp.evaluate_json(DESKTOP_PROBE_JS)?;
    let desktop_overflow_px = collect_desktop_findings(&desktop_result, &mut findings);

    // Optional real axe-core injection when locally installed.
    let mut engine = "builtin".to_owned();
    if let Some(axe_path) = find_axe_core_script(repo_root) {
        if let Ok(axe_source) = std::fs::read_to_string(&axe_path) {
            if cdp.evaluate_json(&axe_source).is_ok() {
                if let Ok(axe_res) = cdp.evaluate_json(AXE_RUN_FILTERED_JS) {
                    if !axe_res.is_null() {
                        if let Ok(raw_axe) = serde_json::to_string(&axe_res) {
                            if let Ok(parsed) =
                                routeloom_graph::parse_axe_json(&raw_axe, Some(&target.url))
                            {
                                "axe-core+builtin".clone_into(&mut engine);
                                for item in parsed {
                                    let severity = match item.severity {
                                        routeloom_model::DiagnosticSeverity::Error => "high",
                                        routeloom_model::DiagnosticSeverity::Warning => "warning",
                                        routeloom_model::DiagnosticSeverity::Info => "info",
                                    };
                                    findings.push(DomProbeFinding {
                                        viewport: format!("{DESKTOP_WIDTH}x{DESKTOP_HEIGHT}"),
                                        kind: "axe-a11y".to_owned(),
                                        selector: item.rule_id,
                                        severity: severity.to_owned(),
                                        message: item.message,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Close the CDP socket cleanly before killing Chrome.
    cdp.close();

    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(ProbeRunReport {
        url: target.url,
        viewport_mobile_overflow_px: mobile_overflow_px,
        viewport_desktop_overflow_px: desktop_overflow_px,
        findings,
        duration_ms,
        engine,
    })
}

fn spawn_headless_chrome(chrome_bin: &Path) -> Result<(ChromeGuard, u16), ServerError> {
    let temp_dir = TempDir::new()?;
    let user_data_arg = format!("--user-data-dir={}", temp_dir.path().display());

    let mut child = Command::new(chrome_bin)
        .args([
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu",
            "--disable-dev-shm-usage",
            "--remote-debugging-port=0",
            &user_data_arg,
            "about:blank",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            ServerError::Conflict(format!(
                "failed to spawn Chrome binary `{}`: {err}",
                chrome_bin.display()
            ))
        })?;

    let stderr = child.stderr.take().ok_or_else(|| {
        ServerError::Conflict("failed to capture headless Chrome stderr".to_owned())
    })?;

    let (tx, rx) = mpsc::channel::<Result<u16, String>>();
    thread::spawn(move || {
        let reader = BufReader::new(stderr);
        let mut sent = false;
        for line_res in reader.lines() {
            match line_res {
                Ok(line) => {
                    if !sent {
                        if let Some(port) = parse_devtools_port(&line) {
                            let _ = tx.send(Ok(port));
                            sent = true;
                        }
                    }
                }
                Err(err) => {
                    if !sent {
                        let _ = tx.send(Err(err.to_string()));
                        sent = true;
                    }
                    break;
                }
            }
        }
        if !sent {
            let _ = tx.send(Err(
                "Chrome exited before printing DevTools listening URL".to_owned()
            ));
        }
    });

    let guard = ChromeGuard {
        child: Some(child),
        _temp_dir: temp_dir,
    };

    let port = match rx.recv_timeout(DEFAULT_STARTUP_TIMEOUT) {
        Ok(Ok(port)) => port,
        Ok(Err(msg)) => {
            return Err(ServerError::Conflict(format!(
                "headless Chrome startup failed: {msg}"
            )));
        }
        Err(_) => {
            return Err(ServerError::Conflict(
                "timed out waiting for headless Chrome DevTools port".to_owned(),
            ));
        }
    };

    Ok((guard, port))
}

fn parse_devtools_port(line: &str) -> Option<u16> {
    let idx = line.find(DEVTOOLS_PREFIX)?;
    let ws_url = line[idx + DEVTOOLS_PREFIX.len()..].trim();
    parse_loopback_ws_port(ws_url)
}

fn parse_loopback_ws_port(ws_url: &str) -> Option<u16> {
    let rest = ws_url.strip_prefix("ws://")?;
    let authority = rest.split('/').next()?;
    let (host, port_str) = authority.split_once(':')?;
    if host != "127.0.0.1" && !host.eq_ignore_ascii_case("localhost") {
        return None;
    }
    let port: u16 = port_str.parse().ok()?;
    (port > 0).then_some(port)
}

fn fetch_page_ws_path(debug_port: u16) -> Result<String, ServerError> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match try_fetch_page_ws_path(debug_port) {
            Ok(path) => return Ok(path),
            Err(err) if Instant::now() >= deadline => {
                return Err(ServerError::Conflict(format!(
                    "could not locate a page WebSocket target on headless Chrome DevTools: {err}"
                )));
            }
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn try_fetch_page_ws_path(debug_port: u16) -> Result<String, ServerError> {
    let body = http_get_loopback(debug_port, "/json/list")?;
    let targets: Value = serde_json::from_str(&body)?;
    let arr = targets.as_array().ok_or_else(|| {
        ServerError::Conflict("DevTools /json/list did not return an array".into())
    })?;

    for target in arr {
        if target.get("type").and_then(Value::as_str) != Some("page") {
            continue;
        }
        if let Some(ws_url) = target.get("webSocketDebuggerUrl").and_then(Value::as_str) {
            if let Some(path) = extract_loopback_ws_path(ws_url, debug_port) {
                return Ok(path);
            }
        }
    }
    Err(ServerError::Conflict(
        "no page target with loopback webSocketDebuggerUrl found".to_owned(),
    ))
}

fn extract_loopback_ws_path(ws_url: &str, expected_port: u16) -> Option<String> {
    let rest = ws_url.strip_prefix("ws://")?;
    let slash_idx = rest.find('/')?;
    let authority = &rest[..slash_idx];
    let path = &rest[slash_idx..];
    if authority == format!("127.0.0.1:{expected_port}")
        || authority == format!("localhost:{expected_port}")
    {
        Some(path.to_owned())
    } else {
        None
    }
}

fn http_get_loopback(port: u16, path: &str) -> Result<String, ServerError> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes())?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line)?;
    if !status_line.contains(" 200 ") {
        return Err(ServerError::Conflict(format!(
            "DevTools HTTP {path} failed: {}",
            status_line.trim()
        )));
    }

    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, val)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = val.trim().parse::<usize>().ok();
            }
        }
    }

    let body = if let Some(len) = content_length {
        if len > MAX_WS_MESSAGE_BYTES {
            return Err(ServerError::Conflict(format!(
                "DevTools HTTP response too large ({len} bytes)"
            )));
        }
        let mut buf = vec![0_u8; len];
        reader.read_exact(&mut buf)?;
        buf
    } else {
        let mut buf = Vec::new();
        reader.read_to_end(&mut buf)?;
        buf
    };
    Ok(String::from_utf8_lossy(&body).into_owned())
}

fn wait_for_page_ready(cdp: &mut CdpClient) {
    let deadline = Instant::now() + PAGE_LOAD_TIMEOUT;
    loop {
        if let Ok(state_val) = cdp.evaluate_json("document.readyState") {
            if state_val.as_str() == Some("complete") {
                break;
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }

    // Brief settle loop so client-side SPAs finish initial paint & API hydration.
    let settle_deadline = Instant::now() + Duration::from_millis(1500);
    loop {
        if let Ok(has_content) =
            cdp.evaluate_json("(document.body && document.body.innerText.trim().length > 0)")
        {
            if has_content.as_bool() == Some(true) {
                break;
            }
        }
        if Instant::now() >= settle_deadline {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    thread::sleep(Duration::from_millis(350));
}

fn collect_mobile_findings(result: &Value, findings: &mut Vec<DomProbeFinding>) -> u32 {
    let viewport = format!("{MOBILE_WIDTH}x{MOBILE_HEIGHT}");
    let overflow_px = json_u32(result.get("overflow_px"));
    if overflow_px > 0 {
        let selectors = json_string_vec(result.get("overflow_selectors"));
        if selectors.is_empty() {
            findings.push(DomProbeFinding {
                viewport: viewport.clone(),
                kind: "horizontal_overflow".to_owned(),
                selector: "html".to_owned(),
                severity: "high".to_owned(),
                message: format!("Horizontal overflow of {overflow_px}px on mobile viewport"),
            });
        } else {
            for sel in selectors {
                findings.push(DomProbeFinding {
                    viewport: viewport.clone(),
                    kind: "horizontal_overflow".to_owned(),
                    selector: sel,
                    severity: "high".to_owned(),
                    message: format!(
                        "Element causes {overflow_px}px horizontal overflow on mobile ({viewport})"
                    ),
                });
            }
        }
    }

    if let Some(targets) = result.get("touch_targets").and_then(Value::as_array) {
        for item in targets {
            let selector = json_str(item.get("selector"), "button");
            let width = json_u32(item.get("width"));
            let height = json_u32(item.get("height"));
            findings.push(DomProbeFinding {
                viewport: viewport.clone(),
                kind: "touch_target".to_owned(),
                selector,
                severity: "warning".to_owned(),
                message: format!("Touch target is {width}x{height}px (< 44x44px minimum)"),
            });
        }
    }

    overflow_px
}

fn collect_desktop_findings(result: &Value, findings: &mut Vec<DomProbeFinding>) -> u32 {
    let viewport = format!("{DESKTOP_WIDTH}x{DESKTOP_HEIGHT}");
    let overflow_px = json_u32(result.get("overflow_px"));
    if overflow_px > 0 {
        let selectors = json_string_vec(result.get("overflow_selectors"));
        if selectors.is_empty() {
            findings.push(DomProbeFinding {
                viewport: viewport.clone(),
                kind: "horizontal_overflow".to_owned(),
                selector: "html".to_owned(),
                severity: "high".to_owned(),
                message: format!("Horizontal overflow of {overflow_px}px on desktop viewport"),
            });
        } else {
            for sel in selectors {
                findings.push(DomProbeFinding {
                    viewport: viewport.clone(),
                    kind: "horizontal_overflow".to_owned(),
                    selector: sel,
                    severity: "high".to_owned(),
                    message: format!(
                        "Element causes {overflow_px}px horizontal overflow on desktop ({viewport})"
                    ),
                });
            }
        }
    }

    if let Some(a11y_items) = result.get("a11y").and_then(Value::as_array) {
        for item in a11y_items {
            let selector = json_str(item.get("selector"), "document");
            let severity = json_str(item.get("severity"), "warning");
            let message = json_str(item.get("message"), "Accessibility issue detected");
            findings.push(DomProbeFinding {
                viewport: viewport.clone(),
                kind: "a11y".to_owned(),
                selector,
                severity,
                message,
            });
        }
    }

    if let Some(contrast_items) = result.get("contrast").and_then(Value::as_array) {
        for item in contrast_items {
            let selector = json_str(item.get("selector"), "body");
            let ratio = item.get("ratio").and_then(Value::as_f64).unwrap_or(0.0);
            let threshold = item.get("threshold").and_then(Value::as_f64).unwrap_or(4.5);
            let fg = json_str(item.get("fg"), "");
            let bg = json_str(item.get("bg"), "");
            let severity = if ratio < 3.0 { "high" } else { "warning" };
            findings.push(DomProbeFinding {
                viewport: viewport.clone(),
                kind: "contrast".to_owned(),
                selector,
                severity: severity.to_owned(),
                message: format!("WCAG contrast {ratio:.2}:1 < {threshold:.1}:1 ({fg} on {bg})"),
            });
        }
    }

    overflow_px
}

fn json_u32(val: Option<&Value>) -> u32 {
    val.and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n > 0.0)
        .map_or(0, |n| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                n.round() as u32
            }
        })
}

fn json_str(val: Option<&Value>, fallback: &str) -> String {
    val.and_then(Value::as_str).unwrap_or(fallback).to_owned()
}

fn json_string_vec(val: Option<&Value>) -> Vec<String> {
    val.and_then(Value::as_array).map_or_default(|arr| {
        arr.iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    })
}

// ---------------------------------------------------------------------------
// Minimal RFC 6455 loopback WebSocket & CDP client
// ---------------------------------------------------------------------------

struct CdpClient {
    ws: WsClient,
    next_id: u64,
}

impl CdpClient {
    fn connect(port: u16, path: &str) -> Result<Self, ServerError> {
        let ws = WsClient::connect_loopback(port, path)?;
        Ok(Self { ws, next_id: 1 })
    }

    fn call(&mut self, method: &str, params: &Value) -> Result<Value, ServerError> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({
            "id": id,
            "method": method,
            "params": params,
        });
        let text = serde_json::to_string(&payload)?;
        self.ws.send_text(&text)?;

        loop {
            let msg_text = self.ws.read_text()?;
            let msg: Value = serde_json::from_str(&msg_text)?;
            if msg.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(err) = msg.get("error") {
                return Err(ServerError::Conflict(format!(
                    "CDP `{method}` failed: {err}"
                )));
            }
            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    fn evaluate_json(&mut self, expression: &str) -> Result<Value, ServerError> {
        let res = self.call(
            "Runtime.evaluate",
            &json!({
                "expression": expression,
                "returnByValue": true,
                "awaitPromise": true,
            }),
        )?;
        if let Some(exc) = res.get("exceptionDetails") {
            return Err(ServerError::Conflict(format!(
                "CDP JS evaluation threw: {exc}"
            )));
        }
        Ok(res
            .get("result")
            .and_then(|r| r.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    fn close(mut self) {
        self.ws.send_close();
    }
}

/// Decoded WebSocket frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsFrame {
    pub fin: bool,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

struct WsClient {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl WsClient {
    fn connect_loopback(port: u16, path: &str) -> Result<Self, ServerError> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))?;
        stream.set_read_timeout(Some(DEFAULT_IO_TIMEOUT))?;
        stream.set_write_timeout(Some(DEFAULT_IO_TIMEOUT))?;
        stream.set_nodelay(true)?;

        let mut writer = stream.try_clone()?;
        let mut reader = BufReader::new(stream);

        let mut key_bytes = [0_u8; 16];
        rand::rng().fill_bytes(&mut key_bytes);
        let ws_key = base64_encode(&key_bytes);
        let expected_accept = compute_ws_accept(&ws_key);

        let handshake = format!(
            "GET {path} HTTP/1.1\r\n\
             Host: 127.0.0.1:{port}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: {ws_key}\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n"
        );
        writer.write_all(handshake.as_bytes())?;
        writer.flush()?;

        // Read HTTP response headers line by line so buffered bytes after \r\n\r\n stay in `reader`.
        let mut status_line = String::new();
        reader.read_line(&mut status_line)?;
        if !status_line.contains(" 101 ") {
            return Err(ServerError::Conflict(format!(
                "WebSocket handshake rejected: {}",
                status_line.trim()
            )));
        }

        let mut accept_header: Option<String> = None;
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line)?;
            if n == 0 || line == "\r\n" || line == "\n" {
                break;
            }
            if let Some((name, val)) = line.split_once(':') {
                if name.trim().eq_ignore_ascii_case("sec-websocket-accept") {
                    accept_header = Some(val.trim().to_owned());
                }
            }
        }

        if accept_header.as_deref() != Some(expected_accept.as_str()) {
            return Err(ServerError::Conflict(
                "WebSocket handshake failed: invalid Sec-WebSocket-Accept".to_owned(),
            ));
        }

        Ok(Self { reader, writer })
    }

    fn send_text(&mut self, text: &str) -> Result<(), ServerError> {
        let mut mask = [0_u8; 4];
        rand::rng().fill_bytes(&mut mask);
        let frame = encode_client_frame(0x1, text.as_bytes(), mask);
        self.writer.write_all(&frame)?;
        self.writer.flush()?;
        Ok(())
    }

    fn send_pong(&mut self, payload: &[u8]) -> Result<(), ServerError> {
        let mut mask = [0_u8; 4];
        rand::rng().fill_bytes(&mut mask);
        let frame = encode_client_frame(0xA, payload, mask);
        self.writer.write_all(&frame)?;
        self.writer.flush()?;
        Ok(())
    }

    fn send_close(&mut self) {
        let mut mask = [0_u8; 4];
        rand::rng().fill_bytes(&mut mask);
        let frame = encode_client_frame(0x8, &[], mask);
        let _ = self.writer.write_all(&frame);
        let _ = self.writer.flush();
        let _ = self.writer.shutdown(Shutdown::Both);
    }

    fn read_text(&mut self) -> Result<String, ServerError> {
        let mut message = Vec::new();
        let mut assembling = false;

        loop {
            let frame = decode_frame_from(&mut self.reader)?;
            match frame.opcode {
                0x1 => {
                    if assembling {
                        return Err(ServerError::Conflict(
                            "unexpected WebSocket text frame during fragmented message".to_owned(),
                        ));
                    }
                    message.extend_from_slice(&frame.payload);
                    if frame.fin {
                        return String::from_utf8(message).map_err(|err| {
                            ServerError::Conflict(format!("invalid UTF-8 WebSocket frame: {err}"))
                        });
                    }
                    assembling = true;
                }
                0x0 => {
                    if !assembling {
                        return Err(ServerError::Conflict(
                            "unexpected WebSocket continuation frame".to_owned(),
                        ));
                    }
                    if message.len().saturating_add(frame.payload.len()) > MAX_WS_MESSAGE_BYTES {
                        return Err(ServerError::Conflict(
                            "WebSocket message exceeded maximum allowed size".to_owned(),
                        ));
                    }
                    message.extend_from_slice(&frame.payload);
                    if frame.fin {
                        return String::from_utf8(message).map_err(|err| {
                            ServerError::Conflict(format!("invalid UTF-8 WebSocket frame: {err}"))
                        });
                    }
                }
                0x9 => {
                    let _ = self.send_pong(&frame.payload);
                }
                0xA => {}
                0x8 => {
                    return Err(ServerError::Conflict(
                        "WebSocket connection closed by Chrome".to_owned(),
                    ));
                }
                other => {
                    return Err(ServerError::Conflict(format!(
                        "unsupported WebSocket opcode: 0x{other:x}"
                    )));
                }
            }
        }
    }
}

/// Encodes a single masked client RFC 6455 WebSocket frame.
#[must_use]
pub fn encode_client_frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | (opcode & 0x0F));

    let len = payload.len();
    if len <= 125 {
        #[allow(clippy::cast_possible_truncation)]
        out.push(0x80 | (len as u8));
    } else if len <= 65_535 {
        out.push(0x80 | 0x7E);
        #[allow(clippy::cast_possible_truncation)]
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0x80 | 0x7F);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }

    out.extend_from_slice(&mask);
    for (idx, &byte) in payload.iter().enumerate() {
        out.push(byte ^ mask[idx % 4]);
    }
    out
}

/// Decodes a single RFC 6455 WebSocket frame from `reader` (unmasked or masked).
pub fn decode_frame_from<R: Read>(reader: &mut R) -> Result<WsFrame, ServerError> {
    let mut head = [0_u8; 2];
    reader.read_exact(&mut head).map_err(|err| {
        ServerError::Conflict(format!("failed reading WebSocket frame header: {err}"))
    })?;

    let fin = (head[0] & 0x80) != 0;
    let opcode = head[0] & 0x0F;
    let masked = (head[1] & 0x80) != 0;
    let len_code = head[1] & 0x7F;

    let payload_len: usize = match len_code {
        0..=125 => usize::from(len_code),
        126 => {
            let mut ext = [0_u8; 2];
            reader.read_exact(&mut ext)?;
            usize::from(u16::from_be_bytes(ext))
        }
        127 => {
            let mut ext = [0_u8; 8];
            reader.read_exact(&mut ext)?;
            let wide = u64::from_be_bytes(ext);
            usize::try_from(wide).map_err(|_| {
                ServerError::Conflict("WebSocket frame length overflows usize".to_owned())
            })?
        }
        _ => unreachable!(),
    };

    if payload_len > MAX_WS_MESSAGE_BYTES {
        return Err(ServerError::Conflict(format!(
            "WebSocket frame length {payload_len} exceeds limit"
        )));
    }

    let mask = if masked {
        let mut m = [0_u8; 4];
        reader.read_exact(&mut m)?;
        Some(m)
    } else {
        None
    };

    let mut payload = vec![0_u8; payload_len];
    reader.read_exact(&mut payload).map_err(|err: io::Error| {
        ServerError::Conflict(format!("failed reading WebSocket payload: {err}"))
    })?;

    if let Some(m) = mask {
        for (idx, byte) in payload.iter_mut().enumerate() {
            *byte ^= m[idx % 4];
        }
    }

    Ok(WsFrame {
        fin,
        opcode,
        payload,
    })
}

/// Computes RFC 6455 `Sec-WebSocket-Accept` for a given `Sec-WebSocket-Key`.
#[must_use]
pub fn compute_ws_accept(ws_key: &str) -> String {
    let mut input = Vec::with_capacity(ws_key.len() + WS_GUID.len());
    input.extend_from_slice(ws_key.as_bytes());
    input.extend_from_slice(WS_GUID.as_bytes());
    let digest = sha1(&input);
    base64_encode(&digest)
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Pure-Rust SHA-1 (RFC 3174), used exclusively for the RFC 6455 WebSocket handshake.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut schedule = [0_u32; 80];
    for block in msg.as_chunks::<64>().0 {
        for (i, slot) in schedule.iter_mut().take(16).enumerate() {
            let j = i * 4;
            *slot = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
        }
        for i in 16..80 {
            schedule[i] = (schedule[i - 3] ^ schedule[i - 8] ^ schedule[i - 14] ^ schedule[i - 16])
                .rotate_left(1);
        }

        let (mut wa, mut wb, mut wc, mut wd, mut we) = (h0, h1, h2, h3, h4);
        for (i, &wi) in schedule.iter().enumerate() {
            let (func, constant) = match i {
                0..=19 => ((wb & wc) | ((!wb) & wd), 0x5A82_7999_u32),
                20..=39 => (wb ^ wc ^ wd, 0x6ED9_EBA1_u32),
                40..=59 => ((wb & wc) | (wb & wd) | (wc & wd), 0x8F1B_BCDC_u32),
                _ => (wb ^ wc ^ wd, 0xCA62_C1D6_u32),
            };
            let temp = wa
                .rotate_left(5)
                .wrapping_add(func)
                .wrapping_add(we)
                .wrapping_add(constant)
                .wrapping_add(wi);
            we = wd;
            wd = wc;
            wc = wb.rotate_left(30);
            wb = wa;
            wa = temp;
        }

        h0 = h0.wrapping_add(wa);
        h1 = h1.wrapping_add(wb);
        h2 = h2.wrapping_add(wc);
        h3 = h3.wrapping_add(wd);
        h4 = h4.wrapping_add(we);
    }

    let mut digest = [0_u8; 20];
    digest[0..4].copy_from_slice(&h0.to_be_bytes());
    digest[4..8].copy_from_slice(&h1.to_be_bytes());
    digest[8..12].copy_from_slice(&h2.to_be_bytes());
    digest[12..16].copy_from_slice(&h3.to_be_bytes());
    digest[16..20].copy_from_slice(&h4.to_be_bytes());
    digest
}

// ---------------------------------------------------------------------------
// In-page DOM inspection scripts (Mobile 375x812 & Desktop 1280x800)
// ---------------------------------------------------------------------------

const MOBILE_PROBE_JS: &str = r#"(() => {
  function cssSelector(el) {
    if (!el || el.nodeType !== 1) return 'document';
    if (el.id) return el.tagName.toLowerCase() + '#' + el.id;
    let s = el.tagName.toLowerCase();
    const cls = (typeof el.className === 'string' ? el.className : '')
      .trim()
      .split(/\s+/)
      .filter(Boolean)
      .slice(0, 2);
    if (cls.length) s += '.' + cls.join('.');
    const parent = el.parentElement;
    if (parent && parent.tagName !== 'HTML' && parent.tagName !== 'BODY') {
      const pTag = parent.tagName.toLowerCase();
      const pId = parent.id ? '#' + parent.id : '';
      return pTag + pId + ' > ' + s;
    }
    return s;
  }

  function isVisible(el) {
    const style = window.getComputedStyle(el);
    if (style.display === 'none' || style.visibility === 'hidden' || parseFloat(style.opacity || '1') === 0) {
      return false;
    }
    const r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1;
  }

  const vw = window.innerWidth;
  const overflowPx = Math.max(0, Math.round(document.documentElement.scrollWidth - vw));
  const overflowSelectors = [];
  if (overflowPx > 0) {
    const seen = new Set();
    const all = Array.from(document.querySelectorAll('body *'));
    for (const el of all) {
      if (overflowSelectors.length >= 5) break;
      if (!isVisible(el)) continue;
      const r = el.getBoundingClientRect();
      if (r.right <= vw + 1) continue;
      const hasOverflowingChild = Array.from(el.children).some((c) => {
        const cr = c.getBoundingClientRect();
        return cr.width > 1 && cr.height > 1 && cr.right > vw + 1;
      });
      if (hasOverflowingChild) continue;
      const sel = cssSelector(el);
      if (!seen.has(sel)) {
        seen.add(sel);
        overflowSelectors.push(sel);
      }
    }
  }

  const touchTargets = [];
  const interactive = Array.from(document.querySelectorAll('button, a, input, select'));
  for (const el of interactive) {
    if (el.tagName === 'INPUT' && (el.type || '').toLowerCase() === 'hidden') continue;
    if (el.disabled || !isVisible(el)) continue;
    if (el.closest('[aria-hidden="true"]') && el.getAttribute('tabindex') === '-1') continue;
    let r = el.getBoundingClientRect();
    let width = r.width;
    let height = r.height;
    if (el.tagName === 'INPUT' && ['checkbox', 'radio'].includes((el.type || '').toLowerCase())) {
      const label = el.closest('label') || (el.id ? document.querySelector('label[for="' + CSS.escape(el.id) + '"]') : null);
      if (label && isVisible(label)) {
        const lr = label.getBoundingClientRect();
        width = Math.max(width, lr.width);
        height = Math.max(height, lr.height);
      }
    }
    if (width < 44 || height < 44) {
      touchTargets.push({
        selector: cssSelector(el),
        width: Math.round(width),
        height: Math.round(height),
        minDim: Math.min(width, height),
      });
    }
  }
  touchTargets.sort((a, b) => a.minDim - b.minDim);

  return {
    overflow_px: overflowPx,
    overflow_selectors: overflowSelectors,
    touch_targets: touchTargets.slice(0, 10).map(({ selector, width, height }) => ({
      selector,
      width,
      height,
    })),
  };
})()"#;

const DESKTOP_PROBE_JS: &str = r#"(() => {
  function cssSelector(el) {
    if (!el || el.nodeType !== 1) return 'document';
    if (el.id) return el.tagName.toLowerCase() + '#' + el.id;
    let s = el.tagName.toLowerCase();
    const cls = (typeof el.className === 'string' ? el.className : '')
      .trim()
      .split(/\s+/)
      .filter(Boolean)
      .slice(0, 2);
    if (cls.length) s += '.' + cls.join('.');
    const parent = el.parentElement;
    if (parent && parent.tagName !== 'HTML' && parent.tagName !== 'BODY') {
      const pTag = parent.tagName.toLowerCase();
      const pId = parent.id ? '#' + parent.id : '';
      return pTag + pId + ' > ' + s;
    }
    return s;
  }

  function isVisible(el) {
    const style = window.getComputedStyle(el);
    if (style.display === 'none' || style.visibility === 'hidden' || parseFloat(style.opacity || '1') === 0) {
      return false;
    }
    const r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1;
  }

  function parseRgba(str) {
    if (!str) return null;
    const m = str.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,/\s]+([\d.]+))?\s*\)/i);
    if (!m) return null;
    return [
      Math.max(0, Math.min(255, Number(m[1]))),
      Math.max(0, Math.min(255, Number(m[2]))),
      Math.max(0, Math.min(255, Number(m[3]))),
      m[4] === undefined ? 1 : Math.max(0, Math.min(1, Number(m[4]))),
    ];
  }

  function composite(top, bottom) {
    const a = top[3] + bottom[3] * (1 - top[3]);
    if (a <= 0) return [255, 255, 255, 1];
    return [
      (top[0] * top[3] + bottom[0] * bottom[3] * (1 - top[3])) / a,
      (top[1] * top[3] + bottom[1] * bottom[3] * (1 - top[3])) / a,
      (top[2] * top[3] + bottom[2] * bottom[3] * (1 - top[3])) / a,
      a,
    ];
  }

  function resolveBg(el) {
    const layers = [];
    let cur = el;
    while (cur && cur.nodeType === 1) {
      const c = parseRgba(window.getComputedStyle(cur).backgroundColor);
      if (c && c[3] > 0) {
        layers.push(c);
        if (c[3] >= 0.99) break;
      }
      cur = cur.parentElement;
    }
    let bg = [255, 255, 255, 1];
    for (let i = layers.length - 1; i >= 0; i--) {
      bg = composite(layers[i], bg);
    }
    return bg;
  }

  function relLuminance(rgb) {
    const chan = rgb.slice(0, 3).map((v) => {
      const s = v / 255;
      return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * chan[0] + 0.7152 * chan[1] + 0.0722 * chan[2];
  }

  function contrastRatio(c1, c2) {
    const l1 = relLuminance(c1);
    const l2 = relLuminance(c2);
    const lighter = Math.max(l1, l2);
    const darker = Math.min(l1, l2);
    return (lighter + 0.05) / (darker + 0.05);
  }

  function toHex(rgb) {
    return '#' + rgb.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
  }

  const vw = window.innerWidth;
  const overflowPx = Math.max(0, Math.round(document.documentElement.scrollWidth - vw));
  const overflowSelectors = [];
  if (overflowPx > 0) {
    const seen = new Set();
    for (const el of Array.from(document.querySelectorAll('body *'))) {
      if (overflowSelectors.length >= 5) break;
      if (!isVisible(el)) continue;
      const r = el.getBoundingClientRect();
      if (r.right <= vw + 1) continue;
      const hasChild = Array.from(el.children).some((c) => {
        const cr = c.getBoundingClientRect();
        return cr.width > 1 && cr.height > 1 && cr.right > vw + 1;
      });
      if (hasChild) continue;
      const sel = cssSelector(el);
      if (!seen.has(sel)) {
        seen.add(sel);
        overflowSelectors.push(sel);
      }
    }
  }

  const a11y = [];
  if (!document.querySelector('h1')) {
    a11y.push({
      selector: 'document',
      severity: 'warning',
      message: 'Page is missing an <h1> heading landmark',
    });
  }
  if (!document.querySelector('main, [role="main"]')) {
    a11y.push({
      selector: 'document',
      severity: 'warning',
      message: 'Page is missing a <main> landmark',
    });
  }

  for (const img of Array.from(document.querySelectorAll('img'))) {
    if (!isVisible(img)) continue;
    if (img.getAttribute('aria-hidden') === 'true' || img.getAttribute('role') === 'presentation') continue;
    if (!img.hasAttribute('alt')) {
      a11y.push({
        selector: cssSelector(img),
        severity: 'high',
        message: 'Image is missing an alt attribute',
      });
    }
  }

  function hasAccessibleName(el) {
    if ((el.getAttribute('aria-label') || '').trim()) return true;
    const labelledBy = (el.getAttribute('aria-labelledby') || '').trim();
    if (labelledBy) {
      const refText = labelledBy.split(/\s+/).map((id) => document.getElementById(id)?.textContent?.trim() || '').join('');
      if (refText) return true;
    }
    if ((el.getAttribute('title') || '').trim()) return true;
    if ((el.innerText || el.textContent || '').trim()) return true;
    const imgAlt = el.querySelector('img[alt]');
    if (imgAlt && (imgAlt.getAttribute('alt') || '').trim()) return true;
    return false;
  }

  for (const el of Array.from(document.querySelectorAll('button, a[href]'))) {
    if (!isVisible(el) || el.getAttribute('aria-hidden') === 'true') continue;
    if (!hasAccessibleName(el)) {
      a11y.push({
        selector: cssSelector(el),
        severity: 'high',
        message: el.tagName.toLowerCase() + ' is missing an accessible name',
      });
    }
  }

  for (const field of Array.from(document.querySelectorAll('input, select, textarea'))) {
    if (field.tagName === 'INPUT' && (field.type || '').toLowerCase() === 'hidden') continue;
    if (!isVisible(field)) continue;
    const hasAria = (field.getAttribute('aria-label') || '').trim() || (field.getAttribute('aria-labelledby') || '').trim();
    const hasTitle = (field.getAttribute('title') || '').trim();
    const hasForLabel = field.id && document.querySelector('label[for="' + CSS.escape(field.id) + '"]');
    const hasParentLabel = field.closest('label');
    if (!hasAria && !hasTitle && !hasForLabel && !hasParentLabel) {
      a11y.push({
        selector: cssSelector(field),
        severity: 'high',
        message: 'Form control is missing an associated label',
      });
    }
  }

  for (const el of Array.from(document.querySelectorAll('div[onclick], span[onclick], li[onclick]'))) {
    if (!isVisible(el)) continue;
    a11y.push({
      selector: cssSelector(el),
      severity: 'warning',
      message: 'Clickable non-interactive element should be a <button> or <a>',
    });
  }

  const contrast = [];
  const seenContrast = new Set();
  for (const el of Array.from(document.querySelectorAll('body *'))) {
    const tag = el.tagName;
    if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'NOSCRIPT' || tag === 'SVG' || tag === 'PATH' || tag === 'OPTION') continue;
    if (el.closest('[aria-hidden="true"], [role="presentation"], [role="none"]')) continue;
    const hasDirectText = Array.from(el.childNodes).some((n) => n.nodeType === 3 && n.textContent && n.textContent.trim().length > 0);
    if (!hasDirectText || !isVisible(el)) continue;
    const style = window.getComputedStyle(el);
    const fgRaw = parseRgba(style.color);
    if (!fgRaw) continue;
    const bg = resolveBg(el);
    const fg = fgRaw[3] < 0.99 ? composite(fgRaw, bg) : fgRaw;
    const fontSize = parseFloat(style.fontSize || '16');
    const fontWeight = parseInt(style.fontWeight || '400', 10) || 400;
    const isLarge = fontSize >= 24 || (fontSize >= 18.66 && fontWeight >= 700);
    const threshold = isLarge ? 3.0 : 4.5;
    const ratio = contrastRatio(fg, bg);
    if (ratio < threshold) {
      const sel = cssSelector(el);
      const key = sel + '|' + toHex(fg) + '|' + toHex(bg);
      if (!seenContrast.has(key)) {
        seenContrast.add(key);
        contrast.push({
          selector: sel,
          ratio: Math.round(ratio * 100) / 100,
          threshold,
          fg: toHex(fg),
          bg: toHex(bg),
        });
      }
    }
  }
  contrast.sort((a, b) => a.ratio - b.ratio);

  return {
    overflow_px: overflowPx,
    overflow_selectors: overflowSelectors,
    a11y: a11y.slice(0, 15),
    contrast: contrast.slice(0, 10),
  };
})()"#;

const AXE_RUN_FILTERED_JS: &str = r#"(async () => {
  if (!window.axe) return null;
  const res = await window.axe.run(document, { resultTypes: ['violations'] });
  const violations = (res.violations || [])
    .map((v) => {
      if (v.id !== 'color-contrast') return v;
      const filteredNodes = (v.nodes || []).filter((n) => {
        const sel = Array.isArray(n.target) ? n.target[0] : null;
        if (!sel || typeof sel !== 'string') return true;
        try {
          const el = document.querySelector(sel);
          if (!el) return true;
          return !el.closest('[aria-hidden="true"], [role="presentation"], [role="none"]');
        } catch {
          return true;
        }
      });
      return { ...v, nodes: filteredNodes };
    })
    .filter((v) => v.id !== 'color-contrast' || (v.nodes && v.nodes.length > 0));
  return { ...res, violations };
})()"#;

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn validates_loopback_probe_urls_strictly() {
        let ok_ip = validate_loopback_probe_url("http://127.0.0.1:4795/").expect("valid 127.0.0.1");
        assert_eq!(ok_ip.host, "127.0.0.1");
        assert_eq!(ok_ip.port, 4795);
        assert_eq!(ok_ip.path, "/");

        let ok_lh = validate_loopback_probe_url("http://localhost:3000/app?tab=1")
            .expect("valid localhost");
        assert_eq!(ok_lh.host, "localhost");
        assert_eq!(ok_lh.port, 3000);
        assert_eq!(ok_lh.path, "/app?tab=1");

        let ok_no_slash =
            validate_loopback_probe_url("http://127.0.0.1:4795").expect("valid without slash");
        assert_eq!(ok_no_slash.url, "http://127.0.0.1:4795/");

        for bad in [
            "",
            "https://example.com/",
            "https://127.0.0.1:4795/",
            "http://example.com:80/",
            "http://169.254.169.254/latest/meta-data/",
            "http://169.254.169.254:80/latest/meta-data/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "http://127.0.0.1:0/",
            "http://127.0.0.1/",
            "http://0.0.0.0:3000/",
            "http://127.0.0.1@example.com:80/",
            "http://127.0.0.1.evil.test:80/",
            "http://127.0.0.1:99999/",
            "http://[::1]:3000/",
        ] {
            assert!(
                validate_loopback_probe_url(bad).is_err(),
                "expected rejection for `{bad}`"
            );
        }
    }

    #[test]
    fn websocket_frame_encode_decode_small_126_and_127() {
        let mask = [0x12, 0x34, 0x56, 0x78];

        // Short payload (<= 125)
        let small = b"hello cdp";
        let enc_small = encode_client_frame(0x1, small, mask);
        assert_eq!(enc_small[0], 0x81);
        assert_eq!(enc_small[1], 0x80 | 9);
        let dec_small = decode_frame_from(&mut Cursor::new(enc_small)).expect("decode small");
        assert!(dec_small.fin);
        assert_eq!(dec_small.opcode, 0x1);
        assert_eq!(dec_small.payload, small);

        // Medium payload (126 extended 16-bit length)
        let med = vec![b'a'; 300];
        let enc_med = encode_client_frame(0x1, &med, mask);
        assert_eq!(enc_med[1], 0x80 | 0x7E);
        let dec_med = decode_frame_from(&mut Cursor::new(enc_med)).expect("decode medium");
        assert_eq!(dec_med.payload, med);

        // Large payload (127 extended 64-bit length)
        let big = vec![b'z'; 70_000];
        let enc_big = encode_client_frame(0x1, &big, mask);
        assert_eq!(enc_big[1], 0x80 | 0x7F);
        let dec_big = decode_frame_from(&mut Cursor::new(enc_big)).expect("decode big");
        assert_eq!(dec_big.payload, big);

        // Unmasked server-to-client frame
        let mut server_frame = vec![0x81, 5];
        server_frame.extend_from_slice(b"world");
        let dec_srv = decode_frame_from(&mut Cursor::new(server_frame)).expect("decode server");
        assert!(dec_srv.fin);
        assert_eq!(dec_srv.opcode, 0x1);
        assert_eq!(dec_srv.payload, b"world");
    }

    #[test]
    fn websocket_accept_matches_rfc6455_vector() {
        // RFC 6455 Section 1.3 example test vector
        let accept = compute_ws_accept("dGhlIHNhbXBsZSBub25jZQ==");
        assert_eq!(accept, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[test]
    fn parses_devtools_listening_line() {
        let line = "DevTools listening on ws://127.0.0.1:41234/devtools/browser/abc-def";
        assert_eq!(parse_devtools_port(line), Some(41234));
        assert_eq!(
            extract_loopback_ws_path("ws://127.0.0.1:41234/devtools/page/123", 41234),
            Some("/devtools/page/123".to_owned())
        );
        assert_eq!(
            extract_loopback_ws_path("ws://evil.test:41234/devtools/page/123", 41234),
            None
        );
    }

    #[test]
    fn probe_scripts_skip_decorative_aria_hidden_and_honor_label_hit_area() {
        assert!(DESKTOP_PROBE_JS
            .contains("[aria-hidden=\"true\"], [role=\"presentation\"], [role=\"none\"]"));
        assert!(AXE_RUN_FILTERED_JS
            .contains("[aria-hidden=\"true\"], [role=\"presentation\"], [role=\"none\"]"));
        assert!(MOBILE_PROBE_JS.contains("['checkbox', 'radio']"));
        assert!(MOBILE_PROBE_JS.contains("el.closest('label')"));
    }
}
