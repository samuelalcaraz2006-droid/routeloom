use std::path::PathBuf;

use routeloom_model::ModelError;
use thiserror::Error;

/// Errors returned by repository storage, locking, TOML serialization, or watching.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("repository is already initialized at `{0}`")]
    AlreadyInitialized(PathBuf),

    #[error("repository is not initialized (missing `.routeloom/manifest.toml`) at `{0}`")]
    NotInitialized(PathBuf),

    #[error("unsupported schema version {found} (expected {expected})")]
    UnsupportedSchemaVersion { found: u32, expected: u32 },

    #[error("invalid or escaping path `{path}`: {reason}")]
    InvalidPath { path: String, reason: &'static str },

    #[error("{0}")]
    InvalidRef(String),

    #[error("proposal `{0}` not found in `.routeloom/local/proposals/`")]
    ProposalNotFound(String),

    #[error("proposal `{0}` is not pending and cannot be staged (state: `{1}`)")]
    ProposalNotPending(String, &'static str),

    #[error("unknown loom pack `{0}` (expected one of: saas-b2b, ecommerce, design-agency, rgpd)")]
    UnknownLoomPack(String),

    #[error(
        "failed to parse TOML `{relative_path}` (line {line:?}, column {column:?}): {message}"
    )]
    TomlParse {
        relative_path: String,
        line: Option<usize>,
        column: Option<usize>,
        message: String,
    },

    #[error("failed to serialize TOML for `{relative_path}`: {message}")]
    TomlSerialize {
        relative_path: String,
        message: String,
    },

    #[error("invalid model data: {0}")]
    Model(#[from] ModelError),

    #[error("I/O error at `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to acquire repository lock at `{path}`: {source}")]
    Lock {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("filesystem watcher error: {0}")]
    Watch(String),
}
