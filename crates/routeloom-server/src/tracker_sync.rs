//! Multi-tracker synchronization HTTP handlers (`Linear`, `GitHub Issues`, `Jira`).
//!
//! All built-in adapters default strictly to `dry_run: true` and perform zero network calls.
//! When `dry_run: false` is requested (or `POST /api/tracker/pull` is called) while `--offline`,
//! `--no-ai`, or without the required provider credentials, the server refuses live HTTP calls
//! safely and returns a clear refusal notice.
//!
//! When live writes are permitted and credentials are configured, real async `reqwest`
//! (`rustls-tls`) calls execute with a 20-second timeout, disabled redirects, bounded response
//! reading, and strict SSRF protections (HTTPS for remote hosts; loopback HTTP allowed for local
//! tests via `ROUTELOOM_LINEAR_API_URL`, `ROUTELOOM_GITHUB_API_URL`, and `ROUTELOOM_JIRA_BASE_URL`).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::process::Command;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::Json;
use chrono::Utc;
use rand::RngCore;
use reqwest::redirect::Policy;
use reqwest::{Client, Url};
use routeloom_model::{
    DaemonEvent, GeneratedTicket, TrackerLink, TrackerLinksFile, TrackerProvider,
    TrackerTicketStatus,
};
use routeloom_ports::{tracker_adapter, PortError, TrackerSyncPlan, TrackerSyncProvider};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai_providers::read_bounded_body;
use crate::error::ServerError;
use crate::state::AppState;

const DEFAULT_LINEAR_API_URL: &str = "https://api.linear.app/graphql";
const DEFAULT_GITHUB_API_URL: &str = "https://api.github.com";
const TRACKER_HTTP_TIMEOUT: Duration = Duration::from_secs(20);
const TRACKER_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

const BLOCKED_METADATA_HOSTS: &[&str] = &[
    "169.254.169.254",
    "metadata.google.internal",
    "metadata.goog",
    "metadata",
];

const LINEAR_TEAMS_QUERY: &str = "query Teams { teams(first: 1) { nodes { id name } } }";
const LINEAR_ISSUE_CREATE_MUTATION: &str = r"mutation IssueCreate($input: IssueCreateInput!) {
  issueCreate(input: $input) {
    success
    issue {
      id
      identifier
      title
      url
      state { type name }
    }
  }
}";
const LINEAR_ISSUE_STATUS_QUERY: &str = r"query IssueById($id: String!) {
  issue(id: $id) {
    id
    identifier
    url
    state { type name }
  }
}";

const fn default_true() -> bool {
    true
}

/// Request payload for `POST /api/tracker/sync`.
#[derive(Debug, Deserialize)]
pub struct TrackerSyncRequest {
    pub provider: String,
    #[serde(default = "default_true")]
    pub dry_run: bool,
}

/// Request payload for `POST /api/tracker/pull`.
#[derive(Debug, Deserialize)]
pub struct TrackerPullRequest {
    pub provider: String,
}

/// Provider availability descriptor returned by `GET /api/tracker/providers`.
#[derive(Debug, Clone, Serialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct TrackerProviderInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub token_env_var: &'static str,
    pub token_configured: bool,
    pub offline: bool,
    pub no_ai: bool,
    pub supports_dry_run: bool,
    pub default_dry_run: bool,
    pub live_write_available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

