use std::path::Path;

use routeloom_model::{ObjectField, RelativePath, RlsPermissions};
use serde::{Deserialize, Serialize};

use crate::error::PortError;
use crate::scanner::ScanWarning;

/// Options passed to a read-only SQL/domain scanner adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlScanOptions {
    pub migration_dirs: Vec<String>,
    pub exclude: Vec<String>,
    pub max_file_bytes: u64,
    pub max_depth: usize,
}

impl Default for SqlScanOptions {
    fn default() -> Self {
        Self {
            migration_dirs: vec![
                "supabase/migrations".to_owned(),
                "migrations".to_owned(),
                "db/migrations".to_owned(),
                "drizzle".to_owned(),
            ],
            exclude: vec![
                "node_modules".to_owned(),
                ".next".to_owned(),
                "dist".to_owned(),
                "tests".to_owned(),
                "test".to_owned(),
            ],
            max_file_bytes: crate::scanner::DEFAULT_MAX_FILE_BYTES,
            max_depth: crate::scanner::DEFAULT_MAX_DEPTH,
        }
    }
}

/// Raw RLS policy discovered during chronological SQL migration replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredRlsPolicy {
    pub name: String,
    pub commands: RlsPermissions,
    pub sql_roles: Vec<String>,
    pub app_roles: Vec<String>,
    pub source_file: RelativePath,
}

/// Domain object (database table) reconstructed from SQL migrations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredObject {
    pub table_name: String,
    pub schema: String,
    pub display_name: String,
    pub rls_enabled: bool,
    pub fields: Vec<ObjectField>,
    pub policies: Vec<DiscoveredRlsPolicy>,
    pub source_file: Option<RelativePath>,
}

/// Candidate application role discovered from SQL enums/policies or TypeScript role types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredRole {
    pub role: String,
    pub display_name: String,
    pub sources: Vec<String>,
}

/// Deterministic output returned by [`DomainScannerPort::scan_domain`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlScanResult {
    pub scanner_name: String,
    pub objects: Vec<DiscoveredObject>,
    pub roles: Vec<DiscoveredRole>,
    pub warnings: Vec<ScanWarning>,
    pub scanned_files: usize,
    pub skipped_files: usize,
}

/// Read-only backend domain/RLS/role scanner port.
pub trait DomainScannerPort: Send + Sync {
    /// Replays SQL migrations and inspects role definitions in read-only mode.
    fn scan_domain(
        &self,
        repo_root: &Path,
        options: &SqlScanOptions,
    ) -> Result<SqlScanResult, PortError>;
}
