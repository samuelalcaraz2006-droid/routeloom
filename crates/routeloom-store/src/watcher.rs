use std::collections::BTreeSet;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::error::StoreError;

/// Default filesystem event debounce window in milliseconds.
pub const DEFAULT_DEBOUNCE_MS: u64 = 120;

/// Coarse event classification emitted by [`RepoWatcher`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WatchKind {
    GraphChanged,
    LayoutChanged,
    ProposalChanged,
}

/// Returns `true` only for filesystem events that mutate content or tree structure.
///
/// Strictly ignores `EventKind::Access(_)` (`IN_OPEN`, `IN_ACCESS`, `IN_CLOSE_NOWRITE`),
/// metadata-only updates, and `Other` events so reading `.toml` files during snapshot reload
/// can never trigger an infinite watcher/SSE feedback loop.
#[must_use]
pub const fn is_mutating_event(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_)
            | EventKind::Remove(_)
            | EventKind::Modify(ModifyKind::Data(_) | ModifyKind::Name(_) | ModifyKind::Any)
    )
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
        || inner.starts_with("personas/")
        || inner.starts_with("scenarios/")
        || inner.starts_with("rules/")
        || inner.starts_with("objects/")
        || inner == "design/tokens.toml"
        || inner == "tracker/links.toml"
    {
        Some(WatchKind::GraphChanged)
    } else {
        None
    }
}

/// Debounced watcher observing `<repo_root>/.routeloom/`.
pub struct RepoWatcher {
    _watcher: RecommendedWatcher,
}

impl RepoWatcher {
    /// Starts watching `.routeloom/` with the provided debounce duration in milliseconds.
    pub fn start(
        repo_root: &Path,
        debounce_ms: u64,
    ) -> Result<(Self, mpsc::Receiver<WatchKind>), StoreError> {
        let routeloom_dir = repo_root.join(".routeloom");
        let root_owned = repo_root.to_path_buf();
        let (raw_tx, raw_rx) = mpsc::channel::<WatchKind>();
        let (out_tx, out_rx) = mpsc::channel::<WatchKind>();

        let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
            let Ok(event) = result else {
                return;
            };
            if !is_mutating_event(&event.kind) {
                return;
            }
            for path in &event.paths {
                if let Some(kind) = classify_watch_path(&root_owned, path) {
                    let _ = raw_tx.send(kind);
                }
            }
        })
        .map_err(|err| StoreError::Watch(err.to_string()))?;

        watcher
            .watch(&routeloom_dir, RecursiveMode::Recursive)
            .map_err(|err| StoreError::Watch(err.to_string()))?;

        let window = Duration::from_millis(debounce_ms.max(1));
        std::thread::spawn(move || {
            while let Ok(first) = raw_rx.recv() {
                let mut pending = BTreeSet::new();
                pending.insert(first);
                let deadline = Instant::now() + window;
                loop {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        break;
                    }
                    match raw_rx.recv_timeout(remaining) {
                        Ok(kind) => {
                            pending.insert(kind);
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => break,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                }
                for kind in pending {
                    if out_tx.send(kind).is_err() {
                        return;
                    }
                }
            }
        });

        Ok((Self { _watcher: watcher }, out_rx))
    }
}
