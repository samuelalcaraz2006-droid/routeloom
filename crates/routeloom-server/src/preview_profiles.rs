use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use chrono::{DateTime, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use tempfile::Builder;

use crate::error::ServerError;
use crate::security::TOKEN_COOKIE;

const MASTER_KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const MASTER_KEY_FILE: &str = "master.key";
const PROFILES_INDEX_FILE: &str = "profiles.json";
const PROFILES_DIR: &str = "profiles";
const JAR_SUFFIX: &str = ".jar.enc";

/// Zero-code transient state simulated by the preview reverse proxy (ADR-0007).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewSimulationMode {
    #[default]
    Normal,
    Loading,
    #[serde(rename = "error_500")]
    Error500,
    #[serde(rename = "unauthorized_403")]
    Unauthorized403,
}

/// Authenticated preview profile metadata stored off-repo under `$XDG_DATA_HOME/routeloom/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewProfile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub persona_id: Option<String>,
    pub upstream_origin: String,
    #[serde(default)]
    pub simulation_mode: PreviewSimulationMode,
    #[serde(default)]
    pub cookie_count: usize,
    pub updated_at: DateTime<Utc>,
}

/// Input parameters for creating or updating a [`PreviewProfile`].
#[derive(Debug, Clone)]
pub struct UpsertPreviewProfileInput {
    pub id: String,
    pub name: String,
    pub persona_id: Option<String>,
    pub upstream_origin: String,
    pub simulation_mode: Option<PreviewSimulationMode>,
}

/// Off-repo store managing preview profile metadata and AEAD-encrypted cookie jars.
///
/// Nothing managed by this store is ever written inside `.routeloom/`.
pub struct PreviewProfileStore {
    repo_dir: PathBuf,
    profiles_dir: PathBuf,
    lock: Mutex<()>,
}

impl PreviewProfileStore {
    /// Opens a store rooted at the default off-repo directory
    /// (`ROUTELOOM_DATA_DIR`, else `${XDG_DATA_HOME:-$HOME/.local/share}/routeloom`).
    pub fn for_project(project_id: &str) -> Result<Self, ServerError> {
        let base_dir = default_data_dir()?;
        Self::new_at(base_dir, project_id)
    }

    /// Opens a store rooted at an explicit base directory (useful for isolated parallel tests).
    #[allow(clippy::needless_pass_by_value)]
    pub fn new_at(base_dir: PathBuf, project_id: &str) -> Result<Self, ServerError> {
        validate_project_id(project_id)?;
        let repo_dir = base_dir.join("repos").join(project_id);
        let profiles_dir = repo_dir.join(PROFILES_DIR);
        Ok(Self {
            repo_dir,
            profiles_dir,
            lock: Mutex::new(()),
        })
    }

    /// Returns the off-repo directory scoped to this project.
    #[must_use]
    pub fn repo_dir(&self) -> &Path {
        &self.repo_dir
    }

    /// Returns the path of the encrypted cookie jar for `id`.
    #[must_use]
    pub fn jar_path(&self, id: &str) -> PathBuf {
        self.profiles_dir.join(format!("{id}{JAR_SUFFIX}"))
    }

    /// Lists all preview profiles sorted deterministically by `id`.
    pub fn list_profiles(&self) -> Result<Vec<PreviewProfile>, ServerError> {
        let _guard = self.acquire_lock()?;
        let map = self.read_profiles_unlocked()?;
        Ok(map.into_values().collect())
    }

    /// Fetches a single preview profile by `id`.
    pub fn get_profile(&self, id: &str) -> Result<PreviewProfile, ServerError> {
        validate_profile_id(id)?;
        let _guard = self.acquire_lock()?;
        let map = self.read_profiles_unlocked()?;
        map.get(id)
            .cloned()
            .ok_or_else(|| ServerError::NotFound(format!("preview profile '{id}' not found")))
    }

    /// Creates or updates a preview profile while preserving existing cookies and
    /// keeping `simulation_mode` when omitted on update.
    pub fn upsert_profile(
        &self,
        input: UpsertPreviewProfileInput,
    ) -> Result<PreviewProfile, ServerError> {
        validate_profile_id(&input.id)?;
        let name = input.name.trim();
        if name.is_empty() {
            return Err(ServerError::BadRequest(
                "preview profile name cannot be empty".to_owned(),
            ));
        }
        let upstream_origin = validate_loopback_upstream(&input.upstream_origin)?;

        let _guard = self.acquire_lock()?;
        self.ensure_dirs_and_key_unlocked()?;
        let mut map = self.read_profiles_unlocked()?;
        let existing = map.get(&input.id);

        let profile = PreviewProfile {
            id: input.id.clone(),
            name: name.to_owned(),
            persona_id: input
                .persona_id
                .map(|p| p.trim().to_owned())
                .filter(|p| !p.is_empty()),
            upstream_origin,
            simulation_mode: input
                .simulation_mode
                .or_else(|| existing.map(|e| e.simulation_mode))
                .unwrap_or_default(),
            cookie_count: existing.map_or(0, |e| e.cookie_count),
            updated_at: Utc::now(),
        };

        map.insert(profile.id.clone(), profile.clone());
        self.write_profiles_unlocked(&map)?;
        Ok(profile)
    }

