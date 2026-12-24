use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ids::ProjectId;
use crate::SCHEMA_VERSION;

/// Root `.routeloom/manifest.toml` configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Manifest {
    pub schema_version: u32,
    pub project: ProjectMeta,
    #[serde(default)]
    pub scanners: ScannersConfig,
    #[serde(default)]
    pub trackers: TrackersConfig,
    #[serde(default)]
    pub ai: AiConfig,
    #[serde(default)]
    pub security: SecurityConfig,
}

impl Manifest {
    /// Creates a new V1 manifest with safe defaults.
    #[must_use]
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            project: ProjectMeta {
                id: ProjectId::generate(),
                name: name.into(),
                description: description.into(),
                default_locale: "fr".to_owned(),
            },
            scanners: ScannersConfig::default(),
            trackers: TrackersConfig::default(),
            ai: AiConfig::default(),
            security: SecurityConfig::default(),
        }
    }
}

/// Core project identity metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ProjectMeta {
    pub id: ProjectId,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_locale")]
    pub default_locale: String,
}

fn default_locale() -> String {
    "fr".to_owned()
}

/// Enabled scanner adapter configurations.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ScannersConfig {
    #[serde(default)]
    pub nextjs: NextjsScannerConfig,
    #[serde(default)]
    pub sql: SqlScannerConfig,
    #[serde(default)]
    pub backend: BackendScannerConfig,
    #[serde(default)]
    pub design: DesignScannerConfig,
}

/// Static Design System & CSS token scanner configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct DesignScannerConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub extra_css_paths: Vec<String>,
}

impl Default for DesignScannerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            extra_css_paths: Vec::new(),
        }
    }
}

/// Static SQL / migrations scanner configuration (Postgres / Supabase).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct SqlScannerConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_migration_dirs")]
    pub migration_dirs: Vec<String>,
}

impl Default for SqlScannerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            migration_dirs: default_migration_dirs(),
        }
    }
}

fn default_migration_dirs() -> Vec<String> {
    vec![
        "supabase/migrations".to_owned(),
        "migrations".to_owned(),
        "db/migrations".to_owned(),
        "drizzle".to_owned(),
    ]
}

/// Static backend (API routes, Server Actions) and email template scanner configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct BackendScannerConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub scan_api_routes: bool,
    #[serde(default = "default_true")]
    pub scan_emails: bool,
}

impl Default for BackendScannerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            scan_api_routes: true,
            scan_emails: true,
        }
    }
}

const fn default_true() -> bool {
    true
}

/// Static Next.js App Router scanner configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct NextjsScannerConfig {
    pub enabled: bool,
    pub app_roots: Vec<String>,
    pub link_components: Vec<String>,
    pub overlay_components: Vec<String>,
    pub exclude: Vec<String>,
}

impl Default for NextjsScannerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            app_roots: vec!["app".to_owned(), "src/app".to_owned()],
            link_components: vec!["Link".to_owned(), "AppLink".to_owned()],
            overlay_components: vec!["Dialog".to_owned(), "Sheet".to_owned(), "Drawer".to_owned()],
            exclude: vec![
                "node_modules".to_owned(),
                ".next".to_owned(),
                "dist".to_owned(),
            ],
        }
    }
}

/// Issue tracker adapter configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct TrackersConfig {
    pub default: String,
}

impl Default for TrackersConfig {
    fn default() -> Self {
        Self {
            default: "markdown".to_owned(),
        }
    }
}

/// Default MCP access mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "kebab-case")]
pub enum McpDefaultMode {
    #[default]
    Propose,
    ReadOnly,
}

/// AI integration configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AiConfig {
    #[serde(default)]
    pub mcp_default_mode: McpDefaultMode,
}

/// Engine network policy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "kebab-case")]
pub enum NetworkPolicy {
    #[default]
    Standard,
    AirGapped,
}

/// Security and loopback origin settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct SecurityConfig {
    #[serde(default)]
    pub network_policy: NetworkPolicy,
    #[serde(default = "default_dev_origins")]
    pub allowed_dev_origins: Vec<String>,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            network_policy: NetworkPolicy::default(),
            allowed_dev_origins: default_dev_origins(),
        }
    }
}

fn default_dev_origins() -> Vec<String> {
    vec![
        "http://127.0.0.1:3000".to_owned(),
        "http://localhost:3000".to_owned(),
    ]
}
