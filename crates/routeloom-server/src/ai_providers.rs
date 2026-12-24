//! Safe, opt-in BYO-AI provider adapters implementing [`AiProviderPort`].
//!
//! All outbound or subprocess calls are strictly refused whenever the daemon
//! is configured with `offline` or `no_ai`.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use routeloom_ports::{AiProviderPort, AiRequest, AiResponse, PortError};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Default timeout for subprocess CLI runners (`60 s`).
pub const DEFAULT_CLI_TIMEOUT: Duration = Duration::from_secs(60);

/// Default timeout for loopback OpenAI-compatible HTTP calls (`60 s`).
pub const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(60);

/// Maximum allowed length for a CLI binary name.
const MAX_CLI_BINARY_LEN: usize = 64;

/// Maximum response body size read from a loopback HTTP AI endpoint (`4 MiB`).
const MAX_HTTP_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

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

/// Configuration for an OpenAI-compatible endpoint (Ollama/vLLM loopback or HTTPS `SaaS`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenAiCompatibleConfig {
    pub base_url: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
}

/// Parsed and security-validated base URL for [`OpenAiCompatibleConfig`].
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
}

/// Validates an OpenAI-compatible base URL.
///
/// - Accepts `https://` for remote providers (e.g. `OpenRouter`, `OpenAI`) while
///   blocking private/link-local cloud metadata targets (`169.254.169.254`, etc.).
/// - Accepts `http://` strictly for loopback hosts (`127.0.0.1`, `localhost`, `::1`)
///   so local `Ollama` / `vLLM` servers work safely.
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
            "invalid api_key_env name `{name}`: only [A-Za-z0-9_] allowed"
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

/// Opt-in OpenAI-compatible HTTP provider adapter.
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

    /// Overrides the HTTP socket timeout.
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
        self.config
            .api_key_env
            .as_deref()
            .filter(|name| !name.is_empty())
            .and_then(|name| std::env::var(name).ok())
            .filter(|val| !val.trim().is_empty())
    }

    fn post_loopback_chat_completion(&self, body: &str) -> Result<String, PortError> {
        let addr_str = format!("{}:{}", self.validated_url.host, self.validated_url.port);
        let addrs: Vec<SocketAddr> = addr_str
            .to_socket_addrs()
            .map_err(|err| PortError::Scanner(format!("failed to resolve `{addr_str}`: {err}")))?
            .collect();
        let addr = addrs
            .into_iter()
            .find(|a| a.ip().is_loopback())
            .ok_or_else(|| {
                PortError::Scanner(format!(
                    "loopback AI host `{}` did not resolve to a loopback IP",
                    self.validated_url.host
                ))
            })?;

        let mut stream = TcpStream::connect_timeout(&addr, self.timeout)
            .map_err(|err| PortError::Scanner(format!("failed to connect to `{addr}`: {err}")))?;
        let _ = stream.set_read_timeout(Some(self.timeout));
        let _ = stream.set_write_timeout(Some(self.timeout));

        let path = format!("{}/chat/completions", self.validated_url.path_prefix);
        let auth_header = self
            .resolve_api_key()
            .map_or_default(|key| format!("Authorization: Bearer {key}\r\n"));
        let host_header = if self.validated_url.host.contains(':') {
            format!("[{}]:{}", self.validated_url.host, self.validated_url.port)
        } else {
            format!("{}:{}", self.validated_url.host, self.validated_url.port)
        };
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/json\r\n{auth_header}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream
            .write_all(request.as_bytes())
            .map_err(|err| PortError::Scanner(format!("AI HTTP write failed: {err}")))?;

        let mut buf = Vec::new();
        stream
            .take(MAX_HTTP_RESPONSE_BYTES as u64)
            .read_to_end(&mut buf)
            .map_err(|err| PortError::Scanner(format!("AI HTTP read failed: {err}")))?;

        let raw = String::from_utf8(buf)
            .map_err(|err| PortError::Scanner(format!("AI HTTP response was not UTF-8: {err}")))?;
        let Some((head, resp_body)) = raw.split_once("\r\n\r\n") else {
            return Err(PortError::Scanner(
                "malformed HTTP response from AI endpoint".to_owned(),
            ));
        };
        let status_line = head.lines().next().unwrap_or_default();
        let status_code = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        if !(200..300).contains(&status_code) {
            return Err(PortError::Scanner(format!(
                "AI endpoint returned HTTP {status_code}: {}",
                resp_body.trim()
            )));
        }

        let parsed: serde_json::Value = serde_json::from_str(resp_body)
            .map_err(|err| PortError::Serialization(err.to_string()))?;
        let text = parsed["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| {
                PortError::Scanner(
                    "AI endpoint JSON response missing choices[0].message.content".to_owned(),
                )
            })?;
        Ok(text.to_owned())
    }
}