/// Response payload returned by `POST /api/tracker/sync`.
#[derive(Debug, Clone, Serialize)]
pub struct TrackerSyncResponse {
    pub plan: TrackerSyncPlan,
    pub payload: Value,
    pub live_executed: bool,
    pub live_refused: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub created_links: Vec<TrackerLink>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

/// Response payload returned by `POST /api/tracker/pull`.
#[derive(Debug, Clone, Serialize)]
pub struct TrackerPullResponse {
    pub provider: TrackerSyncProvider,
    pub updated_count: usize,
    pub checked_count: usize,
    pub links: Vec<TrackerLink>,
    pub live_executed: bool,
    pub live_refused: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

struct JiraConfig {
    base_url: String,
    email: String,
    api_token: String,
    project_key: String,
}

struct GithubConfig {
    api_base_url: String,
    token: String,
    owner: String,
    repo: String,
}

struct LinearConfig {
    api_url: String,
    api_key: String,
    team_id: Option<String>,
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn is_token_configured(provider: TrackerSyncProvider) -> bool {
    env_non_empty(provider.token_env_var()).is_some()
}

fn jira_base_url_env() -> Option<String> {
    env_non_empty("ROUTELOOM_JIRA_BASE_URL").or_else(|| env_non_empty("JIRA_BASE_URL"))
}

fn jira_configured() -> bool {
    jira_base_url_env().is_some()
        && env_non_empty("JIRA_EMAIL").is_some()
        && env_non_empty("JIRA_API_TOKEN").is_some()
        && env_non_empty("JIRA_PROJECT_KEY").is_some()
}

fn missing_jira_env_vars() -> Vec<&'static str> {
    let mut missing = Vec::new();
    if jira_base_url_env().is_none() {
        missing.push("JIRA_BASE_URL");
    }
    if env_non_empty("JIRA_EMAIL").is_none() {
        missing.push("JIRA_EMAIL");
    }
    if env_non_empty("JIRA_API_TOKEN").is_none() {
        missing.push("JIRA_API_TOKEN");
    }
    if env_non_empty("JIRA_PROJECT_KEY").is_none() {
        missing.push("JIRA_PROJECT_KEY");
    }
    missing
}

fn compute_live_write_available(provider: TrackerSyncProvider, offline: bool, no_ai: bool) -> bool {
    !offline
        && !no_ai
        && is_token_configured(provider)
        && (provider != TrackerSyncProvider::Jira || jira_configured())
}

/// Evaluates whether live HTTP calls are blocked and returns a human-readable notice if so.
fn live_refusal_notice(
    provider: TrackerSyncProvider,
    action: &str,
    offline: bool,
    no_ai: bool,
    token_configured: bool,
) -> Option<String> {
    if offline {
        return Some(format!(
            "{action} live vers {} refusée : le daemon tourne en mode --offline. Aucun appel réseau effectué.",
            provider.display_name()
        ));
    }
    if no_ai {
        return Some(format!(
            "{action} live vers {} refusée : le daemon tourne en mode --no-ai. Aucun appel réseau effectué.",
            provider.display_name()
        ));
    }
    if !token_configured {
        return Some(format!(
            "{action} live vers {} refusée : variable d'environnement `{}` absente ou vide. Aucun appel réseau effectué.",
            provider.display_name(),
            provider.token_env_var()
        ));
    }
    if provider == TrackerSyncProvider::Jira && !jira_configured() {
        let missing = missing_jira_env_vars().join(", ");
        return Some(format!(
            "{action} live vers {} refusée : variables d'environnement Jira manquantes ({missing}). Aucun appel réseau effectué.",
            provider.display_name()
        ));
    }
    None
}

fn build_tracker_http_client() -> Result<Client, ServerError> {
    Client::builder()
        .redirect(Policy::none())
        .timeout(TRACKER_HTTP_TIMEOUT)
        .connect_timeout(TRACKER_CONNECT_TIMEOUT)
        .user_agent(concat!("routeloom/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|err| ServerError::Port(PortError::Scanner(format!("HTTP client error: {err}"))))
}

fn is_loopback_host(host: &str) -> bool {
    let trimmed = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if trimmed == "localhost" {
        return true;
    }
    trimmed.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn is_blocked_ipv4(v4: Ipv4Addr) -> bool {
    v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_documentation()
}

fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_ipv4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_blocked_ipv4(mapped);
            }
            let segments = v6.segments();
            let is_link_local_v6 = (segments[0] & 0xffc0) == 0xfe80;
            let is_aws_metadata_v6 = segments == [0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254];
            v6.is_unspecified() || v6.is_multicast() || is_link_local_v6 || is_aws_metadata_v6
        }
    }
}

fn validate_tracker_url(raw: &str, label: &str) -> Result<String, ServerError> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|err| {
        ServerError::BadRequest(format!("invalid {label} URL `{trimmed}`: {err}"))
    })?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ServerError::BadRequest(format!(
            "{label} URL must not embed credentials"
        )));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| ServerError::BadRequest(format!("{label} URL is missing a host")))?;
    let host_lower = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if BLOCKED_METADATA_HOSTS.contains(&host_lower.as_str()) {
        return Err(ServerError::BadRequest(format!(
            "{label} URL host `{host}` is blocked"
        )));
    }
    if let Ok(ip) = host_lower.parse::<IpAddr>() {
        if is_blocked_ip(ip) {
            return Err(ServerError::BadRequest(format!(
                "{label} URL IP `{ip}` is blocked"
            )));
        }
    }
    match parsed.scheme() {
        "https" => {}
        "http" if is_loopback_host(host) => {}
        other => {
            return Err(ServerError::BadRequest(format!(
                "{label} URL scheme `{other}` rejected: HTTPS is required (HTTP only allowed on loopback)"
            )));
        }
    }
    Ok(trimmed.trim_end_matches('/').to_owned())
}

fn resolve_linear_config() -> Result<LinearConfig, ServerError> {
    let api_key = env_non_empty("LINEAR_API_KEY")
        .ok_or_else(|| ServerError::BadRequest("LINEAR_API_KEY is not configured".to_owned()))?;
    let raw_url = env_non_empty("ROUTELOOM_LINEAR_API_URL")
        .unwrap_or_else(|| DEFAULT_LINEAR_API_URL.to_owned());
    let api_url = validate_tracker_url(&raw_url, "Linear API")?;
    Ok(LinearConfig {
        api_url,
        api_key,
        team_id: env_non_empty("LINEAR_TEAM_ID"),
    })
}

fn resolve_github_config(repo_root: &Path) -> Result<GithubConfig, ServerError> {
    let token = env_non_empty("GITHUB_TOKEN")
        .ok_or_else(|| ServerError::BadRequest("GITHUB_TOKEN is not configured".to_owned()))?;
    let raw_url = env_non_empty("ROUTELOOM_GITHUB_API_URL")
        .unwrap_or_else(|| DEFAULT_GITHUB_API_URL.to_owned());
    let api_base_url = validate_tracker_url(&raw_url, "GitHub API")?;
    let (owner, repo) = detect_github_owner_repo(repo_root)?;
    Ok(GithubConfig {
        api_base_url,
        token,
        owner,
        repo,
    })
}

