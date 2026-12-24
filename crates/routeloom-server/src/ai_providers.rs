//! Safe, opt-in BYO-AI provider adapters implementing [`AiProviderPort`].
//!
//! Supports:
//! - [`OpenAiCompatibleProvider`] (`OpenRouter`, `OpenAI`, `Ollama`, `vLLM` over HTTPS `rustls-tls`
//!   or loopback HTTP),
//! - [`AnthropicProvider`] (`https://api.anthropic.com/v1/messages` over HTTPS `rustls-tls` or
//!   loopback HTTP for testing),
//! - [`CliRunnerProvider`] (direct subprocess execution with `.env_clear()`, minimal `PATH`/`HOME`,
//!   no shell).
//!
//! All outbound or subprocess calls are strictly refused whenever the daemon is configured with
//! `offline` or `no_ai`, and strict SSRF protections block metadata/link-local addresses and
//! disable HTTP redirects.

use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use reqwest::redirect::Policy;
use reqwest::Client;
use routeloom_ports::{AiProviderPort, AiRequest, AiResponse, PortError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::ServerError;

/// Default timeout for subprocess CLI runners (`60 s`).
pub const DEFAULT_CLI_TIMEOUT: Duration = Duration::from_secs(60);

/// Default timeout for AI HTTP calls (`60 s`).
pub const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(60);

/// Default Anthropic Messages API base URL.
pub const DEFAULT_ANTHROPIC_BASE_URL: &str = "https://api.anthropic.com";

/// Default Anthropic API version header sent on every Messages request.
pub const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Default Anthropic API key environment variable name.
pub const DEFAULT_ANTHROPIC_API_KEY_ENV: &str = "ANTHROPIC_API_KEY";

/// Maximum allowed length for a CLI binary name.
const MAX_CLI_BINARY_LEN: usize = 64;

/// Maximum allowed length for an environment variable name.
const MAX_ENV_VAR_NAME_LEN: usize = 128;

/// Maximum response body size read from an HTTP AI endpoint (`4 MiB`).
pub const MAX_HTTP_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

/// Polling interval while waiting for a subprocess to finish within timeout.
const CLI_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Default minimal `PATH` used when the host environment lacks one.
const FALLBACK_SAFE_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// Known shell interpreters rejected from direct CLI runner execution.
const BLOCKED_SHELL_BINARIES: &[&str] = &[
    "sh",
    "bash",
    "dash",
    "zsh",
    "fish",
    "ksh",
    "csh",
    "tcsh",
    "cmd",
    "cmd.exe",
    "powershell",
    "powershell.exe",
    "pwsh",
    "pwsh.exe",
];

/// Cloud metadata hostnames always rejected for outbound AI requests.
const BLOCKED_METADATA_HOSTS: &[&str] = &[
    "169.254.169.254",
    "metadata.google.internal",
    "metadata.goog",
    "metadata",
];

/// Guard enforcing `--offline` and `--no-ai` before any AI provider executes.
pub fn ensure_ai_allowed(offline: bool, no_ai: bool) -> Result<(), PortError> {
    if offline {
        return Err(PortError::Scanner(
            "BYO-AI provider blocked: daemon is running in --offline mode".to_owned(),
        ));
    }
    if no_ai {
        return Err(PortError::Scanner(
            "BYO-AI provider blocked: daemon is running in --no-ai mode".to_owned(),
        ));
    }
    Ok(())
}

/// Builds a hardened `reqwest` HTTP client backed by `rustls-tls` with redirects disabled.
pub fn build_http_client(timeout: Duration) -> Result<Client, PortError> {
    Client::builder()
        .redirect(Policy::none())
        .timeout(timeout)
        .connect_timeout(timeout.min(Duration::from_secs(15)))
        .user_agent(concat!("routeloom/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|err| PortError::Scanner(format!("failed to initialize TLS HTTP client: {err}")))
}

/// Reads an HTTP response body enforcing [`MAX_HTTP_RESPONSE_BYTES`].
pub async fn read_bounded_body(mut resp: reqwest::Response) -> Result<String, PortError> {
    if let Some(len) = resp.content_length() {
        if len > MAX_HTTP_RESPONSE_BYTES as u64 {
            return Err(PortError::Scanner(format!(
                "HTTP response exceeded {MAX_HTTP_RESPONSE_BYTES} bytes"
            )));
        }
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|err| PortError::Scanner(format!("HTTP read failed: {err}")))?
    {
        if buf.len().saturating_add(chunk.len()) > MAX_HTTP_RESPONSE_BYTES {
            return Err(PortError::Scanner(format!(
                "HTTP response exceeded {MAX_HTTP_RESPONSE_BYTES} bytes"
            )));
        }
        buf.extend_from_slice(&chunk);
    }
    String::from_utf8(buf)
        .map_err(|err| PortError::Scanner(format!("HTTP response was not UTF-8: {err}")))
}

fn run_async_in_sync<F, T>(future: F) -> Result<T, PortError>
where
    F: std::future::Future<Output = Result<T, PortError>> + Send + 'static,
    T: Send + 'static,
{
    let handle = thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|err| PortError::Scanner(format!("failed to build tokio runtime: {err}")))?;
        rt.block_on(future)
    });
    handle
        .join()
        .map_err(|_| PortError::Scanner("AI provider worker thread panicked".to_owned()))?
}

/// Supported BYO-AI provider kinds stored off-repo in `ai-config.json`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProviderKind {
    OpenaiCompatible,
    Anthropic,
    Cli,
    #[default]
    None,
}

/// Sanitized BYO-AI configuration stored strictly outside the target Git repository.
///
/// Raw API keys are **never** stored here; only the name of the environment variable holding the
/// secret is persisted (`api_key_env`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredAiConfig {
    #[serde(default)]
    pub provider_kind: AiProviderKind,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub api_key_env: Option<String>,
    #[serde(default)]
    pub cli_binary: Option<String>,
    #[serde(default)]
    pub cli_args: Vec<String>,
}