impl AiProviderPort for OpenAiCompatibleProvider {
    fn name(&self) -> &'static str {
        "openai-compatible"
    }

    fn complete(&self, req: &AiRequest) -> Result<AiResponse, PortError> {
        ensure_ai_allowed(self.offline, self.no_ai)?;
        validate_openai_config(&self.config)?;

        if self.validated_url.is_https() {
            return Err(PortError::Scanner(format!(
                "HTTPS transport for `{}` is not bundled in this zero-TLS offline build; use a loopback http:// endpoint or CLI runner",
                self.validated_url.host
            )));
        }

        let payload = json!({
            "model": self.config.model,
            "max_tokens": req.max_tokens,
            "messages": [
                { "role": "system", "content": req.system },
                { "role": "user", "content": req.prompt }
            ]
        });
        let body = serde_json::to_string(&payload)
            .map_err(|err| PortError::Serialization(err.to_string()))?;
        let text = self.post_loopback_chat_completion(&body)?;

        Ok(AiResponse {
            provider: self.name().to_owned(),
            text,
        })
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
    fn offline_and_no_ai_guards_block_both_providers() {
        let http_cfg = OpenAiCompatibleConfig {
            base_url: "http://127.0.0.1:11434/v1".to_owned(),
            model: "llama3".to_owned(),
            api_key_env: None,
        };
        let cli_cfg = CliRunnerConfig {
            binary: "echo".to_owned(),
            args: vec!["hi".to_owned()],
        };

        for (offline, no_ai) in [(true, false), (false, true), (true, true)] {
            let http = OpenAiCompatibleProvider::new(http_cfg.clone(), offline, no_ai)
                .expect("valid http config");
            let err = http.complete(&sample_req()).expect_err("must be blocked");
            assert!(err.to_string().contains("blocked"));

            let cli =
                CliRunnerProvider::new(cli_cfg.clone(), offline, no_ai).expect("valid cli config");
            let err = cli.complete(&sample_req()).expect_err("must be blocked");
            assert!(err.to_string().contains("blocked"));
        }
    }

    #[test]
    fn openai_url_validation_allows_loopback_and_https_and_blocks_metadata_ips() {
        let ollama = validate_openai_base_url("http://127.0.0.1:11434/v1").expect("loopback ok");
        assert!(ollama.is_loopback);
        assert!(!ollama.is_https());
        assert_eq!(ollama.port, 11434);
        assert_eq!(ollama.path_prefix, "/v1");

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
    fn openai_https_reports_no_tls_without_panicking() {
        let cfg = OpenAiCompatibleConfig {
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4o-mini".to_owned(),
            api_key_env: Some("OPENAI_API_KEY".to_owned()),
        };
        let provider = OpenAiCompatibleProvider::new(cfg, false, false).expect("valid cfg");
        let err = provider
            .complete(&sample_req())
            .expect_err("zero-TLS build refuses HTTPS transport");
        assert!(err.to_string().contains("HTTPS transport"));
    }
}