fn resolve_jira_config() -> Result<JiraConfig, ServerError> {
    let raw_url = jira_base_url_env()
        .ok_or_else(|| ServerError::BadRequest("JIRA_BASE_URL is not configured".to_owned()))?;
    let base_url = validate_tracker_url(&raw_url, "Jira base")?;
    let email = env_non_empty("JIRA_EMAIL")
        .ok_or_else(|| ServerError::BadRequest("JIRA_EMAIL is not configured".to_owned()))?;
    let api_token = env_non_empty("JIRA_API_TOKEN")
        .ok_or_else(|| ServerError::BadRequest("JIRA_API_TOKEN is not configured".to_owned()))?;
    let project_key = env_non_empty("JIRA_PROJECT_KEY")
        .ok_or_else(|| ServerError::BadRequest("JIRA_PROJECT_KEY is not configured".to_owned()))?;
    if !is_valid_jira_key_segment(&project_key) {
        return Err(ServerError::BadRequest(format!(
            "invalid JIRA_PROJECT_KEY `{project_key}`"
        )));
    }
    Ok(JiraConfig {
        base_url,
        email,
        api_token,
        project_key,
    })
}

fn is_valid_slug(seg: &str) -> bool {
    !seg.is_empty()
        && seg != "."
        && seg != ".."
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn is_valid_jira_key_segment(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn parse_owner_repo_pair(raw: &str) -> Option<(String, String)> {
    let cleaned = raw.trim().trim_matches('/').trim_end_matches(".git");
    let mut parts = cleaned.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() || !is_valid_slug(owner) || !is_valid_slug(repo) {
        return None;
    }
    Some((owner.to_owned(), repo.to_owned()))
}

fn parse_github_remote_url(remote: &str) -> Option<(String, String)> {
    let trimmed = remote.trim();
    if let Some(rest) = trimmed.strip_prefix("git@") {
        let (_host, path) = rest.split_once(':')?;
        return parse_owner_repo_pair(path);
    }
    if let Ok(parsed) = Url::parse(trimmed) {
        let path = parsed.path().trim_start_matches('/');
        return parse_owner_repo_pair(path);
    }
    None
}

fn detect_github_owner_repo(repo_root: &Path) -> Result<(String, String), ServerError> {
    if let Some(env_repo) = env_non_empty("GITHUB_REPOSITORY") {
        if let Some(pair) = parse_owner_repo_pair(&env_repo) {
            return Ok(pair);
        }
        return Err(ServerError::BadRequest(format!(
            "invalid GITHUB_REPOSITORY `{env_repo}`: expected `owner/repo`"
        )));
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["remote", "get-url", "origin"])
        .output()
        .map_err(|err| {
            ServerError::BadRequest(format!(
                "GITHUB_REPOSITORY is unset and `git remote get-url origin` failed: {err}"
            ))
        })?;
    if !output.status.success() {
        return Err(ServerError::BadRequest(
            "GITHUB_REPOSITORY is unset and git remote `origin` could not be resolved".to_owned(),
        ));
    }
    let url = String::from_utf8_lossy(&output.stdout);
    parse_github_remote_url(&url).ok_or_else(|| {
        ServerError::BadRequest(format!(
            "could not parse GitHub owner/repo from git remote `{}`; set GITHUB_REPOSITORY=owner/repo",
            url.trim()
        ))
    })
}

fn generate_tracker_link_id() -> String {
    let mut bytes = [0_u8; 8];
    rand::rng().fill_bytes(&mut bytes);
    let mut id = String::with_capacity(20);
    id.push_str("trk_");
    for b in bytes {
        let _ = write!(id, "{b:02x}");
    }
    id
}

fn format_ticket_title(ticket: &GeneratedTicket) -> String {
    let prefix = format!("[{}]", ticket.code);
    if ticket.title.trim_start().starts_with(&prefix) {
        ticket.title.clone()
    } else {
        format!("[{}] {}", ticket.code, ticket.title)
    }
}

fn format_ticket_body(ticket: &GeneratedTicket) -> String {
    let mut body = String::new();
    let _ = writeln!(body, "{}\n", ticket.description.trim_end());
    let _ = writeln!(body, "- **Code RouteLoom**: `{}`", ticket.code);
    let _ = writeln!(body, "- **Couche**: `{}`", ticket.layer);
    let _ = writeln!(body, "- **Priorité**: `{}`", ticket.priority);
    if !ticket.entity_ids.is_empty() {
        let ids: Vec<&str> = ticket
            .entity_ids
            .iter()
            .map(routeloom_model::EntityId::as_str)
            .collect();
        let _ = writeln!(body, "- **Entités**: `{}`", ids.join("`, `"));
    }
    body.trim_end().to_owned()
}

fn linear_priority_rank(priority: &str) -> u8 {
    match priority {
        "urgent" => 1,
        "high" => 2,
        "medium" => 3,
        "low" => 4,
        _ => 0,
    }
}

fn map_linear_status(state_type: Option<&str>, state_name: Option<&str>) -> TrackerTicketStatus {
    let key = state_type.unwrap_or("").trim().to_ascii_lowercase();
    match key.as_str() {
        "completed" | "done" => return TrackerTicketStatus::Done,
        "started" | "in_progress" | "in progress" => return TrackerTicketStatus::InProgress,
        "canceled" | "cancelled" | "duplicate" => return TrackerTicketStatus::Canceled,
        "backlog" | "unstarted" | "triage" | "todo" => return TrackerTicketStatus::Todo,
        _ => {}
    }
    let name = state_name.unwrap_or("").trim().to_ascii_lowercase();
    if name.contains("done") || name.contains("complet") {
        TrackerTicketStatus::Done
    } else if name.contains("progress") || name.contains("review") || name.contains("doing") {
        TrackerTicketStatus::InProgress
    } else if name.contains("cancel") || name.contains("duplicate") {
        TrackerTicketStatus::Canceled
    } else {
        TrackerTicketStatus::Todo
    }
}

fn map_github_status(
    state: Option<&str>,
    state_reason: Option<&str>,
    labels: Option<&[Value]>,
    previous: TrackerTicketStatus,
) -> TrackerTicketStatus {
    match state.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "closed" => {
            if state_reason
                .unwrap_or("")
                .eq_ignore_ascii_case("not_planned")
            {
                TrackerTicketStatus::Canceled
            } else {
                TrackerTicketStatus::Done
            }
        }
        "open" => {
            let has_in_progress_label = labels.is_some_and(|arr| {
                arr.iter().any(|lbl| {
                    lbl.get("name").and_then(Value::as_str).is_some_and(|n| {
                        let lower = n.to_ascii_lowercase();
                        lower == "in-progress" || lower == "in progress" || lower == "in_progress"
                    })
                })
            });
            if has_in_progress_label || previous == TrackerTicketStatus::InProgress {
                TrackerTicketStatus::InProgress
            } else {
                TrackerTicketStatus::Todo
            }
        }
        _ => previous,
    }
}

fn map_jira_status(category_key: Option<&str>, status_name: Option<&str>) -> TrackerTicketStatus {
    let name = status_name.unwrap_or("").trim().to_ascii_lowercase();
    if name.contains("cancel") || name.contains("won't") || name.contains("wont") {
        return TrackerTicketStatus::Canceled;
    }
    match category_key
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "done" => TrackerTicketStatus::Done,
        "indeterminate" => TrackerTicketStatus::InProgress,
        "new" | "undefined" => TrackerTicketStatus::Todo,
        _ => {
            if name.contains("done") || name.contains("closed") || name.contains("resolved") {
                TrackerTicketStatus::Done
            } else if name.contains("progress") || name.contains("review") {
                TrackerTicketStatus::InProgress
            } else {
                TrackerTicketStatus::Todo
            }
        }
    }
}

