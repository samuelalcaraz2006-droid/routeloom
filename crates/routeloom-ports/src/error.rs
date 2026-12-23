use std::path::PathBuf;

use thiserror::Error;

/// Errors returned across RouteLoom port boundaries.
#[derive(Debug, Error)]
pub enum PortError {
    #[error("invalid repository root `{0}`")]
    InvalidRoot(PathBuf),

    #[error("I/O error at `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("scanner error: {0}")]
    Scanner(String),

    #[error("serialization error: {0}")]
    Serialization(String),
}
