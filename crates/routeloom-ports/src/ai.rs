//! Opt-in bring-your-own AI provider port (`ADR-0012`).

use crate::error::PortError;

/// Request passed to an opt-in BYO-AI completion provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiRequest {
    pub system: String,
    pub prompt: String,
    pub max_tokens: usize,
}

/// Text completion returned by an opt-in BYO-AI provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiResponse {
    pub provider: String,
    pub text: String,
}

/// Opt-in, framework-agnostic port for bring-your-own AI providers.
pub trait AiProviderPort: Send + Sync {
    /// Stable provider identifier (e.g. `"openai-compatible"`, `"cli-runner"`).
    fn name(&self) -> &str;

    /// Executes a single completion request.
    fn complete(&self, req: &AiRequest) -> Result<AiResponse, PortError>;
}