fn jira_issue_type(labels: &[String]) -> &'static str {
    if labels
        .iter()
        .any(|l| l.eq_ignore_ascii_case("bug") || l.eq_ignore_ascii_case("security"))
    {
        "Bug"
    } else if labels.iter().any(|l| l.eq_ignore_ascii_case("story")) {
        "Story"
    } else {
        "Task"
    }
}

fn parse_github_issue_number(link: &TrackerLink) -> Option<u64> {
    if link.provider == TrackerProvider::Linear {
        return None;
    }
    if let Some(rest) = link.ticket_key.trim().strip_prefix('#') {
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
            return rest.parse::<u64>().ok();
        }
    }
    if let Some(url) = link.url.as_deref() {
        if let Some((_, after)) = url.rsplit_once("/issues/") {
            let num_part = after.split(['/', '?', '#']).next().unwrap_or("");
            if !num_part.is_empty() && num_part.bytes().all(|b| b.is_ascii_digit()) {
                return num_part.parse::<u64>().ok();
            }
        }
    }
    None
}

fn is_jira_issue_key(key: &str) -> bool {
    let Some((prefix, num)) = key.trim().split_once('-') else {
        return false;
    };
    !prefix.is_empty()
        && prefix.as_bytes()[0].is_ascii_uppercase()
        && prefix
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && !num.is_empty()
        && num.bytes().all(|b| b.is_ascii_digit())
}

fn is_jira_link(link: &TrackerLink) -> bool {
    if link.provider == TrackerProvider::Linear || parse_github_issue_number(link).is_some() {
        return false;
    }
    is_jira_issue_key(&link.ticket_key)
        || link.url.as_deref().is_some_and(|u| u.contains("/browse/"))
}

fn upstream_error(provider: TrackerSyncProvider, detail: impl Into<String>) -> ServerError {
    ServerError::Port(PortError::Scanner(format!(
        "{} API error: {}",
        provider.display_name(),
        detail.into()
    )))
}

async fn read_json_response(
    provider: TrackerSyncProvider,
    resp: reqwest::Response,
) -> Result<Value, ServerError> {
    let status = resp.status();
    let body = read_bounded_body(resp)
        .await
        .map_err(|err| upstream_error(provider, err.to_string()))?;
    if !status.is_success() {
        let snippet: String = body.chars().take(240).collect();
        return Err(upstream_error(
            provider,
            format!("HTTP {} — {snippet}", status.as_u16()),
        ));
    }
    serde_json::from_str(&body)
        .map_err(|err| upstream_error(provider, format!("invalid JSON response: {err}")))
}