fn clean_opt(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

impl StoredAiConfig {
    /// Validates and normalizes the configuration without exposing or storing secret values.
    pub fn validate_and_normalize(&self) -> Result<Self, ServerError> {
        let mut normalized = Self {
            provider_kind: self.provider_kind,
            base_url: clean_opt(self.base_url.as_deref()),
            model: clean_opt(self.model.as_deref()),
            api_key_env: clean_opt(self.api_key_env.as_deref()),
            cli_binary: clean_opt(self.cli_binary.as_deref()),
            cli_args: self
                .cli_args
                .iter()
                .map(|a| a.trim().to_owned())
                .filter(|a| !a.is_empty())
                .collect(),
        };

        if let Some(env_name) = normalized.api_key_env.as_deref() {
            validate_env_var_name(env_name).map_err(|e| ServerError::BadRequest(e.to_string()))?;
        }

        match normalized.provider_kind {
            AiProviderKind::None => Ok(normalized),
            AiProviderKind::OpenaiCompatible => {
                let base_url = normalized.base_url.clone().ok_or_else(|| {
                    ServerError::BadRequest(
                        "base_url is required for provider_kind=openai_compatible".to_owned(),
                    )
                })?;
                let model = normalized.model.clone().ok_or_else(|| {
                    ServerError::BadRequest(
                        "model is required for provider_kind=openai_compatible".to_owned(),
                    )
                })?;
                let cfg = OpenAiCompatibleConfig {
                    base_url,
                    model,
                    api_key_env: normalized.api_key_env.clone(),
                };
                validate_openai_config(&cfg).map_err(|e| ServerError::BadRequest(e.to_string()))?;
                Ok(normalized)
            }
            AiProviderKind::Anthropic => {
                if normalized.base_url.is_none() {
                    normalized.base_url = Some(DEFAULT_ANTHROPIC_BASE_URL.to_owned());
                }
                if normalized.api_key_env.is_none() {
                    normalized.api_key_env = Some(DEFAULT_ANTHROPIC_API_KEY_ENV.to_owned());
                }
                let base_url = normalized.base_url.clone().unwrap_or_default();
                let model = normalized.model.clone().ok_or_else(|| {
                    ServerError::BadRequest(
                        "model is required for provider_kind=anthropic".to_owned(),
                    )
                })?;
                let cfg = AnthropicConfig {
                    base_url,
                    model,
                    api_key_env: normalized.api_key_env.clone(),
                };
                validate_anthropic_config(&cfg)
                    .map_err(|e| ServerError::BadRequest(e.to_string()))?;
                Ok(normalized)
            }
            AiProviderKind::Cli => {
                let binary = normalized.cli_binary.clone().ok_or_else(|| {
                    ServerError::BadRequest(
                        "cli_binary is required for provider_kind=cli".to_owned(),
                    )
                })?;
                let cfg = CliRunnerConfig {
                    binary,
                    args: normalized.cli_args.clone(),
                };
                validate_cli_runner_config(&cfg)
                    .map_err(|e| ServerError::BadRequest(e.to_string()))?;
                Ok(normalized)
            }
        }
    }

    /// Returns whether the referenced API key environment variable is currently set and non-empty.
    /// Never returns the secret value itself.
    #[must_use]
    pub fn api_key_present(&self) -> bool {
        match self.provider_kind {
            AiProviderKind::OpenaiCompatible => {
                read_env_secret(self.api_key_env.as_deref()).is_some()
            }
            AiProviderKind::Anthropic => {
                let env_name = self
                    .api_key_env
                    .as_deref()
                    .unwrap_or(DEFAULT_ANTHROPIC_API_KEY_ENV);
                read_env_secret(Some(env_name)).is_some()
            }
            AiProviderKind::Cli | AiProviderKind::None => false,
        }
    }

    /// Builds a concrete runtime provider from this configuration, if configured.
    pub fn build_provider(
        &self,
        offline: bool,
        no_ai: bool,
    ) -> Result<Option<ConfiguredAiProvider>, PortError> {
        match self.provider_kind {
            AiProviderKind::None => Ok(None),
            AiProviderKind::OpenaiCompatible => {
                let base_url = self.base_url.clone().ok_or_else(|| {
                    PortError::Scanner("AI base_url is not configured".to_owned())
                })?;
                let model = self
                    .model
                    .clone()
                    .ok_or_else(|| PortError::Scanner("AI model is not configured".to_owned()))?;
                let provider = OpenAiCompatibleProvider::new(
                    OpenAiCompatibleConfig {
                        base_url,
                        model,
                        api_key_env: self.api_key_env.clone(),
                    },
                    offline,
                    no_ai,
                )?;
                Ok(Some(ConfiguredAiProvider::OpenAiCompatible(provider)))
            }
            AiProviderKind::Anthropic => {
                let base_url = self
                    .base_url
                    .clone()
                    .unwrap_or_else(|| DEFAULT_ANTHROPIC_BASE_URL.to_owned());
                let model = self
                    .model
                    .clone()
                    .ok_or_else(|| PortError::Scanner("AI model is not configured".to_owned()))?;
                let api_key_env = self
                    .api_key_env
                    .clone()
                    .or_else(|| Some(DEFAULT_ANTHROPIC_API_KEY_ENV.to_owned()));
                let provider = AnthropicProvider::new(
                    AnthropicConfig {
                        base_url,
                        model,
                        api_key_env,
                    },
                    offline,
                    no_ai,
                )?;
                Ok(Some(ConfiguredAiProvider::Anthropic(provider)))
            }
            AiProviderKind::Cli => {
                let binary = self.cli_binary.clone().ok_or_else(|| {
                    PortError::Scanner("CLI runner binary is not configured".to_owned())
                })?;
                let provider = CliRunnerProvider::new(
                    CliRunnerConfig {
                        binary,
                        args: self.cli_args.clone(),
                    },
                    offline,
                    no_ai,
                )?;
                Ok(Some(ConfiguredAiProvider::Cli(provider)))
            }
        }
    }
}

/// Off-repo persistence for [`StoredAiConfig`] (`preview_profiles.repo_dir()/ai-config.json`).
pub struct AiConfigStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl AiConfigStore {
    /// Opens the AI config file inside the off-repo `base_dir`.
    #[must_use]
    pub fn new_at(base_dir: &Path) -> Self {
        Self {
            path: base_dir.join("ai-config.json"),
            lock: Mutex::new(()),
        }
    }

    /// Returns the off-repo file path backing this store.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads saved AI config, returning [`StoredAiConfig::default`] if absent or unreadable.
    #[must_use]
    pub fn load(&self) -> StoredAiConfig {
        let Ok(_guard) = self.lock.lock() else {
            return StoredAiConfig::default();
        };
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|raw| serde_json::from_str::<StoredAiConfig>(&raw).ok())
            .unwrap_or_default()
    }

    /// Validates and atomically persists the sanitized config outside Git.
    pub fn save(&self, config: &StoredAiConfig) -> Result<StoredAiConfig, ServerError> {
        let normalized = config.validate_and_normalize()?;
        let _guard = self
            .lock
            .lock()
            .map_err(|_| ServerError::Conflict("ai-config lock poisoned".to_owned()))?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|err| ServerError::Conflict(err.to_string()))?;
        }
        let body = serde_json::to_string_pretty(&normalized)
            .map_err(|err| ServerError::Conflict(err.to_string()))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, format!("{body}\n"))
            .map_err(|err| ServerError::Conflict(err.to_string()))?;
        fs::rename(&tmp, &self.path).map_err(|err| ServerError::Conflict(err.to_string()))?;
        Ok(normalized)
    }
}

