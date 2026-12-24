//! Read-only loader for `.routeloom/` snapshots from a Git ref (`HEAD`, tags, branches).

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::error::StoreError;
use crate::snapshot::RepoSnapshot;
use crate::store::RepoStore;

const MAX_GIT_REF_LEN: usize = 128;

/// Validates a Git revision expression to prevent flag injection or traversal.
pub fn validate_git_ref(git_ref: &str) -> Result<&str, StoreError> {
    let trimmed = git_ref.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_GIT_REF_LEN
        || trimmed.starts_with('-')
        || trimmed.contains("..")
        || !trimmed.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '.' | '_' | '/' | '~' | '^' | '@' | ':' | '{' | '}' | '-')
        })
    {
        return Err(StoreError::InvalidRef(format!(
            "invalid git ref `{git_ref}`"
        )));
    }
    Ok(trimmed)
}

/// Loads `.routeloom/` as it existed at `git_ref` strictly in read-only mode without modifying
/// the working tree.
///
/// Returns `Ok(None)` when the directory is not a Git repository, `git_ref` does not exist,
/// or `.routeloom/manifest.toml` is absent in that commit.
pub fn load_snapshot_from_git_ref(
    repo_root: &Path,
    git_ref: &str,
) -> Result<Option<RepoSnapshot>, StoreError> {
    let safe_ref = validate_git_ref(git_ref)?;
    if !repo_root.is_dir() {
        return Ok(None);
    }

    let ls = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["ls-tree", "-r", "--name-only", safe_ref, "--", ".routeloom"])
        .output();

    let Ok(ls_out) = ls else {
        return Ok(None);
    };
    if !ls_out.status.success() {
        return Ok(None);
    }

    let files: Vec<String> = String::from_utf8_lossy(&ls_out.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && line.starts_with(".routeloom/") && !line.contains(".."))
        .map(ToOwned::to_owned)
        .collect();

    if !files.iter().any(|f| f == ".routeloom/manifest.toml") {
        return Ok(None);
    }

    let tmp = tempfile::tempdir().map_err(|source| StoreError::Io {
        path: repo_root.to_path_buf(),
        source,
    })?;

    for rel_path in files {
        let spec = format!("{safe_ref}:{rel_path}");
        let show = Command::new("git")
            .arg("-C")
            .arg(repo_root)
            .args(["show", &spec])
            .output()
            .map_err(|source| StoreError::Io {
                path: repo_root.join(&rel_path),
                source,
            })?;
        if !show.status.success() {
            continue;
        }
        let dest = tmp.path().join(&rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|source| StoreError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        fs::write(&dest, show.stdout).map_err(|source| StoreError::Io { path: dest, source })?;
    }

    let store = RepoStore::new(tmp.path());
    store.load_snapshot().map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_git_refs() {
        assert!(validate_git_ref("HEAD").is_ok());
        assert!(validate_git_ref("origin/main~2").is_ok());
        assert!(validate_git_ref("v0.2.0").is_ok());
        assert!(validate_git_ref("-exec").is_err());
        assert!(validate_git_ref("main..evil").is_err());
        assert!(validate_git_ref("").is_err());
        assert!(validate_git_ref("HEAD;rm -rf /").is_err());
    }
}