async fn linear_graphql(
    client: &Client,
    cfg: &LinearConfig,
    query: &str,
    variables: Option<Value>,
) -> Result<Value, ServerError> {
    let mut payload = json!({ "query": query });
    if let Some(vars) = variables {
        payload["variables"] = vars;
    }
    let resp = client
        .post(&cfg.api_url)
        .header("Authorization", &cfg.api_key)
        .header("Content-Type", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|err| upstream_error(TrackerSyncProvider::Linear, err.to_string()))?;
    let json = read_json_response(TrackerSyncProvider::Linear, resp).await?;
    if let Some(errors) = json.get("errors").and_then(Value::as_array) {
        if !errors.is_empty() {
            let msg = errors
                .first()
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("GraphQL error");
            return Err(upstream_error(TrackerSyncProvider::Linear, msg.to_owned()));
        }
    }
    Ok(json)
}

async fn linear_resolve_team_id(
    client: &Client,
    cfg: &LinearConfig,
) -> Result<String, ServerError> {
    if let Some(ref team_id) = cfg.team_id {
        return Ok(team_id.clone());
    }
    let data = linear_graphql(client, cfg, LINEAR_TEAMS_QUERY, None).await?;
    data["data"]["teams"]["nodes"][0]["id"]
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| {
            upstream_error(
                TrackerSyncProvider::Linear,
                "no Linear team found; set LINEAR_TEAM_ID",
            )
        })
}

async fn push_linear_tickets(
    client: &Client,
    cfg: &LinearConfig,
    tickets: &[GeneratedTicket],
) -> Result<Vec<TrackerLink>, ServerError> {
    if tickets.is_empty() {
        return Ok(Vec::new());
    }
    let team_id = linear_resolve_team_id(client, cfg).await?;
    let now = Utc::now();
    let mut created = Vec::new();

    for ticket in tickets {
        let Some(entity_id) = ticket.entity_ids.first().cloned() else {
            continue;
        };
        let input = json!({
            "teamId": team_id,
            "title": format_ticket_title(ticket),
            "description": format_ticket_body(ticket),
            "priority": linear_priority_rank(&ticket.priority),
        });
        let data = linear_graphql(
            client,
            cfg,
            LINEAR_ISSUE_CREATE_MUTATION,
            Some(json!({ "input": input })),
        )
        .await?;
        let issue = &data["data"]["issueCreate"]["issue"];
        let key = issue["identifier"]
            .as_str()
            .or_else(|| issue["id"].as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                upstream_error(
                    TrackerSyncProvider::Linear,
                    "issueCreate response missing `identifier`",
                )
            })?
            .to_owned();
        let url = issue["url"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let status = map_linear_status(
            issue["state"]["type"].as_str(),
            issue["state"]["name"].as_str(),
        );
        created.push(TrackerLink {
            id: generate_tracker_link_id(),
            entity_id,
            provider: TrackerProvider::Linear,
            ticket_key: key,
            title: ticket.title.clone(),
            url,
            layer: ticket.layer.clone(),
            status,
            created_at: now,
            updated_at: now,
        });
    }
    Ok(created)
}