/// Runtime wrapper over any configured BYO-AI adapter.
pub enum ConfiguredAiProvider {
    OpenAiCompatible(OpenAiCompatibleProvider),
    Anthropic(AnthropicProvider),
    Cli(CliRunnerProvider),
}

impl ConfiguredAiProvider {
    /// Returns the stable provider identifier.
    #[must_use]
    pub const fn provider_name(&self) -> &'static str {
        match self {
            Self::OpenAiCompatible(_) => "openai-compatible",
            Self::Anthropic(_) => "anthropic",
            Self::Cli(_) => "cli-runner",
        }
    }

    /// Returns the configured model name if applicable.
    #[must_use]
    pub fn model(&self) -> Option<&str> {
        match self {
            Self::OpenAiCompatible(p) => Some(p.config.model.as_str()),
            Self::Anthropic(p) => Some(p.config.model.as_str()),
            Self::Cli(_) => None,
        }
    }

    /// Executes the completion request asynchronously without blocking the Tokio runtime.
    pub async fn complete_async(&self, req: &AiRequest) -> Result<AiResponse, PortError> {
        match self {
            Self::OpenAiCompatible(p) => p.complete_async(req).await,
            Self::Anthropic(p) => p.complete_async(req).await,
            Self::Cli(p) => p.complete_async(req).await,
        }
    }
}

impl AiProviderPort for ConfiguredAiProvider {
    fn name(&self) -> &str {
        self.provider_name()
    }

    fn complete(&self, req: &AiRequest) -> Result<AiResponse, PortError> {
        match self {
            Self::OpenAiCompatible(p) => p.complete(req),
            Self::Anthropic(p) => p.complete(req),
            Self::Cli(p) => p.complete(req),
        }
    }
}

fn read_env_secret(env_name: Option<&str>) -> Option<String> {
    env_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .and_then(|name| std::env::var(name).ok())
        .filter(|val| !val.trim().is_empty())
}

/// Configuration for an OpenAI-compatible endpoint (Ollama/vLLM loopback or HTTPS `SaaS`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenAiCompatibleConfig {
    pub base_url: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
}

/// Configuration for the Anthropic Messages API (`https://api.anthropic.com/v1/messages`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnthropicConfig {
    #[serde(default = "default_anthropic_base_url")]
    pub base_url: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
}

fn default_anthropic_base_url() -> String {
    DEFAULT_ANTHROPIC_BASE_URL.to_owned()
}

/// Parsed and security-validated base URL for remote HTTPS or loopback HTTP AI endpoints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedBaseUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub path_prefix: String,
    pub is_loopback: bool,
}

impl ValidatedBaseUrl {
    #[must_use]
    pub fn is_https(&self) -> bool {
        self.scheme == "https"
    }

    /// Reconstructs the normalized origin (`scheme://host[:port]`).
    #[must_use]
    pub fn origin_url(&self) -> String {
        let host_fmt = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let default_port = if self.scheme == "https" { 443 } else { 80 };
        if self.port == default_port {
            format!("{}://{host_fmt}", self.scheme)
        } else {
            format!("{}://{host_fmt}:{}", self.scheme, self.port)
        }
    }

    /// Full target URL for OpenAI-compatible `/chat/completions`.
    #[must_use]
    pub fn chat_completions_url(&self) -> String {
        let prefix = if self.path_prefix.is_empty() {
            "/v1"
        } else {
            self.path_prefix.as_str()
        };
        format!("{}{prefix}/chat/completions", self.origin_url())
    }

    /// Full target URL for Anthropic `/v1/messages`.
    #[must_use]
    pub fn anthropic_messages_url(&self) -> String {
        let path = if self.path_prefix.is_empty() {
            "/v1/messages".to_owned()
        } else if self.path_prefix.ends_with("/v1") {
            format!("{}/messages", self.path_prefix)
        } else {
            format!("{}/v1/messages", self.path_prefix)
        };
        format!("{}{path}", self.origin_url())
    }
}

