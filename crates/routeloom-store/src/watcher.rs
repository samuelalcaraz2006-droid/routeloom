use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, Debouncer};

use crate::error::StoreError;

/// Default filesystem event debounce window in milliseconds.
pub const DEFAULT_DEBOUNCE_MS: u64 = 120;

/// Coarse event classification emitted by [`RepoWatcher`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WatchKind {
    GraphChanged,
    LayoutChanged,
    ProposalChanged,
}

/// Pure classifier mapping a filesystem event path to a [`WatchKind`].
///
/// Explicitly ignores `.git/`, `.git/index.lock`, `.routeloom/local/cache/`,
/// `.routeloom/local/thumbs/`, `repo.lock`, `daemon.json`, and temporary files.
#[must_use]
pub fn classify_watch_path(repo_root: &Path, path: &Path) -> Option<WatchKind> {
    let rel = path.strip_prefix(repo_root).ok()?;
    let rel_str = rel.to_string_lossy().replace('\\', "/");

    if rel_str.starts_with(".git/") || rel_str == ".git" {
        return None;
    }

    let inner = rel_str.strip_prefix(".routeloom/")?;

    if inner.starts_with("local/cache/")
        || inner == "local/cache"
        || inner.starts_with("local/thumbs/")
        || inner == "local/thumbs"
        || inner == "local/repo.lock"
        || inner == "local/daemon.json"
        || inner == "local/mcp.log"
    {
        return None;
    }

    // Ignore atomic write temp files and non-TOML noise.
    if !Path::new(inner)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
    {
        return None;
    }

    if inner == "canvas/layout.toml" {
        Some(WatchKind::LayoutChanged)
    } else if inner.starts_with("local/proposals/") || inner.starts_with("staged-proposals/") {
        Some(WatchKind::ProposalChanged)
    } else if inner == "manifest.toml"
        || inner.starts_with("decisions/")
        || inner.starts_with("surfaces/")
    {
        Some(WatchKind::GraphChanged)
    } else {
        None
    }
}

/// Debounced watcher observing `<repo_root>/.routeloom/`.
pub struct RepoWatcher {
    _debouncer: Debouncer<RecommendedWatcher>,
}

impl RepoWatcher {
    /// Starts watching `.routeloom/` with the provided debounce duration in milliseconds.
    pub fn start(
        repo_root: &Path,
        debounce_ms: u64,
    ) -> Result<(Self, mpsc::Receiver<WatchKind>), StoreError> {
        let routeloom_dir = repo_root.join(".routeloom");
        let root_owned = repo_root.to_path_buf();
        let (tx, rx) = mpsc::channel();

        let mut debouncer = new_debouncer(
            Duration::from_millis(debounce_ms),
            move |result: DebounceEventResult| {
                let Ok(events) = result else {
                    return;
                };
                for event in events {
                    if let Some(kind) = classify_watch_path(&root_owned, &event.path) {
                        let _ = tx.send(kind);
                    }
                }
            },
        )
        .map_err(|err| StoreError::Watch(err.to_string()))?;

        debouncer
            .watcher()
            .watch(&routeloom_dir, RecursiveMode::Recursive)
            .map_err(|err| StoreError::Watch(err.to_string()))?;

        Ok((
            Self {
                _debouncer: debouncer,
            },
            rx,
        ))
    }
}
