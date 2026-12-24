//! Framework-agnostic port traits and data transfer objects for RouteLoom (`ADR-0012`).

pub mod ai;
pub mod error;
pub mod ingestion;
pub mod reconcile;
pub mod scanner;
pub mod tracker;

pub use ai::{AiProviderPort, AiRequest, AiResponse};
pub use error::PortError;
pub use ingestion::{
    DiscoveredObject, DiscoveredRlsPolicy, DiscoveredRole, DomainScannerPort, SqlScanOptions,
    SqlScanResult,
};
pub use reconcile::{compute_scan_diff, ScanDiff, SurfaceUpdate};
pub use scanner::{
    DiscoveredEdge, DiscoveredSurface, ScanOptions, ScanResult, ScanWarning, ScannerCapabilities,
    ScannerPort, DEFAULT_MAX_DEPTH, DEFAULT_MAX_FILE_BYTES,
};
pub use tracker::{
    tracker_adapter, DefaultTrackerExporter, GithubIssuesTrackerAdapter, JiraTrackerAdapter,
    LinearTrackerAdapter, TrackerAdapter, TrackerPort, TrackerSyncPlan, TrackerSyncProvider,
};
