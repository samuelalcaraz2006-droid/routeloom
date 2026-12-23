//! Canonical TOML repository store, atomic persistence, `fs2` locking,
//! and debounced file watching for RouteLoom.

pub mod error;
pub mod fs_util;
pub mod snapshot;
pub mod store;
pub mod watcher;

pub use error::StoreError;
pub use fs_util::{ensure_within_root, normalize_lf, to_canonical_toml, write_atomic, RepoLock};
pub use snapshot::{CorruptFileError, LoadedProposal, ProposalOrigin, RepoSnapshot};
pub use store::RepoStore;
pub use watcher::{classify_watch_path, RepoWatcher, WatchKind, DEFAULT_DEBOUNCE_MS};