    /// Deletes a preview profile and its encrypted cookie jar.
    pub fn delete_profile(&self, id: &str) -> Result<(), ServerError> {
        validate_profile_id(id)?;
        let _guard = self.acquire_lock()?;
        let mut map = self.read_profiles_unlocked()?;
        if map.remove(id).is_none() {
            return Err(ServerError::NotFound(format!(
                "preview profile '{id}' not found"
            )));
        }

        let jar_path = self.jar_path(id);
        if jar_path.exists() {
            fs::remove_file(jar_path)?;
        }
        self.write_profiles_unlocked(&map)?;
        Ok(())
    }

    /// Updates the zero-code simulation mode for a preview profile.
    pub fn set_simulation_mode(
        &self,
        id: &str,
        mode: PreviewSimulationMode,
    ) -> Result<PreviewProfile, ServerError> {
        validate_profile_id(id)?;
        let _guard = self.acquire_lock()?;
        let mut map = self.read_profiles_unlocked()?;
        let profile = map
            .get_mut(id)
            .ok_or_else(|| ServerError::NotFound(format!("preview profile '{id}' not found")))?;
        profile.simulation_mode = mode;
        profile.updated_at = Utc::now();
        let updated = profile.clone();
        self.write_profiles_unlocked(&map)?;
        Ok(updated)
    }

    /// Removes all stored cookies for a preview profile.
    pub fn clear_cookies(&self, id: &str) -> Result<PreviewProfile, ServerError> {
        validate_profile_id(id)?;
        let _guard = self.acquire_lock()?;
        let mut map = self.read_profiles_unlocked()?;
        let profile = map
            .get_mut(id)
            .ok_or_else(|| ServerError::NotFound(format!("preview profile '{id}' not found")))?;

        let jar_path = self.jar_path(id);
        if jar_path.exists() {
            fs::remove_file(jar_path)?;
        }
        profile.cookie_count = 0;
        profile.updated_at = Utc::now();
        let updated = profile.clone();
        self.write_profiles_unlocked(&map)?;
        Ok(updated)
    }

    /// Loads the decrypted cookie jar formatted as a `Cookie` header value.
    pub fn load_cookie_header(&self, id: &str) -> Result<Option<String>, ServerError> {
        validate_profile_id(id)?;
        let _guard = self.acquire_lock()?;
        let jar = self.read_jar_unlocked(id)?;
        if jar.is_empty() {
            return Ok(None);
        }
        let header = jar
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        Ok(Some(header))
    }

    /// Loads the decrypted cookie map for a profile.
    pub fn load_cookies(&self, id: &str) -> Result<BTreeMap<String, String>, ServerError> {
        validate_profile_id(id)?;
        let _guard = self.acquire_lock()?;
        self.read_jar_unlocked(id)
    }

    /// Parses upstream `Set-Cookie` headers, strips attributes (`Domain=`, `Secure`, etc.),
    /// removes expired/empty cookies, and persists the updated jar encrypted with `ChaCha20Poly1305`.
    pub fn merge_set_cookies(&self, id: &str, set_cookies: &[String]) -> Result<(), ServerError> {
        if set_cookies.is_empty() {
            return Ok(());
        }
        validate_profile_id(id)?;
        let _guard = self.acquire_lock()?;
        let mut map = self.read_profiles_unlocked()?;
        let Some(profile) = map.get_mut(id) else {
            return Err(ServerError::NotFound(format!(
                "preview profile '{id}' not found"
            )));
        };

        self.ensure_dirs_and_key_unlocked()?;
        let mut jar = self.read_jar_unlocked(id)?;
        let mut changed = false;

        for raw in set_cookies {
            if apply_set_cookie(&mut jar, raw) {
                changed = true;
            }
        }

        if !changed {
            return Ok(());
        }

        if jar.is_empty() {
            let jar_path = self.jar_path(id);
            if jar_path.exists() {
                fs::remove_file(jar_path)?;
            }
        } else {
            self.write_jar_unlocked(id, &jar)?;
        }

        profile.cookie_count = jar.len();
        profile.updated_at = Utc::now();
        self.write_profiles_unlocked(&map)?;
        Ok(())
    }

