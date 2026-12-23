use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use rand::RngCore;
use routeloom_store::RepoStore;
use serde::{Deserialize, Serialize};
use tempfile::Builder;

use crate::error::ServerError;

const DAEMON_INFO_REL: &str = "local/daemon.json";

/// Runtime metadata persisted in `.routeloom/local/daemon.json` (mode `0600` on Unix).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonInfo {
    pub pid: u32,
    pub port: u16,
    pub token: String,
    pub started_at: DateTime<Utc>,
    pub schema_version: u32,
}

/// Generates a 256-bit CSPRNG session token formatted as 64 lowercase hex characters.
#[must_use]
pub fn generate_session_token() -> String {
    let mut bytes = [0_u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    let mut hex = String::with_capacity(64);
    for b in bytes {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

/// Writes `.routeloom/local/daemon.json` atomically with mode `0600` on Unix so the
/// session token is never world-readable, even briefly.
pub fn write_daemon_info(store: &RepoStore, info: &DaemonInfo) -> Result<PathBuf, ServerError> {
    let path = store.routeloom_dir().join(DAEMON_INFO_REL);
    let parent = path
        .parent()
        .ok_or_else(|| ServerError::BadRequest("invalid daemon.json parent".to_owned()))?;
    fs::create_dir_all(parent)?;

    let mut payload = serde_json::to_vec_pretty(info)?;
    payload.push(b'\n');

    let mut builder = Builder::new();
    builder.prefix(".daemon-").suffix(".tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600));
        let mut temp = builder.tempfile_in(parent)?;
        let _ = temp.as_file().set_len(0);
        temp.write_all(&payload)?;
        temp.as_file().sync_all()?;
        // Double-ensure 0600 even under restrictive or unusual umask setups.
        let _ = OpenOptionsExt::mode(&mut fs::OpenOptions::new(), 0o600);
        fs::set_permissions(
            temp.path(),
            std::os::unix::fs::PermissionsExt::from_mode(0o600),
        )?;
        temp.persist(&path).map_err(|err| err.error)?;
    }
    #[cfg(not(unix))]
    {
        let mut temp = builder.tempfile_in(parent)?;
        temp.write_all(&payload)?;
        temp.as_file().sync_all()?;
        temp.persist(&path).map_err(|err| err.error)?;
    }

    Ok(path)
}

/// Reads `.routeloom/local/daemon.json` when present and valid.
#[must_use]
pub fn read_daemon_info(store: &RepoStore) -> Option<DaemonInfo> {
    let path = store.routeloom_dir().join(DAEMON_INFO_REL);
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// RAII guard removing `.routeloom/local/daemon.json` on clean daemon shutdown.
pub struct DaemonInfoGuard {
    path: PathBuf,
    expected_token: String,
}

impl DaemonInfoGuard {
    #[must_use]
    pub fn new(path: PathBuf, expected_token: String) -> Self {
        Self {
            path,
            expected_token,
        }
    }
}

impl Drop for DaemonInfoGuard {
    fn drop(&mut self) {
        if let Ok(raw) = fs::read_to_string(&self.path) {
            if let Ok(info) = serde_json::from_str::<DaemonInfo>(&raw) {
                if info.token == self.expected_token {
                    let _ = fs::remove_file(&self.path);
                }
            }
        }
    }
}
