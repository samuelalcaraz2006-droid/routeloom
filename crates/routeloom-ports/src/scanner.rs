use std::path::Path;

use routeloom_model::{
    BindingConfidence, BindingOrigin, EdgeKind, NextjsScannerConfig, OffAppChannel, RelativePath,
    SurfaceKind, SurfaceStates,
};
use serde::{Deserialize, Serialize};

use crate::error::PortError;

/// Default maximum source file size inspected by static scanners (512 KiB).
pub const DEFAULT_MAX_FILE_BYTES: u64 = 512 * 1024;

/// Default maximum directory traversal depth inside an application root.
pub const DEFAULT_MAX_DEPTH: usize = 16;

/// Capabilities declared by a [`ScannerPort`] adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannerCapabilities {
    pub name: &'static str,
    pub framework: &'static str,
    pub supports_ast: bool,
    pub supports_states: bool,
}

/// Framework-agnostic options passed to a [`ScannerPort`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanOptions {
    pub app_roots: Vec<String>,
    pub link_components: Vec<String>,
    pub overlay_components: Vec<String>,
    pub exclude: Vec<String>,
    pub max_file_bytes: u64,
    pub max_depth: usize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self::from(&NextjsScannerConfig::default())
    }
}

impl From<&NextjsScannerConfig> for ScanOptions {
    fn from(cfg: &NextjsScannerConfig) -> Self {
        Self {
            app_roots: cfg.app_roots.clone(),
            link_components: cfg.link_components.clone(),
            overlay_components: cfg.overlay_components.clone(),
            exclude: cfg.exclude.clone(),
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            max_depth: DEFAULT_MAX_DEPTH,
        }
    }
}

/// Directed navigation or interaction link discovered in source code.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DiscoveredEdge {
    pub target_route: String,
    pub kind: EdgeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    pub source_file: RelativePath,
    pub confidence: BindingConfidence,
}

/// Surface candidate discovered by a read-only static scanner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredSurface {
    pub title: String,
    pub kind: SurfaceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<OffAppChannel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    #[serde(default)]
    pub external_entry: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub object_hints: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub direct_object_hints: Vec<String>,
    pub route_pattern: String,
    pub entry_file: RelativePath,
    pub fingerprint: String,
    pub origin: BindingOrigin,
    pub confidence: BindingConfidence,
    pub states: SurfaceStates,
    pub has_not_found: bool,
    pub overlays: Vec<String>,
    pub edges: Vec<DiscoveredEdge>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub complexity_warnings: Vec<String>,
    #[serde(skip)]
    pub ui_texts: Vec<String>,
}

/// Non-fatal warning emitted during scanning (e.g. denied path, oversized file, parse issue).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ScanWarning {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub message: String,
}

/// Deterministic result returned by [`ScannerPort::scan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanResult {
    pub scanner_name: String,
    pub surfaces: Vec<DiscoveredSurface>,
    pub warnings: Vec<ScanWarning>,
    pub scanned_files: usize,
    pub skipped_files: usize,
}

/// Read-only source scanner port (`ADR-0012`).
pub trait ScannerPort: Send + Sync {
    /// Returns static capability metadata for this adapter.
    fn capabilities(&self) -> ScannerCapabilities;

    /// Scans `repo_root` in read-only mode and returns discovered surfaces and warnings.
    fn scan(&self, repo_root: &Path, options: &ScanOptions) -> Result<ScanResult, PortError>;
}