    fn acquire_lock(&self) -> Result<std::sync::MutexGuard<'_, ()>, ServerError> {
        self.lock
            .lock()
            .map_err(|_| ServerError::Conflict("preview profile store lock poisoned".to_owned()))
    }

    fn ensure_dirs_and_key_unlocked(&self) -> Result<(), ServerError> {
        ensure_private_dir(&self.repo_dir)?;
        ensure_private_dir(&self.profiles_dir)?;
        let key_path = self.repo_dir.join(MASTER_KEY_FILE);
        if !key_path.exists() {
            let mut key = [0_u8; MASTER_KEY_LEN];
            rand::rng().fill_bytes(&mut key);
            write_private_atomic(&key_path, &key)?;
        }
        Ok(())
    }

    fn read_key_unlocked(&self) -> Result<[u8; MASTER_KEY_LEN], ServerError> {
        let key_path = self.repo_dir.join(MASTER_KEY_FILE);
        let bytes = fs::read(&key_path)?;
        bytes.try_into().map_err(|_| {
            ServerError::Conflict(format!(
                "invalid master key length at {}",
                key_path.display()
            ))
        })
    }

    fn read_profiles_unlocked(&self) -> Result<BTreeMap<String, PreviewProfile>, ServerError> {
        let index_path = self.repo_dir.join(PROFILES_INDEX_FILE);
        if !index_path.exists() {
            return Ok(BTreeMap::new());
        }
        let raw = fs::read(&index_path)?;
        let list: Vec<PreviewProfile> = serde_json::from_slice(&raw)?;
        let mut map = BTreeMap::new();
        for profile in list {
            map.insert(profile.id.clone(), profile);
        }
        Ok(map)
    }

    fn write_profiles_unlocked(
        &self,
        map: &BTreeMap<String, PreviewProfile>,
    ) -> Result<(), ServerError> {
        ensure_private_dir(&self.repo_dir)?;
        let list: Vec<&PreviewProfile> = map.values().collect();
        let mut payload = serde_json::to_vec_pretty(&list)?;
        payload.push(b'\n');
        write_private_atomic(&self.repo_dir.join(PROFILES_INDEX_FILE), &payload)
    }

    fn read_jar_unlocked(&self, id: &str) -> Result<BTreeMap<String, String>, ServerError> {
        let jar_path = self.jar_path(id);
        if !jar_path.exists() {
            return Ok(BTreeMap::new());
        }
        let blob = fs::read(&jar_path)?;
        if blob.len() < NONCE_LEN {
            return Err(ServerError::Conflict(format!(
                "corrupted cookie jar for preview profile '{id}'"
            )));
        }
        let key = self.read_key_unlocked()?;
        let cipher = ChaCha20Poly1305::new_from_slice(&key)
            .map_err(|_| ServerError::Conflict("invalid master key".to_owned()))?;
        let nonce_bytes: [u8; NONCE_LEN] = blob[..NONCE_LEN]
            .try_into()
            .map_err(|_| ServerError::Conflict("invalid cookie jar nonce".to_owned()))?;
        let nonce = Nonce::from(nonce_bytes);
        let plaintext = cipher.decrypt(&nonce, &blob[NONCE_LEN..]).map_err(|_| {
            ServerError::Conflict("failed to decrypt preview cookie jar".to_owned())
        })?;
        let cookies: BTreeMap<String, String> = serde_json::from_slice(&plaintext)?;
        Ok(cookies)
    }

    fn write_jar_unlocked(
        &self,
        id: &str,
        jar: &BTreeMap<String, String>,
    ) -> Result<(), ServerError> {
        let key = self.read_key_unlocked()?;
        let cipher = ChaCha20Poly1305::new_from_slice(&key)
            .map_err(|_| ServerError::Conflict("invalid master key".to_owned()))?;
        let plaintext = serde_json::to_vec(jar)?;
        let mut nonce_bytes = [0_u8; NONCE_LEN];
        rand::rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from(nonce_bytes);
        let ciphertext = cipher.encrypt(&nonce, plaintext.as_slice()).map_err(|_| {
            ServerError::Conflict("failed to encrypt preview cookie jar".to_owned())
        })?;

        let mut blob = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        blob.extend_from_slice(&nonce_bytes);
        blob.extend_from_slice(&ciphertext);
        write_private_atomic(&self.jar_path(id), &blob)
    }
}

/// Resolves the default off-repo RouteLoom data directory.
pub fn default_data_dir() -> Result<PathBuf, ServerError> {
    if let Some(dir) = std::env::var_os("ROUTELOOM_DATA_DIR").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(xdg).join("routeloom"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("routeloom"));
    }
    Err(ServerError::BadRequest(
        "cannot resolve off-repo data directory: set ROUTELOOM_DATA_DIR or XDG_DATA_HOME"
            .to_owned(),
    ))
}

