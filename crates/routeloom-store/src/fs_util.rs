use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use fs2::FileExt;
use serde::Serialize;
use tempfile::NamedTempFile;

use crate::error::StoreError;

/// Exclusive inter-process advisory lock backed by `.routeloom/local/repo.lock`.
pub struct RepoLock {
    file: File,
}

impl RepoLock {
    /// Acquires an exclusive lock on the given lock file path, creating parent directories.
    pub fn acquire(lock_path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = lock_path.parent() {
            fs::create_dir_all(parent).map_err(|source| StoreError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(lock_path)
            .map_err(|source| StoreError::Lock {
                path: lock_path.to_path_buf(),
                source,
            })?;
        file.lock_exclusive().map_err(|source| StoreError::Lock {
            path: lock_path.to_path_buf(),
            source,
        })?;
        Ok(Self { file })
    }
}

impl Drop for RepoLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}

/// Serializes a value to canonical pretty TOML with LF line endings and one trailing newline.
pub fn to_canonical_toml<T: Serialize>(
    value: &T,
    relative_path: &str,
) -> Result<String, StoreError> {
    let raw = toml::to_string_pretty(value).map_err(|err| StoreError::TomlSerialize {
        relative_path: relative_path.to_owned(),
        message: err.to_string(),
    })?;
    Ok(normalize_lf(&raw))
}

/// Normalizes line endings to LF and ensures exactly one trailing newline.
#[must_use]
pub fn normalize_lf(input: &str) -> String {
    let mut normalized = input.replace("\r\n", "\n");
    normalized = normalized.replace('\r', "\n");
    while normalized.ends_with('\n') {
        normalized.pop();
    }
    normalized.push('\n');
    normalized
}

/// Writes UTF-8 content atomically using a temporary file in the target directory,
/// followed by `sync_all` and `persist` (atomic rename on POSIX).
pub fn write_atomic(path: &Path, contents: &str) -> Result<(), StoreError> {
    let parent = path.parent().ok_or_else(|| StoreError::InvalidPath {
        path: path.display().to_string(),
        reason: "target path has no parent directory",
    })?;
    fs::create_dir_all(parent).map_err(|source| StoreError::Io {
        path: parent.to_path_buf(),
        source,
    })?;

    let normalized = normalize_lf(contents);
    let mut temp = NamedTempFile::new_in(parent).map_err(|source| StoreError::Io {
        path: parent.to_path_buf(),
        source,
    })?;
    temp.write_all(normalized.as_bytes())
        .map_err(|source| StoreError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    temp.as_file().sync_all().map_err(|source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    temp.persist(path).map_err(|err| StoreError::Io {
        path: path.to_path_buf(),
        source: err.error,
    })?;
    Ok(())
}

/// Verifies that `candidate` stays strictly confined within `root` and does not follow
/// any symlink escaping `root`.
pub fn ensure_within_root(root: &Path, candidate: &Path) -> Result<PathBuf, StoreError> {
    let canonical_root = fs::canonicalize(root).map_err(|source| StoreError::Io {
        path: root.to_path_buf(),
        source,
    })?;

    let relative = if candidate.is_absolute() {
        let canonical_candidate = fs::canonicalize(candidate).map_err(|source| StoreError::Io {
            path: candidate.to_path_buf(),
            source,
        })?;
        if !canonical_candidate.starts_with(&canonical_root) {
            return Err(StoreError::InvalidPath {
                path: candidate.display().to_string(),
                reason: "resolved path escapes `.routeloom/` root",
            });
        }
        return Ok(canonical_candidate);
    } else {
        candidate
    };

    for component in relative.components() {
        match component {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(StoreError::InvalidPath {
                    path: relative.display().to_string(),
                    reason: "path must be relative and cannot contain `..`",
                });
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }

    let joined = canonical_root.join(relative);
    if joined.exists() || fs::symlink_metadata(&joined).is_ok() {
        let canonical_joined = fs::canonicalize(&joined).map_err(|source| StoreError::Io {
            path: joined.clone(),
            source,
        })?;
        if !canonical_joined.starts_with(&canonical_root) {
            return Err(StoreError::InvalidPath {
                path: relative.display().to_string(),
                reason: "symlink target escapes `.routeloom/` root",
            });
        }
        Ok(canonical_joined)
    } else {
        // Walk up to the nearest existing ancestor to catch symlinked parent directories.
        let mut ancestor = joined.parent();
        while let Some(dir) = ancestor {
            if dir.exists() {
                let canonical_dir = fs::canonicalize(dir).map_err(|source| StoreError::Io {
                    path: dir.to_path_buf(),
                    source,
                })?;
                if !canonical_dir.starts_with(&canonical_root) {
                    return Err(StoreError::InvalidPath {
                        path: relative.display().to_string(),
                        reason: "parent directory symlink escapes `.routeloom/` root",
                    });
                }
                break;
            }
            ancestor = dir.parent();
        }
        Ok(joined)
    }
}

/// Converts a byte offset inside `source` into 1-based `(line, column)`.
#[must_use]
pub fn byte_offset_to_line_col(source: &str, offset: usize) -> (usize, usize) {
    let clamped = offset.min(source.len());
    let mut line = 1_usize;
    let mut col = 1_usize;
    for (idx, ch) in source.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Extracts 1-based `(line, column)` from a `toml::de::Error` span when available.
#[must_use]
pub fn toml_error_location(source: &str, err: &toml::de::Error) -> (Option<usize>, Option<usize>) {
    err.span().map_or((None, None), |span| {
        let (line, col) = byte_offset_to_line_col(source, span.start);
        (Some(line), Some(col))
    })
}