/// Validates an OpenAI-compatible or Anthropic base URL.
///
/// - Accepts `https://` for remote providers (e.g. `OpenRouter`, `OpenAI`, `Anthropic`) while
///   blocking private/link-local cloud metadata targets (`169.254.169.254`, `fe80::`,
///   `fd00:ec2::254`, etc.).
/// - Accepts `http://` strictly for loopback hosts (`127.0.0.1`, `localhost`, `::1`)
///   so local `Ollama` / `vLLM` servers and integration tests work safely.
pub fn validate_openai_base_url(raw: &str) -> Result<ValidatedBaseUrl, PortError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(PortError::Scanner("AI base_url cannot be empty".to_owned()));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(PortError::Scanner(
            "AI base_url must not contain whitespace or control characters".to_owned(),
        ));
    }

    let Some((raw_scheme, rest)) = trimmed.split_once("://") else {
        return Err(PortError::Scanner(
            "AI base_url must include an http:// or https:// scheme".to_owned(),
        ));
    };
    let scheme = raw_scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(PortError::Scanner(format!(
            "unsupported AI base_url scheme `{scheme}`: only http and https are allowed"
        )));
    }

    if rest.contains('?') || rest.contains('#') {
        return Err(PortError::Scanner(
            "AI base_url must not include query strings or fragments".to_owned(),
        ));
    }

    let (authority, path_prefix) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].trim_end_matches('/').to_owned()),
        None => (rest, String::new()),
    };
    if authority.is_empty() {
        return Err(PortError::Scanner(
            "AI base_url is missing a host".to_owned(),
        ));
    }
    if authority.contains('@') {
        return Err(PortError::Scanner(
            "AI base_url must not contain embedded credentials".to_owned(),
        ));
    }

    let (host, explicit_port) = parse_authority(authority)?;
    let default_port = if scheme == "https" { 443 } else { 80 };
    let port = explicit_port.unwrap_or(default_port);

    let lower_host = host.to_ascii_lowercase();
    if BLOCKED_METADATA_HOSTS.contains(&lower_host.as_str()) {
        return Err(PortError::Scanner(format!(
            "AI base_url host `{host}` is blocked (metadata endpoint)"
        )));
    }

    let parsed_ip = lower_host.parse::<IpAddr>().ok();
    if let Some(ip) = parsed_ip {
        if is_blocked_ip(ip) {
            return Err(PortError::Scanner(format!(
                "AI base_url IP `{ip}` is blocked (link-local/metadata/reserved address)"
            )));
        }
    }

    let is_loopback = lower_host == "localhost"
        || parsed_ip.is_some_and(|ip| match ip {
            IpAddr::V4(v4) => v4.is_loopback(),
            IpAddr::V6(v6) => {
                v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
            }
        });

    if scheme == "http" && !is_loopback {
        return Err(PortError::Scanner(format!(
            "plain http:// AI base_url is only allowed for loopback hosts (localhost, 127.0.0.1, ::1), got `{host}`"
        )));
    }

    Ok(ValidatedBaseUrl {
        scheme,
        host: lower_host,
        port,
        path_prefix,
        is_loopback,
    })
}

async fn ensure_dns_safe(validated: &ValidatedBaseUrl) -> Result<(), PortError> {
    if validated.host.parse::<IpAddr>().is_ok() {
        return Ok(());
    }
    let addrs = tokio::net::lookup_host((validated.host.as_str(), validated.port))
        .await
        .map_err(|err| {
            PortError::Scanner(format!(
                "failed to resolve AI host `{}`: {err}",
                validated.host
            ))
        })?;
    for addr in addrs {
        let ip = addr.ip();
        if is_blocked_ip(ip) {
            return Err(PortError::Scanner(format!(
                "AI host `{}` resolved to blocked IP `{ip}`",
                validated.host
            )));
        }
        if validated.scheme == "http" && !is_loopback_ip(ip) {
            return Err(PortError::Scanner(format!(
                "plain http:// AI host `{}` resolved to non-loopback IP `{ip}`",
                validated.host
            )));
        }
    }
    Ok(())
}

fn is_loopback_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => {
            v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
    }
}

fn parse_authority(authority: &str) -> Result<(String, Option<u16>), PortError> {
    if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ipv6_host, tail)) = after_open.split_once(']') else {
            return Err(PortError::Scanner(
                "invalid IPv6 literal in AI base_url".to_owned(),
            ));
        };
        if ipv6_host.parse::<Ipv6Addr>().is_err() {
            return Err(PortError::Scanner(format!(
                "invalid IPv6 host `{ipv6_host}` in AI base_url"
            )));
        }
        let port = if tail.is_empty() {
            None
        } else if let Some(port_str) = tail.strip_prefix(':') {
            Some(parse_port(port_str)?)
        } else {
            return Err(PortError::Scanner(
                "invalid trailing characters after IPv6 host in AI base_url".to_owned(),
            ));
        };
        return Ok((ipv6_host.to_owned(), port));
    }

    if let Some((host, port_str)) = authority.rsplit_once(':') {
        if host.contains(':') {
            return Err(PortError::Scanner(
                "IPv6 hosts in AI base_url must be enclosed in brackets".to_owned(),
            ));
        }
        if host.is_empty() {
            return Err(PortError::Scanner(
                "AI base_url is missing a host".to_owned(),
            ));
        }
        return Ok((host.to_owned(), Some(parse_port(port_str)?)));
    }

    Ok((authority.to_owned(), None))
}

