use std::collections::BTreeMap;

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

/// Target expressiveness level applied to a product zone.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    JsonSchema,
    TS,
)]
#[serde(rename_all = "snake_case")]
pub enum ExpressivenessLevel {
    Expressive,
    #[default]
    TactileFast,
    Surgical,
}

/// Motion rules and accessibility constraints for the project design system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct MotionProfile {
    pub style: String,
    pub duration_ms_min: u32,
    pub duration_ms_max: u32,
    pub prefers_reduced_motion_fallback: bool,
    pub allow_3d_depth: bool,
}

/// Curated external component registry entry approved for the project.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
pub struct ApprovedRegistryEntry {
    pub name: String,
    pub url: String,
    pub category: String,
    pub install_cmd: String,
    pub js_weight_note: String,
    pub when_to_use: String,
    pub when_to_avoid: String,
}

/// Living Art Direction brief capturing posture, axes, references, and layered choices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ArtDirectionBrief {
    /// Entry door used to author the brief (`"guided"|"refs"|"free"`).
    pub door: String,
    pub selected_direction: String,
    #[serde(default)]
    pub rejected_directions: Vec<String>,
    pub calm_to_spectacular: u8,
    pub warm_to_surgical: u8,
    pub editorial_to_app: u8,
    #[serde(default)]
    pub reference_urls: Vec<String>,
    pub layer_layout: String,
    pub layer_palette: String,
    pub layer_motion: String,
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
/// Scalar fields and primitive arrays appear before `Vec<Struct>` and table fields so TOML
/// serialization never emits `ValueAfterTable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct DesignContract {
    #[serde(default)]
    pub theme_summary: String,
    #[serde(default)]
    pub source_files: Vec<String>,
    #[serde(default)]
    pub canonical_glossary: Vec<String>,
    #[serde(default)]
    pub anti_patterns: Vec<String>,
    pub updated_at: DateTime<Utc>,
    pub rev_hash: RevHash,
    #[serde(default)]
    pub tokens: Vec<DesignToken>,
    #[serde(default)]
    pub components: Vec<DesignComponentRef>,
    #[serde(default)]
    pub approved_registries: Vec<ApprovedRegistryEntry>,
    #[serde(default)]
    pub expressiveness_by_zone: BTreeMap<String, ExpressivenessLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub motion_profile: Option<MotionProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub art_direction: Option<ArtDirectionBrief>,
}

#[derive(Serialize)]
struct DesignContractSemanticView<'a> {
    theme_summary: &'a str,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    canonical_glossary: &'a [String],
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    anti_patterns: &'a [String],
    tokens: &'a [DesignToken],
    components: &'a [DesignComponentRef],
    #[serde(skip_serializing_if = "<[ApprovedRegistryEntry]>::is_empty")]
    approved_registries: &'a [ApprovedRegistryEntry],
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    expressiveness_by_zone: &'a BTreeMap<String, ExpressivenessLevel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    motion_profile: Option<&'a MotionProfile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    art_direction: Option<&'a ArtDirectionBrief>,
}

impl DesignContract {
    /// Sorts and deduplicates source files, glossary, anti-patterns, tokens, components, and
    /// approved registries for deterministic output.
    pub fn normalize(&mut self) {
        self.source_files.sort();
        self.source_files.dedup();
        self.canonical_glossary.sort();
        self.canonical_glossary.dedup();
        self.anti_patterns.sort();
        self.anti_patterns.dedup();
        self.tokens.sort();
        self.tokens.dedup();
        self.components.sort();
        self.components.dedup();
        self.approved_registries.sort();
        self.approved_registries.dedup();
    }

    /// Computes the semantic `rev_hash` over authoritative design tokens, components, summary,
    /// and living art direction fields.
    pub fn compute_semantic_hash(&self) -> Result<RevHash, ModelError> {
        let mut sorted_glossary = self.canonical_glossary.clone();
        sorted_glossary.sort();
        sorted_glossary.dedup();
        let mut sorted_anti_patterns = self.anti_patterns.clone();
        sorted_anti_patterns.sort();
        sorted_anti_patterns.dedup();
        let mut sorted_tokens = self.tokens.clone();
        sorted_tokens.sort();
        sorted_tokens.dedup();
        let mut sorted_components = self.components.clone();
        sorted_components.sort();
        sorted_components.dedup();
        let mut sorted_registries = self.approved_registries.clone();
        sorted_registries.sort();
        sorted_registries.dedup();
        let view = DesignContractSemanticView {
            theme_summary: self.theme_summary.trim(),
            canonical_glossary: &sorted_glossary,
            anti_patterns: &sorted_anti_patterns,
            tokens: &sorted_tokens,
            components: &sorted_components,
            approved_registries: &sorted_registries,
            expressiveness_by_zone: &self.expressiveness_by_zone,
            motion_profile: self.motion_profile.as_ref(),
            art_direction: self.art_direction.as_ref(),
        };
        compute_rev_hash(&view)
    }

    /// Recomputes and stores `self.rev_hash` in place.
    pub fn refresh_rev_hash(&mut self) -> Result<&RevHash, ModelError> {
        self.rev_hash = self.compute_semantic_hash()?;
        Ok(&self.rev_hash)
    }
}