async fn push_github_tickets(
    client: &Client,
    cfg: &GithubConfig,
    tickets: &[GeneratedTicket],
) -> Result<Vec<TrackerLink>, ServerError> {
    if tickets.is_empty() {
        return Ok(Vec::new());
    }
    let endpoint = format!(
        "{}/repos/{}/{}/issues",
        cfg.api_base_url, cfg.owner, cfg.repo
    );
    let now = Utc::now();
    let mut created = Vec::new();

    for ticket in tickets {
        let Some(entity_id) = ticket.entity_ids.first().cloned() else {
            continue;
        };
        let mut labels: BTreeSet<String> = ticket.labels.iter().cloned().collect();
        if !ticket.priority.trim().is_empty() {
            labels.insert(format!("priority:{}", ticket.priority.trim()));
        }
        if !ticket.layer.trim().is_empty() {
            labels.insert(format!("layer:{}", ticket.layer.trim()));
        }
        let body = json!({
            "title": format_ticket_title(ticket),
            "body": format_ticket_body(ticket),
            "labels": labels.into_iter().collect::<Vec<_>>(),
        });
        let resp = client
            .post(&endpoint)
            .bearer_auth(&cfg.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .json(&body)
            .send()
            .await
            .map_err(|err| upstream_error(TrackerSyncProvider::Github, err.to_string()))?;
        let issue = read_json_response(TrackerSyncProvider::Github, resp).await?;
        let number = issue["number"].as_u64().ok_or_else(|| {
            upstream_error(
                TrackerSyncProvider::Github,
                "issue creation response missing `number`",
            )
        })?;
        let url = issue["html_url"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let status = map_github_status(
            issue["state"].as_str(),
            issue["state_reason"].as_str(),
            issue["labels"].as_array().map(Vec::as_slice),
            TrackerTicketStatus::Todo,
        );
        created.push(TrackerLink {
            id: generate_tracker_link_id(),
            entity_id,
            provider: TrackerProvider::Markdown,
            ticket_key: format!("#{number}"),
            title: ticket.title.clone(),
            url,
            layer: ticket.layer.clone(),
            status,
            created_at: now,
            updated_at: now,
        });
    }
    Ok(created)
}

async fn push_jira_tickets(
    client: &Client,
    cfg: &JiraConfig,
    tickets: &[GeneratedTicket],
) -> Result<Vec<TrackerLink>, ServerError> {
    if tickets.is_empty() {
        return Ok(Vec::new());
    }
    let endpoint = format!("{}/rest/api/3/issue", cfg.base_url);
    let now = Utc::now();
    let mut created = Vec::new();

    for ticket in tickets {
        let Some(entity_id) = ticket.entity_ids.first().cloned() else {
            continue;
        };
        let mut labels: BTreeSet<String> = ticket
            .labels
            .iter()
            .map(|l| l.replace(' ', "-"))
            .filter(|l| !l.is_empty())
            .collect();
        if !ticket.layer.trim().is_empty() {
            labels.insert(ticket.layer.trim().replace(' ', "-"));
        }
        let body = json!({
            "fields": {
                "project": { "key": cfg.project_key },
                "summary": format_ticket_title(ticket),
                "description": {
                    "type": "doc",
                    "version": 1,
                    "content": [{
                        "type": "paragraph",
                        "content": [{
                            "type": "text",
                            "text": format_ticket_body(ticket),
                        }]
                    }]
                },
                "issuetype": { "name": jira_issue_type(&ticket.labels) },
                "labels": labels.into_iter().collect::<Vec<_>>(),
            }
        });
        let resp = client
            .post(&endpoint)
            .basic_auth(&cfg.email, Some(&cfg.api_token))
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|err| upstream_error(TrackerSyncProvider::Jira, err.to_string()))?;
        let issue = read_json_response(TrackerSyncProvider::Jira, resp).await?;
        let key = issue["key"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                upstream_error(
                    TrackerSyncProvider::Jira,
                    "issue creation response missing `key`",
                )
            })?
            .to_owned();
        let url = Some(format!("{}/browse/{key}", cfg.base_url));
        created.push(TrackerLink {
            id: generate_tracker_link_id(),
            entity_id,
            provider: TrackerProvider::Markdown,
            ticket_key: key,
            title: ticket.title.clone(),
            url,
            layer: ticket.layer.clone(),
            status: TrackerTicketStatus::Todo,
            created_at: now,
            updated_at: now,
        });
    }
    Ok(created)
}

