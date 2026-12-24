use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::ModelError;
use crate::hash::{compute_rev_hash, RevHash};

/// Semantic category for an extracted or authored design token.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignTokenCategory {
    Color,
    Font,
    Radius,
    Spacing,
    Shadow,
    Other,
}

/// Single CSS custom property or design token captured in `.routeloom/design/tokens.toml`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
pub struct DesignToken {
    pub name: String,
    pub value: String,
    pub category: DesignTokenCategory,
    pub source_file: String,
}

/// Reference to a discovered UI primitive component (e.g. `Button`, `Dialog`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
pub struct DesignComponentRef {
    pub name: String,
    pub source_file: String,
    pub kind: String,
}

/// Canonical Design System contract stored in `.routeloom/design/tokens.toml`.
///
/// Scalar fields and primitive arrays appear before `Vec<Struct>` fields so TOML serialization
/// never emits `ValueAfterTable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct DesignContract {
    #[serde(default)]
    pub theme_summary: String,
    #[serde(default)]
    pub source_files: Vec<String>,
    pub updated_at: DateTime<Utc>,
    pub rev_hash: RevHash,
    #[serde(default)]
    pub tokens: Vec<DesignToken>,
    #[serde(default)]
    pub components: Vec<DesignComponentRef>,
}

#[derive(Serialize)]
struct DesignContractSemanticView<'a> {
    theme_summary: &'a str,
    tokens: &'a [DesignToken],
    components: &'a [DesignComponentRef],
}

impl DesignContract {
    /// Sorts and deduplicates source files, tokens, and components for deterministic output.
    pub fn normalize(&mut self) {
        self.source_files.sort();
        self.source_files.dedup();
        self.tokens.sort();
        self.tokens.dedup();
        self.components.sort();
        self.components.dedup();
    }

    /// Computes the semantic `rev_hash` over authoritative design tokens, components, and summary.
    pub fn compute_semantic_hash(&self) -> Result<RevHash, ModelError> {
        let mut sorted_tokens = self.tokens.clone();
        sorted_tokens.sort();
        sorted_tokens.dedup();
        let mut sorted_components = self.components.clone();
        sorted_components.sort();
        sorted_components.dedup();
        let view = DesignContractSemanticView {
            theme_summary: self.theme_summary.trim(),
            tokens: &sorted_tokens,
            components: &sorted_components,
        };
        compute_rev_hash(&view)
    }

    /// Recomputes and stores `self.rev_hash` in place.
    pub fn refresh_rev_hash(&mut self) -> Result<&RevHash, ModelError> {
        self.rev_hash = self.compute_semantic_hash()?;
        Ok(&self.rev_hash)
    }
}