/// Validates a preview profile slug (`3..=32` chars, `[a-z0-9-]`, no leading/trailing `-`).
pub fn validate_profile_id(id: &str) -> Result<(), ServerError> {
    let len = id.len();
    if !(3..=32).contains(&len) {
        return Err(ServerError::BadRequest(format!(
            "invalid preview profile id '{id}': length must be between 3 and 32 characters"
        )));
    }
    if id.starts_with('-') || id.ends_with('-') {
        return Err(ServerError::BadRequest(format!(
            "invalid preview profile id '{id}': cannot start or end with '-'"
        )));
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(ServerError::BadRequest(format!(
            "invalid preview profile id '{id}': only lowercase ASCII letters, digits, and '-' are allowed"
        )));
    }
    Ok(())
}

/// Validates that `project_id` is safe to use as a single path segment.
fn validate_project_id(project_id: &str) -> Result<(), ServerError> {
    if project_id.is_empty()
        || !project_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(ServerError::BadRequest(format!(
            "invalid project id '{project_id}' for off-repo storage"
        )));
    }
    Ok(())
}

/// Strictly validates a loopback upstream origin (`http://127.0.0.1:<port>` or `http://localhost:<port>`).
///
/// Rejects paths, queries, fragments, userinfo, non-HTTP schemes, and any non-loopback host.
pub fn validate_loopback_upstream(raw: &str) -> Result<String, ServerError> {
    let trimmed = raw.trim();
    let Some(authority) = trimmed.strip_prefix("http://") else {
        return Err(ServerError::BadRequest(format!(
            "invalid upstream_origin '{raw}': only http://127.0.0.1:<port> or http://localhost:<port> is allowed"
        )));
    };
    if authority.contains('/')
        || authority.contains('?')
        || authority.contains('#')
        || authority.contains('@')
    {
        return Err(ServerError::BadRequest(format!(
            "invalid upstream_origin '{raw}': path, query, fragment, and userinfo are forbidden"
        )));
    }
    let Some((host, port_str)) = authority.split_once(':') else {
        return Err(ServerError::BadRequest(format!(
            "invalid upstream_origin '{raw}': explicit port is required"
        )));
    };
    let normalized_host = if host == "127.0.0.1" {
        "127.0.0.1"
    } else if host.eq_ignore_ascii_case("localhost") {
        "localhost"
    } else {
        return Err(ServerError::BadRequest(format!(
            "invalid upstream_origin '{raw}': host must be 127.0.0.1 or localhost"
        )));
    };
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ServerError::BadRequest(format!(
            "invalid upstream_origin '{raw}': invalid port"
        )));
    }
    let port: u16 = port_str.parse().map_err(|_| {
        ServerError::BadRequest(format!(
            "invalid upstream_origin '{raw}': port out of range"
        ))
    })?;
    if port == 0 {
        return Err(ServerError::BadRequest(format!(
            "invalid upstream_origin '{raw}': port must be greater than 0"
        )));
    }
    Ok(format!("http://{normalized_host}:{port}"))
}

fn apply_set_cookie(jar: &mut BTreeMap<String, String>, raw: &str) -> bool {
    let mut parts = raw.split(';');
    let Some(name_value) = parts.next() else {
        return false;
    };
    let Some((name, value)) = name_value.split_once('=') else {
        return false;
    };
    let name = name.trim();
    let value = value.trim();
    if name.is_empty() || name == TOKEN_COOKIE {
        return false;
    }

    let expired = parts.any(|attr| {
        attr.trim().split_once('=').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("max-age")
                && v.trim().parse::<i64>().is_ok_and(|n| n <= 0)
        })
    });

    if expired || value.is_empty() {
        return jar.remove(name).is_some();
    }

    let prev = jar.insert(name.to_owned(), value.to_owned());
    prev.as_deref() != Some(value)
}

fn ensure_private_dir(path: &Path) -> Result<(), ServerError> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write_private_atomic(path: &Path, bytes: &[u8]) -> Result<(), ServerError> {
    let parent = path
        .parent()
        .ok_or_else(|| ServerError::BadRequest("invalid private file parent".to_owned()))?;
    let mut builder = Builder::new();
    builder.prefix(".rl-preview-").suffix(".tmp");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o600));
        let mut temp = builder.tempfile_in(parent)?;
        temp.write_all(bytes)?;
        temp.as_file().sync_all()?;
        fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o600))?;
        temp.persist(path).map_err(|err| err.error)?;
    }
    #[cfg(not(unix))]
    {
        let mut temp = builder.tempfile_in(parent)?;
        temp.write_all(bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(path).map_err(|err| err.error)?;
    }
    Ok(())
}