fn parse_port(raw: &str) -> Result<u16, PortError> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(PortError::Scanner(format!(
            "invalid port `{raw}` in AI base_url"
        )));
    }
    let port: u16 = raw
        .parse()
        .map_err(|_| PortError::Scanner(format!("invalid port `{raw}` in AI base_url")))?;
    if port == 0 {
        return Err(PortError::Scanner(
            "AI base_url port cannot be 0".to_owned(),
        ));
    }
    Ok(port)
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

fn validate_env_var_name(name: &str) -> Result<(), PortError> {
    if name.len() > MAX_ENV_VAR_NAME_LEN {
        return Err(PortError::Scanner(
            "api_key_env name is too long (looks like a raw key instead of an env var name)"
                .to_owned(),
        ));
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(PortError::Scanner(
            "api_key_env name cannot be empty".to_owned(),
        ));
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(PortError::Scanner(format!(
            "invalid api_key_env name `{name}`: must start with a letter or underscore"
        )));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(PortError::Scanner(format!(
            "invalid api_key_env name `{name}`: only [A-Za-z0-9_] allowed (do not paste raw API keys)"
        )));
    }
    Ok(())
}

/// Validates an [`OpenAiCompatibleConfig`] without making any network request.
pub fn validate_openai_config(
    config: &OpenAiCompatibleConfig,
) -> Result<ValidatedBaseUrl, PortError> {
    let validated = validate_openai_base_url(&config.base_url)?;
    if config.model.trim().is_empty() {
        return Err(PortError::Scanner("AI model cannot be empty".to_owned()));
    }
    if let Some(env_name) = config.api_key_env.as_deref() {
        if !env_name.is_empty() {
            validate_env_var_name(env_name)?;
        }
    }
    Ok(validated)
}

/// Validates an [`AnthropicConfig`] without making any network request.
pub fn validate_anthropic_config(config: &AnthropicConfig) -> Result<ValidatedBaseUrl, PortError> {
    let validated = validate_openai_base_url(&config.base_url)?;
    if config.model.trim().is_empty() {
        return Err(PortError::Scanner("AI model cannot be empty".to_owned()));
    }
    if let Some(env_name) = config.api_key_env.as_deref() {
        if !env_name.is_empty() {
            validate_env_var_name(env_name)?;
        }
    }
    Ok(validated)
}

fn extract_openai_text(parsed: &Value) -> Result<String, PortError> {
    let content = &parsed["choices"][0]["message"]["content"];
    if let Some(text) = content.as_str() {
        return Ok(text.to_owned());
    }
    if let Some(parts) = content.as_array() {
        let joined: Vec<&str> = parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect();
        if !joined.is_empty() {
            return Ok(joined.join("\n"));
        }
    }
    Err(PortError::Scanner(
        "AI endpoint JSON response missing choices[0].message.content".to_owned(),
    ))
}

fn extract_anthropic_text(parsed: &Value) -> Result<String, PortError> {
    let Some(blocks) = parsed["content"].as_array() else {
        return Err(PortError::Scanner(
            "Anthropic JSON response missing content array".to_owned(),
        ));
    };
    let parts: Vec<&str> = blocks
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .collect();
    if parts.is_empty() {
        return Err(PortError::Scanner(
            "Anthropic JSON response contained no text content block".to_owned(),
        ));
    }
    Ok(parts.join("\n"))
}

/// Opt-in OpenAI-compatible HTTP/HTTPS (`rustls-tls`) provider adapter.
#[derive(Debug, Clone)]
pub struct OpenAiCompatibleProvider {
    config: OpenAiCompatibleConfig,
    validated_url: ValidatedBaseUrl,
    offline: bool,
    no_ai: bool,
    timeout: Duration,
}

impl OpenAiCompatibleProvider {
    /// Creates a new provider after validating its configuration.
    pub fn new(
        config: OpenAiCompatibleConfig,
        offline: bool,
        no_ai: bool,
    ) -> Result<Self, PortError> {
        let validated_url = validate_openai_config(&config)?;
        Ok(Self {
            config,
            validated_url,
            offline,
            no_ai,
            timeout: DEFAULT_HTTP_TIMEOUT,
        })
    }

    /// Overrides the HTTP timeout.
    #[must_use]
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Returns the validated endpoint descriptor.
    #[must_use]
    pub const fn validated_url(&self) -> &ValidatedBaseUrl {
        &self.validated_url
    }

    fn resolve_api_key(&self) -> Option<String> {
        read_env_secret(self.config.api_key_env.as_deref())
    }

    /// Executes the `/chat/completions` call asynchronously using `reqwest` (`rustls-tls`).
    pub async fn complete_async(&self, req: &AiRequest) -> Result<AiResponse, PortError> {
        ensure_ai_allowed(self.offline, self.no_ai)?;
        let validated = validate_openai_config(&self.config)?;
        ensure_dns_safe(&validated).await?;

        let api_key = self.resolve_api_key();
        if let Some(env_name) = self
            .config
            .api_key_env
            .as_deref()
            .filter(|n| !n.trim().is_empty())
        {
            if api_key.is_none() && !validated.is_loopback {
                return Err(PortError::Scanner(format!(
                    "missing API key: environment variable `{env_name}` is unset or empty"
                )));
            }
        }

        let payload = json!({
            "model": self.config.model,
            "max_tokens": req.max_tokens,
            "messages": [
                { "role": "system", "content": req.system },
                { "role": "user", "content": req.prompt }
            ]
        });

        let client = build_http_client(self.timeout)?;
        let url = validated.chat_completions_url();
        let mut builder = client
            .post(&url)
            .header("content-type", "application/json")
            .json(&payload);
        if let Some(key) = api_key {
            builder = builder.bearer_auth(key);
        }

        let resp = builder
            .send()
            .await
            .map_err(|err| PortError::Scanner(format!("AI HTTP request failed: {err}")))?;
        let status = resp.status();
        let resp_body = read_bounded_body(resp).await?;
        if !status.is_success() {
            return Err(PortError::Scanner(format!(
                "AI endpoint returned HTTP {}: {}",
                status.as_u16(),
                resp_body.trim()
            )));
        }

        let parsed: Value = serde_json::from_str(&resp_body)
            .map_err(|err| PortError::Serialization(err.to_string()))?;
        let text = extract_openai_text(&parsed)?;

        Ok(AiResponse {
            provider: self.name().to_owned(),
            text,
        })
    }
}

