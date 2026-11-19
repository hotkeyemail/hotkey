//! Durable storage and IPC for [`Preferences`]. The file is replaced atomically
//! (the same routine as shortcut settings) and the saved value is kept in memory,
//! so Rust code such as `send_draft` reads the current preferences without I/O.
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use serde::Serialize;
use specta::Type;
use tokio::sync::Mutex as AsyncMutex;

use crate::preferences::{PreferenceLimits, Preferences};
use crate::shortcuts::ShortcutStorageError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PreferencesError {
    Unavailable,
    InvalidPreferences,
    WriteFailed,
    /// Rename succeeded but directory synchronization failed: restart to reconcile.
    CommitUncertain,
}

impl From<ShortcutStorageError> for PreferencesError {
    fn from(error: ShortcutStorageError) -> Self {
        match error {
            ShortcutStorageError::WriteFailed => Self::WriteFailed,
            ShortcutStorageError::CommitUncertain => Self::CommitUncertain,
            ShortcutStorageError::TooLarge
            | ShortcutStorageError::InvalidEncoding
            | ShortcutStorageError::InvalidConfig => Self::InvalidPreferences,
            ShortcutStorageError::Busy | ShortcutStorageError::Unavailable => Self::Unavailable,
        }
    }
}

pub struct PreferencesStore {
    path: PathBuf,
    saved: Mutex<Preferences>,
    /// Serializes writes so the file and the in-memory value cannot diverge.
    writing: AsyncMutex<()>,
}

impl PreferencesStore {
    /// Reads the saved preferences. A missing, unreadable or invalid file starts from
    /// the defaults: preferences must never keep the application from opening, and
    /// the next save replaces the bad file. Runs once at startup, on a tiny file.
    pub fn open(path: PathBuf) -> Self {
        let saved = read_saved(&path).unwrap_or_default();
        Self {
            path,
            saved: Mutex::new(saved),
            writing: AsyncMutex::new(()),
        }
    }

    pub fn current(&self) -> Preferences {
        // A poisoned lock still holds a whole `Copy` value.
        *self.saved.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Validates and stores `preferences`; the in-memory value changes only once the
    /// file is replaced.
    pub async fn replace(&self, preferences: Preferences) -> Result<(), PreferencesError> {
        preferences
            .validate()
            .map_err(|_| PreferencesError::InvalidPreferences)?;
        let json = serde_json::to_string(&preferences)
            .map_err(|_| PreferencesError::InvalidPreferences)?;
        let _writing = self.writing.lock().await;
        let path = self.path.clone();
        tauri::async_runtime::spawn_blocking(move || crate::shortcuts::save(&path, &json))
            .await
            .map_err(|_| PreferencesError::CommitUncertain)??;
        *self.saved.lock().unwrap_or_else(PoisonError::into_inner) = preferences;
        Ok(())
    }
}

fn read_saved(path: &Path) -> Option<Preferences> {
    let json = crate::shortcuts::load(path).ok()??;
    let preferences: Preferences = serde_json::from_str(&json).ok()?;
    preferences.validate().ok()?;
    Some(preferences)
}

/// The saved preferences with the limits the interface may offer.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesState {
    values: Preferences,
    limits: PreferenceLimits,
}

#[tauri::command]
#[specta::specta]
pub fn load_preferences(store: tauri::State<'_, Arc<PreferencesStore>>) -> PreferencesState {
    PreferencesState {
        values: store.current(),
        limits: PreferenceLimits::current(),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn save_preferences(
    preferences: Preferences,
    store: tauri::State<'_, Arc<PreferencesStore>>,
) -> Result<(), PreferencesError> {
    store.replace(preferences).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::Theme;

    fn temporary_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "hotkey-preferences-{}-{name}/preferences.json",
            std::process::id()
        ))
    }

    fn remove(path: &Path) {
        if let Some(directory) = path.parent() {
            let _ = std::fs::remove_dir_all(directory);
        }
    }

    #[test]
    fn a_missing_file_starts_from_the_defaults() {
        let path = temporary_path("missing");
        assert_eq!(
            PreferencesStore::open(path).current(),
            Preferences::default()
        );
    }

    #[tokio::test]
    async fn saved_preferences_survive_a_restart() {
        let path = temporary_path("restart");
        let store = PreferencesStore::open(path.clone());
        let changed = Preferences {
            theme: Theme::Dark,
            compact: true,
            undo_window_seconds: 30,
            poll_interval_seconds: 120,
            ..Preferences::default()
        };
        store.replace(changed).await.expect("save preferences");
        assert_eq!(store.current(), changed);
        assert_eq!(PreferencesStore::open(path.clone()).current(), changed);
        remove(&path);
    }

    #[tokio::test]
    async fn invalid_preferences_are_refused_and_change_nothing() {
        let path = temporary_path("invalid");
        let store = PreferencesStore::open(path.clone());
        let invalid = Preferences {
            undo_window_seconds: 3600,
            ..Preferences::default()
        };
        assert_eq!(
            store.replace(invalid).await,
            Err(PreferencesError::InvalidPreferences)
        );
        assert_eq!(store.current(), Preferences::default());
        assert!(!path.exists());
        remove(&path);
    }

    #[test]
    fn a_corrupt_or_out_of_range_file_falls_back_to_the_defaults() {
        let path = temporary_path("corrupt");
        std::fs::create_dir_all(path.parent().expect("directory")).expect("create directory");
        let out_of_range = Preferences {
            poll_interval_seconds: 1,
            ..Preferences::default()
        };
        let out_of_range_json = serde_json::to_string(&out_of_range).expect("serialize");
        for contents in ["not json", r#"{"version":1}"#, out_of_range_json.as_str()] {
            std::fs::write(&path, contents).expect("write file");
            assert_eq!(
                PreferencesStore::open(path.clone()).current(),
                Preferences::default()
            );
        }
        remove(&path);
    }
}