async fn pull_linear_statuses(
    client: &Client,
    cfg: &LinearConfig,
    links: &mut [TrackerLink],
) -> Result<(usize, usize), ServerError> {
    let now = Utc::now();
    let mut checked = 0_usize;
    let mut updated = 0_usize;

    for link in links.iter_mut() {
        if link.provider != TrackerProvider::Linear {
            continue;
        }
        checked += 1;
        let data = linear_graphql(
            client,
            cfg,
            LINEAR_ISSUE_STATUS_QUERY,
            Some(json!({ "id": link.ticket_key })),
        )
        .await?;
        let issue = &data["data"]["issue"];
        if issue.is_null() {
            continue;
        }
        let next_status = map_linear_status(
            issue["state"]["type"].as_str(),
            issue["state"]["name"].as_str(),
        );
        let next_url = issue["url"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let mut changed = false;
        if link.status != next_status {
            link.status = next_status;
            changed = true;
        }
        if next_url.is_some() && link.url != next_url {
            link.url = next_url;
            changed = true;
        }
        if changed {
            link.updated_at = now;
            updated += 1;
        }
    }
    Ok((checked, updated))
}

async fn pull_github_statuses(
    client: &Client,
    cfg: &GithubConfig,
    links: &mut [TrackerLink],
) -> Result<(usize, usize), ServerError> {
    let now = Utc::now();
    let mut checked = 0_usize;
    let mut updated = 0_usize;

    for link in links.iter_mut() {
        let Some(number) = parse_github_issue_number(link) else {
            continue;
        };
        checked += 1;
        let endpoint = format!(
            "{}/repos/{}/{}/issues/{number}",
            cfg.api_base_url, cfg.owner, cfg.repo
        );
        let resp = client
            .get(&endpoint)
            .bearer_auth(&cfg.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(|err| upstream_error(TrackerSyncProvider::Github, err.to_string()))?;
        let issue = read_json_response(TrackerSyncProvider::Github, resp).await?;
        let next_status = map_github_status(
            issue["state"].as_str(),
            issue["state_reason"].as_str(),
            issue["labels"].as_array().map(Vec::as_slice),
            link.status,
        );
        let next_url = issue["html_url"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let mut changed = false;
        if link.status != next_status {
            link.status = next_status;
            changed = true;
        }
        if next_url.is_some() && link.url != next_url {
            link.url = next_url;
            changed = true;
        }
        if changed {
            link.updated_at = now;
            updated += 1;
        }
    }
    Ok((checked, updated))
}

async fn pull_jira_statuses(
    client: &Client,
    cfg: &JiraConfig,
    links: &mut [TrackerLink],
) -> Result<(usize, usize), ServerError> {
    let now = Utc::now();
    let mut checked = 0_usize;
    let mut updated = 0_usize;

    for link in links.iter_mut() {
        if !is_jira_link(link) {
            continue;
        }
        let key = link.ticket_key.trim();
        if !is_valid_jira_key_segment(key) {
            continue;
        }
        checked += 1;
        let endpoint = format!("{}/rest/api/3/issue/{key}?fields=status", cfg.base_url);
        let resp = client
            .get(&endpoint)
            .basic_auth(&cfg.email, Some(&cfg.api_token))
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|err| upstream_error(TrackerSyncProvider::Jira, err.to_string()))?;
        let issue = read_json_response(TrackerSyncProvider::Jira, resp).await?;
        let next_status = map_jira_status(
            issue["fields"]["status"]["statusCategory"]["key"].as_str(),
            issue["fields"]["status"]["name"].as_str(),
        );
        if link.status != next_status {
            link.status = next_status;
            link.updated_at = now;
            updated += 1;
        }
    }
    Ok((checked, updated))
}

/// `GET /api/tracker/providers` — lists supported tracker adapters and their live availability.
pub async fn list_tracker_providers(
    State(state): State<Arc<AppState>>,
) -> Json<Vec<TrackerProviderInfo>> {
    let items = TrackerSyncProvider::ALL
        .into_iter()
        .map(|provider| {
            let token_configured = is_token_configured(provider);
            let live_write_available =
                compute_live_write_available(provider, state.offline, state.no_ai);
            let notice = if live_write_available {
                None
            } else {
                live_refusal_notice(
                    provider,
                    "Écriture",
                    state.offline,
                    state.no_ai,
                    token_configured,
                )
            };
            TrackerProviderInfo {
                id: provider.as_str(),
                label: provider.display_name(),
                token_env_var: provider.token_env_var(),
                token_configured,
                offline: state.offline,
                no_ai: state.no_ai,
                supports_dry_run: true,
                default_dry_run: true,
                live_write_available,
                notice,
            }
        })
        .collect();
    Json(items)
}

/// `POST /api/tracker/sync` — computes a provider-specific sync plan (`dry_run: true` by default)
/// and, when `dry_run: false` and live credentials are allowed, creates missing issues remotely,
/// persists the returned [`TrackerLink`]s, reloads the graph, and emits `GraphUpdated`.
pub async fn post_tracker_sync(
    State(state): State<Arc<AppState>>,
    Json(req): Json<TrackerSyncRequest>,
) -> Result<Json<TrackerSyncResponse>, ServerError> {
    let provider = TrackerSyncProvider::from_str(&req.provider)
        .map_err(|err| ServerError::BadRequest(err.to_string()))?;

    let (bundle, existing_links_file) = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        (guard.compile_product_spec(), guard.tracker_links().clone())
    };

    let adapter = tracker_adapter(provider);
    let payload = adapter.export_payload(&bundle)?;
    let dry_plan = adapter.build_sync_plan(&bundle, &existing_links_file.links, true);

    if req.dry_run {
        return Ok(Json(TrackerSyncResponse {
            plan: dry_plan,
            payload,
            live_executed: false,
            live_refused: false,
            created_links: Vec::new(),
            notice: None,
        }));
    }

    let token_configured = is_token_configured(provider);
    if let Some(notice) = live_refusal_notice(
        provider,
        "Écriture",
        state.offline,
        state.no_ai,
        token_configured,
    ) {
        return Ok(Json(TrackerSyncResponse {
            plan: dry_plan,
            payload,
            live_executed: false,
            live_refused: true,
            created_links: Vec::new(),
            notice: Some(notice),
        }));
    }

    let client = build_tracker_http_client()?;
    let created_links = match provider {
        TrackerSyncProvider::Linear => {
            let cfg = resolve_linear_config()?;
            push_linear_tickets(&client, &cfg, &dry_plan.to_create).await?
        }
        TrackerSyncProvider::Github => {
            let cfg = resolve_github_config(state.store.repo_root())?;
            push_github_tickets(&client, &cfg, &dry_plan.to_create).await?
        }
        TrackerSyncProvider::Jira => {
            let cfg = resolve_jira_config()?;
            push_jira_tickets(&client, &cfg, &dry_plan.to_create).await?
        }
    };

    if !created_links.is_empty() {
        let mut updated_file: TrackerLinksFile = {
            let guard = state
                .graph
                .read()
                .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
            guard.tracker_links().clone()
        };
        updated_file.links.extend(created_links.clone());
        state.store.save_tracker_links(&updated_file)?;
        state.reload_graph()?;
        state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    }

    let live_plan = adapter.build_sync_plan(&bundle, &existing_links_file.links, false);
    let notice = if created_links.is_empty() {
        Some(format!(
            "Aucun nouveau ticket à créer dans {}.",
            provider.display_name()
        ))
    } else {
        Some(format!(
            "{} ticket(s) créé(s) dans {} et enregistré(s) dans `.routeloom/tracker/links.toml`.",
            created_links.len(),
            provider.display_name()
        ))
    };

    Ok(Json(TrackerSyncResponse {
        plan: live_plan,
        payload,
        live_executed: true,
        live_refused: false,
        created_links,
        notice,
    }))
}

/// `POST /api/tracker/pull` — pulls live ticket statuses for linked items from an external tracker,
/// updates `.routeloom/tracker/links.toml`, reloads the graph, and emits `GraphUpdated`.
pub async fn post_tracker_pull(
    State(state): State<Arc<AppState>>,
    Json(req): Json<TrackerPullRequest>,
) -> Result<Json<TrackerPullResponse>, ServerError> {
    let provider = TrackerSyncProvider::from_str(&req.provider)
        .map_err(|err| ServerError::BadRequest(err.to_string()))?;

    let mut links_file = {
        let guard = state
            .graph
            .read()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        guard.tracker_links().clone()
    };

    let token_configured = is_token_configured(provider);
    if let Some(notice) = live_refusal_notice(
        provider,
        "Lecture",
        state.offline,
        state.no_ai,
        token_configured,
    ) {
        return Ok(Json(TrackerPullResponse {
            provider,
            updated_count: 0,
            checked_count: 0,
            links: links_file.links,
            live_executed: false,
            live_refused: true,
            notice: Some(notice),
        }));
    }

    let client = build_tracker_http_client()?;
    let (checked_count, updated_count) = match provider {
        TrackerSyncProvider::Linear => {
            let cfg = resolve_linear_config()?;
            pull_linear_statuses(&client, &cfg, &mut links_file.links).await?
        }
        TrackerSyncProvider::Github => {
            let cfg = resolve_github_config(state.store.repo_root())?;
            pull_github_statuses(&client, &cfg, &mut links_file.links).await?
        }
        TrackerSyncProvider::Jira => {
            let cfg = resolve_jira_config()?;
            pull_jira_statuses(&client, &cfg, &mut links_file.links).await?
        }
    };

    if updated_count > 0 {
        state.store.save_tracker_links(&links_file)?;
        state.reload_graph()?;
        state.emit_event(|seq| DaemonEvent::GraphUpdated { seq });
    }

    let notice = Some(format!(
        "{checked_count} lien(s) vérifié(s) dans {}, {updated_count} statut(s) mis à jour.",
        provider.display_name()
    ));

    Ok(Json(TrackerPullResponse {
        provider,
        updated_count,
        checked_count,
        links: links_file.links,
        live_executed: true,
        live_refused: false,
        notice,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_owner_repo_remotes() {
        assert_eq!(
            parse_github_remote_url("https://github.com/acme/webapp.git"),
            Some(("acme".to_owned(), "webapp".to_owned()))
        );
        assert_eq!(
            parse_github_remote_url("git@github.com:acme/webapp.git"),
            Some(("acme".to_owned(), "webapp".to_owned()))
        );
        assert_eq!(
            parse_github_remote_url("ssh://git@github.com/acme/webapp"),
            Some(("acme".to_owned(), "webapp".to_owned()))
        );
        assert_eq!(parse_github_remote_url("not-a-url"), None);
    }

    #[test]
    fn validates_tracker_url_ssrf_rules() {
        assert!(validate_tracker_url("https://api.linear.app/graphql", "Linear").is_ok());
        assert!(validate_tracker_url("http://127.0.0.1:4000/graphql", "Linear").is_ok());
        assert!(validate_tracker_url("http://localhost:4000", "GitHub").is_ok());
        assert!(validate_tracker_url("http://api.linear.app/graphql", "Linear").is_err());
        assert!(validate_tracker_url("http://169.254.169.254/latest", "Jira").is_err());
        assert!(validate_tracker_url("https://metadata.google.internal", "Jira").is_err());
        assert!(validate_tracker_url("https://user:pass@jira.example.com", "Jira").is_err());
    }

    #[test]
    fn maps_provider_statuses_deterministically() {
        assert_eq!(
            map_linear_status(Some("completed"), None),
            TrackerTicketStatus::Done
        );
        assert_eq!(
            map_linear_status(Some("started"), None),
            TrackerTicketStatus::InProgress
        );
        assert_eq!(
            map_linear_status(Some("canceled"), None),
            TrackerTicketStatus::Canceled
        );
        assert_eq!(
            map_linear_status(Some("backlog"), None),
            TrackerTicketStatus::Todo
        );
        assert_eq!(
            map_github_status(Some("closed"), None, None, TrackerTicketStatus::Todo),
            TrackerTicketStatus::Done
        );
        assert_eq!(
            map_github_status(
                Some("closed"),
                Some("not_planned"),
                None,
                TrackerTicketStatus::Todo
            ),
            TrackerTicketStatus::Canceled
        );
        assert_eq!(
            map_jira_status(Some("done"), Some("Done")),
            TrackerTicketStatus::Done
        );
        assert_eq!(
            map_jira_status(Some("indeterminate"), Some("In Progress")),
            TrackerTicketStatus::InProgress
        );
        assert_eq!(
            map_jira_status(Some("new"), Some("Won't Do")),
            TrackerTicketStatus::Canceled
        );
    }
}