impl AiProviderPort for OpenAiCompatibleProvider {
    fn name(&self) -> &'static str {
        "openai-compatible"
    }

    fn complete(&self, req: &AiRequest) -> Result<AiResponse, PortError> {
        ensure_ai_allowed(self.offline, self.no_ai)?;
        let cloned = self.clone();
        let req_cloned = req.clone();
        run_async_in_sync(async move { cloned.complete_async(&req_cloned).await })
    }
}

/// Opt-in Anthropic Messages API provider adapter (`rustls-tls`).
#[derive(Debug, Clone)]
pub struct AnthropicProvider {
    config: AnthropicConfig,
    validated_url: ValidatedBaseUrl,
    offline: bool,
    no_ai: bool,
    timeout: Duration,
}

impl AnthropicProvider {
    /// Creates a new Anthropic provider after validating its configuration.
    pub fn new(config: AnthropicConfig, offline: bool, no_ai: bool) -> Result<Self, PortError> {
        let validated_url = validate_anthropic_config(&config)?;
        Ok(Self {
            config,
            validated_url,
            offline,
            no_ai,
            timeout: DEFAULT_HTTP_TIMEOUT,
        })
    }

    /// Overrides the HTTP timeout.
    #[must_use]
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Returns the validated endpoint descriptor.
    #[must_use]
    pub const fn validated_url(&self) -> &ValidatedBaseUrl {
        &self.validated_url
    }

    fn api_key_env_name(&self) -> &str {
        self.config
            .api_key_env
            .as_deref()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(DEFAULT_ANTHROPIC_API_KEY_ENV)
    }

    /// Executes the Anthropic `/v1/messages` call asynchronously using `reqwest` (`rustls-tls`).
    pub async fn complete_async(&self, req: &AiRequest) -> Result<AiResponse, PortError> {
        ensure_ai_allowed(self.offline, self.no_ai)?;
        let validated = validate_anthropic_config(&self.config)?;
        ensure_dns_safe(&validated).await?;

        let env_name = self.api_key_env_name();
        let api_key = read_env_secret(Some(env_name)).ok_or_else(|| {
            PortError::Scanner(format!(
                "missing API key: environment variable `{env_name}` is unset or empty"
            ))
        })?;

        let payload = json!({
            "model": self.config.model,
            "max_tokens": req.max_tokens.max(1),
            "system": req.system,
            "messages": [
                { "role": "user", "content": req.prompt }
            ]
        });

        let client = build_http_client(self.timeout)?;
        let url = validated.anthropic_messages_url();
        let resp = client
            .post(&url)
            .header("content-type", "application/json")
            .header("x-api-key", api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .json(&payload)
            .send()
            .await
            .map_err(|err| PortError::Scanner(format!("Anthropic HTTP request failed: {err}")))?;

        let status = resp.status();
        let resp_body = read_bounded_body(resp).await?;
        if !status.is_success() {
            return Err(PortError::Scanner(format!(
                "Anthropic endpoint returned HTTP {}: {}",
                status.as_u16(),
                resp_body.trim()
            )));
        }

        let parsed: Value = serde_json::from_str(&resp_body)
            .map_err(|err| PortError::Serialization(err.to_string()))?;
        let text = extract_anthropic_text(&parsed)?;

        Ok(AiResponse {
            provider: self.name().to_owned(),
            text,
        })
    }
}

impl AiProviderPort for AnthropicProvider {
    fn name(&self) -> &'static str {
        "anthropic"
    }

    fn complete(&self, req: &AiRequest) -> Result<AiResponse, PortError> {
        ensure_ai_allowed(self.offline, self.no_ai)?;
        let cloned = self.clone();
        let req_cloned = req.clone();
        run_async_in_sync(async move { cloned.complete_async(&req_cloned).await })
    }
}

/// Configuration for an opt-in local CLI AI runner (executed directly, never via a shell).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliRunnerConfig {
    pub binary: String,
    #[serde(default)]
    pub args: Vec<String>,
}

/// Validates that a CLI runner binary matches `[a-zA-Z0-9._-]+` and rejects shells/traversal.
pub fn validate_cli_runner_config(config: &CliRunnerConfig) -> Result<(), PortError> {
    let bin = config.binary.as_str();
    if bin.is_empty() || bin.len() > MAX_CLI_BINARY_LEN {
        return Err(PortError::Scanner(
            "CLI runner binary name must be 1..=64 ASCII characters".to_owned(),
        ));
    }
    if bin == "." || bin == ".." {
        return Err(PortError::Scanner(format!(
            "CLI runner binary `{bin}` is not allowed"
        )));
    }
    if !bin
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(PortError::Scanner(format!(
            "CLI runner binary `{bin}` must match [a-zA-Z0-9._-]+"
        )));
    }
    if BLOCKED_SHELL_BINARIES.contains(&bin.to_ascii_lowercase().as_str()) {
        return Err(PortError::Scanner(format!(
            "CLI runner binary `{bin}` is blocked: shells are not permitted"
        )));
    }
    for arg in &config.args {
        if arg.contains('\0') {
            return Err(PortError::Scanner(
                "CLI runner arguments must not contain NUL bytes".to_owned(),
            ));
        }
    }
    Ok(())
}

