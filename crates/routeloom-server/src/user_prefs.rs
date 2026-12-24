//! Off-repo persistence for personal UI preferences (`$XDG_DATA_HOME/routeloom/`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use routeloom_model::UserPreferences;

use crate::error::ServerError;

/// Stores personal user preferences strictly outside the target Git repository.
pub struct UserPreferencesStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl UserPreferencesStore {
    /// Opens the preferences file inside the off-repo `base_dir`.
    #[must_use]
    pub fn new_at(base_dir: &Path) -> Self {
        Self {
            path: base_dir.join("preferences.json"),
            lock: Mutex::new(()),
        }
    }

    /// Loads saved preferences, returning [`UserPreferences::default`] if absent or unreadable.
    #[must_use]
    pub fn load(&self) -> UserPreferences {
        let Ok(_guard) = self.lock.lock() else {
            return UserPreferences::default();
        };
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|raw| serde_json::from_str::<UserPreferences>(&raw).ok())
            .unwrap_or_default()
    }

    /// Atomically persists preferences to disk outside Git.
    pub fn save(&self, prefs: &UserPreferences) -> Result<UserPreferences, ServerError> {
        let _guard = self
            .lock
            .lock()
            .map_err(|_| ServerError::Conflict("preferences lock poisoned".to_owned()))?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|err| ServerError::Conflict(err.to_string()))?;
        }
        let body = serde_json::to_string_pretty(prefs)
            .map_err(|err| ServerError::Conflict(err.to_string()))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, format!("{body}\n"))
            .map_err(|err| ServerError::Conflict(err.to_string()))?;
        fs::rename(&tmp, &self.path).map_err(|err| ServerError::Conflict(err.to_string()))?;
        Ok(prefs.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use routeloom_model::GuidanceProfile;

    #[test]
    fn preferences_roundtrip_off_repo() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = UserPreferencesStore::new_at(dir.path());
        assert_eq!(store.load().guidance_profile, GuidanceProfile::Standard);

        let saved = store
            .save(&UserPreferences {
                guidance_profile: GuidanceProfile::Guided,
            })
            .expect("save");
        assert_eq!(saved.guidance_profile, GuidanceProfile::Guided);
        assert_eq!(store.load().guidance_profile, GuidanceProfile::Guided);
    }
}