/// Builds a sanitized [`Command`] with `.env_clear()` and only minimal `PATH` / `HOME`.
pub fn build_cli_command(config: &CliRunnerConfig) -> Result<Command, PortError> {
    validate_cli_runner_config(config)?;
    let mut cmd = Command::new(&config.binary);
    cmd.args(&config.args);
    cmd.env_clear();

    let safe_path = std::env::var_os("PATH")
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| OsString::from(FALLBACK_SAFE_PATH));
    cmd.env("PATH", safe_path);

    if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        cmd.env("HOME", home);
    }

    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Ok(cmd)
}

/// Opt-in subprocess CLI runner implementing [`AiProviderPort`] with `.env_clear()` and timeout.
#[derive(Debug, Clone)]
pub struct CliRunnerProvider {
    config: CliRunnerConfig,
    offline: bool,
    no_ai: bool,
    timeout: Duration,
}

impl CliRunnerProvider {
    /// Creates a validated CLI runner provider.
    pub fn new(config: CliRunnerConfig, offline: bool, no_ai: bool) -> Result<Self, PortError> {
        validate_cli_runner_config(&config)?;
        Ok(Self {
            config,
            offline,
            no_ai,
            timeout: DEFAULT_CLI_TIMEOUT,
        })
    }

    /// Overrides the strict execution timeout.
    #[must_use]
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Executes the CLI runner off the async runtime thread pool.
    pub async fn complete_async(&self, req: &AiRequest) -> Result<AiResponse, PortError> {
        ensure_ai_allowed(self.offline, self.no_ai)?;
        let cloned = self.clone();
        let req_cloned = req.clone();
        tokio::task::spawn_blocking(move || cloned.complete(&req_cloned))
            .await
            .map_err(|err| PortError::Scanner(format!("CLI runner task failed: {err}")))?
    }
}

impl AiProviderPort for CliRunnerProvider {
    fn name(&self) -> &'static str {
        "cli-runner"
    }

    fn complete(&self, req: &AiRequest) -> Result<AiResponse, PortError> {
        ensure_ai_allowed(self.offline, self.no_ai)?;
        let mut cmd = build_cli_command(&self.config)?;
        let mut child = cmd.spawn().map_err(|err| {
            PortError::Scanner(format!(
                "failed to spawn CLI runner `{}`: {err}",
                self.config.binary
            ))
        })?;

        if let Some(mut stdin) = child.stdin.take() {
            let input = if req.system.trim().is_empty() {
                req.prompt.clone()
            } else {
                format!("{}\n\n{}", req.system, req.prompt)
            };
            let _ = stdin.write_all(input.as_bytes());
        }

        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if start.elapsed() >= self.timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(PortError::Scanner(format!(
                            "CLI runner `{}` timed out after {:?}",
                            self.config.binary, self.timeout
                        )));
                    }
                    thread::sleep(CLI_POLL_INTERVAL);
                }
                Err(err) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(PortError::Scanner(format!(
                        "failed while waiting for CLI runner `{}`: {err}",
                        self.config.binary
                    )));
                }
            }
        };

        let mut stdout = String::new();
        if let Some(mut out) = child.stdout.take() {
            let _ = out.read_to_string(&mut stdout);
        }
        let mut stderr = String::new();
        if let Some(mut err_stream) = child.stderr.take() {
            let _ = err_stream.read_to_string(&mut stderr);
        }

        if !status.success() {
            return Err(PortError::Scanner(format!(
                "CLI runner `{}` exited with {status}: {}",
                self.config.binary,
                stderr.trim()
            )));
        }

        Ok(AiResponse {
            provider: self.name().to_owned(),
            text: stdout.trim_end().to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn sample_req() -> AiRequest {
        AiRequest {
            system: "You are concise.".to_owned(),
            prompt: "ping".to_owned(),
            max_tokens: 32,
        }
    }

    #[test]
    fn offline_and_no_ai_guards_block_all_providers() {
        let http_cfg = OpenAiCompatibleConfig {
            base_url: "http://127.0.0.1:11434/v1".to_owned(),
            model: "llama3".to_owned(),
            api_key_env: None,
        };
        let anthropic_cfg = AnthropicConfig {
            base_url: "https://api.anthropic.com".to_owned(),
            model: "claude-sonnet-4-20250514".to_owned(),
            api_key_env: Some("ANTHROPIC_API_KEY".to_owned()),
        };
        let cli_cfg = CliRunnerConfig {
            binary: "echo".to_owned(),
            args: vec!["hi".to_owned()],
        };

        for (offline, no_ai) in [(true, false), (false, true), (true, true)] {
            let http = OpenAiCompatibleProvider::new(http_cfg.clone(), offline, no_ai)
                .expect("valid http config");
            assert!(http
                .complete(&sample_req())
                .expect_err("must be blocked")
                .to_string()
                .contains("blocked"));

            let anth = AnthropicProvider::new(anthropic_cfg.clone(), offline, no_ai)
                .expect("valid anthropic config");
            assert!(anth
                .complete(&sample_req())
                .expect_err("must be blocked")
                .to_string()
                .contains("blocked"));

            let cli =
                CliRunnerProvider::new(cli_cfg.clone(), offline, no_ai).expect("valid cli config");
            assert!(cli
                .complete(&sample_req())
                .expect_err("must be blocked")
                .to_string()
                .contains("blocked"));
        }
    }

    #[test]
    fn openai_url_validation_allows_loopback_and_https_and_blocks_metadata_ips() {
        let ollama = validate_openai_base_url("http://127.0.0.1:11434/v1").expect("loopback ok");
        assert!(ollama.is_loopback);
        assert!(!ollama.is_https());
        assert_eq!(ollama.port, 11434);
        assert_eq!(ollama.path_prefix, "/v1");
        assert_eq!(
            ollama.chat_completions_url(),
            "http://127.0.0.1:11434/v1/chat/completions"
        );

        let bare_ollama = validate_openai_base_url("http://127.0.0.1:11434").expect("bare ok");
        assert_eq!(
            bare_ollama.chat_completions_url(),
            "http://127.0.0.1:11434/v1/chat/completions"
        );

        let localhost =
            validate_openai_base_url("http://localhost:8000/v1/").expect("localhost ok");
        assert!(localhost.is_loopback);
        assert_eq!(localhost.path_prefix, "/v1");

        let v6_loopback = validate_openai_base_url("http://[::1]:11434/v1").expect("ipv6 ok");
        assert!(v6_loopback.is_loopback);

        let openrouter =
            validate_openai_base_url("https://openrouter.ai/api/v1").expect("https ok");
        assert!(openrouter.is_https());
        assert!(!openrouter.is_loopback);
        assert_eq!(
            openrouter.chat_completions_url(),
            "https://openrouter.ai/api/v1/chat/completions"
        );

        let anthropic = validate_openai_base_url("https://api.anthropic.com").expect("anth ok");
        assert_eq!(
            anthropic.anthropic_messages_url(),
            "https://api.anthropic.com/v1/messages"
        );
        let anthropic_v1 =
            validate_openai_base_url("https://api.anthropic.com/v1").expect("anth v1 ok");
        assert_eq!(
            anthropic_v1.anthropic_messages_url(),
            "https://api.anthropic.com/v1/messages"
        );

        // Metadata endpoints & non-loopback plain HTTP must fail.
        for bad in [
            "http://169.254.169.254/latest/meta-data",
            "https://169.254.169.254/v1",
            "https://169.254.170.2/v1",
            "https://metadata.google.internal/computeMetadata/v1",
            "https://[fe80::1]/v1",
            "https://[fd00:ec2::254]/v1",
            "https://[::ffff:169.254.169.254]/v1",
            "http://api.openai.com/v1",
            "ftp://127.0.0.1:21/v1",
            "https://user:pass@openrouter.ai/api/v1",
            "https://openrouter.ai/api/v1?key=leak",
        ] {
            assert!(
                validate_openai_base_url(bad).is_err(),
                "expected `{bad}` to be rejected"
            );
        }
    }

    #[test]
    fn cli_runner_validates_binary_and_uses_env_clear() {
        for bad in [
            "",
            "/bin/echo",
            "../bin/echo",
            "echo;id",
            "echo hi",
            "sh",
            "bash",
            "powershell.exe",
            "..",
        ] {
            let cfg = CliRunnerConfig {
                binary: bad.to_owned(),
                args: Vec::new(),
            };
            assert!(
                validate_cli_runner_config(&cfg).is_err(),
                "expected binary `{bad}` to be rejected"
            );
        }

        let cfg = CliRunnerConfig {
            binary: "my-local_ai.cli".to_owned(),
            args: vec!["--model".to_owned(), "small".to_owned()],
        };
        let cmd = build_cli_command(&cfg).expect("valid command");
        let env_keys: BTreeSet<String> = cmd
            .get_envs()
            .filter_map(|(k, v)| v.map(|_| k.to_string_lossy().into_owned()))
            .collect();

        // Only PATH and optional HOME may survive env_clear().
        assert!(env_keys.contains("PATH"));
        for key in &env_keys {
            assert!(
                key == "PATH" || key == "HOME",
                "unexpected env var `{key}` leaked past env_clear()"
            );
        }
        assert!(env_keys.len() <= 2);
    }

    #[test]
    fn cli_runner_rejects_nul_args_and_executes_when_enabled() {
        let nul_cfg = CliRunnerConfig {
            binary: "echo".to_owned(),
            args: vec!["bad\0arg".to_owned()],
        };
        assert!(validate_cli_runner_config(&nul_cfg).is_err());

        let echo_cfg = CliRunnerConfig {
            binary: "echo".to_owned(),
            args: vec!["hello-routeloom".to_owned()],
        };
        let provider = CliRunnerProvider::new(echo_cfg, false, false)
            .expect("provider")
            .with_timeout(Duration::from_secs(5));
        let resp = provider.complete(&sample_req()).expect("echo succeeds");
        assert_eq!(resp.provider, "cli-runner");
        assert_eq!(resp.text, "hello-routeloom");
    }

    #[test]
    fn ai_config_store_roundtrips_off_repo_and_rejects_raw_keys() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = AiConfigStore::new_at(dir.path());
        assert_eq!(store.load().provider_kind, AiProviderKind::None);

        let raw_key_cfg = StoredAiConfig {
            provider_kind: AiProviderKind::OpenaiCompatible,
            base_url: Some("https://api.openai.com/v1".to_owned()),
            model: Some("gpt-4o-mini".to_owned()),
            api_key_env: Some("sk-proj-not-an-env-var".to_owned()),
            cli_binary: None,
            cli_args: Vec::new(),
        };
        assert!(store.save(&raw_key_cfg).is_err());

        let saved = store
            .save(&StoredAiConfig {
                provider_kind: AiProviderKind::Anthropic,
                base_url: None,
                model: Some("claude-sonnet-4-20250514".to_owned()),
                api_key_env: None,
                cli_binary: None,
                cli_args: Vec::new(),
            })
            .expect("save anthropic");
        assert_eq!(saved.base_url.as_deref(), Some(DEFAULT_ANTHROPIC_BASE_URL));
        assert_eq!(
            saved.api_key_env.as_deref(),
            Some(DEFAULT_ANTHROPIC_API_KEY_ENV)
        );
        assert_eq!(store.load(), saved);
    }

    #[test]
    fn build_http_client_initializes_rustls_tls() {
        let client = build_http_client(Duration::from_secs(5)).expect("rustls client builds");
        drop(client);
    }
}
