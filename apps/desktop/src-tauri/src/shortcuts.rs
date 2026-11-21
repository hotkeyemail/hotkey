//! IPC for the shortcut settings. The schema, its validation and the durable file live
//! in `hotkey-dotfiles`; this module admits one save at a time, runs the file work on a
//! blocking thread and maps failures to the generated error type.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use hotkey_dotfiles::shortcuts::{
    ShortcutCommandId, ShortcutConfig, ShortcutError, ShortcutPreset, ShortcutStore,
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::config_files::ConfigFileStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ShortcutStorageError {
    Busy,
    Unavailable,
    TooLarge,
    InvalidConfig,
    /// `shortcuts.toml` is not valid, so nothing was saved and the file is as the person
    /// left it.
    FileInvalid,
    WriteFailed,
    /// Rename succeeded but directory synchronization failed: reload to reconcile.
    CommitUncertain,
}

impl From<ShortcutError> for ShortcutStorageError {
    fn from(error: ShortcutError) -> Self {
        match error {
            ShortcutError::Unavailable => Self::Unavailable,
            ShortcutError::TooLarge => Self::TooLarge,
            ShortcutError::InvalidConfig => Self::InvalidConfig,
            ShortcutError::FileInvalid => Self::FileInvalid,
            ShortcutError::WriteFailed => Self::WriteFailed,
            ShortcutError::CommitUncertain => Self::CommitUncertain,
        }
    }
}

#[derive(Default)]
pub struct ShortcutStorage(Arc<AtomicBool>);

struct Permit(Arc<AtomicBool>);
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
impl ShortcutStorage {
    fn begin(&self) -> Result<Permit, ShortcutStorageError> {
        self.0
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| ShortcutStorageError::Busy)?;
        Ok(Permit(Arc::clone(&self.0)))
    }
}

/// The shortcut settings in use and the health of the file they came from.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutsState {
    config: ShortcutConfig,
    file: ConfigFileStatus,
}

/// An override the editor explicitly removed. Omitted overrides are not removals:
/// they may have been added by an outside editor after the draft was opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShortcutOverrideRemoval {
    pub preset: ShortcutPreset,
    pub command: ShortcutCommandId,
}

pub fn shortcuts_state(store: &ShortcutStore) -> ShortcutsState {
    let (config, status) = store.state();
    ShortcutsState {
        config,
        file: ConfigFileStatus::new(store.path(), status),
    }
}

#[tauri::command]
#[specta::specta]
pub fn load_shortcuts(store: tauri::State<'_, Arc<ShortcutStore>>) -> ShortcutsState {
    shortcuts_state(&store)
}

#[tauri::command]
#[specta::specta]
pub async fn save_shortcuts(
    config: ShortcutConfig,
    baseline: ShortcutConfig,
    removals: Vec<ShortcutOverrideRemoval>,
    store: tauri::State<'_, Arc<ShortcutStore>>,
    storage: tauri::State<'_, ShortcutStorage>,
) -> Result<ShortcutsState, ShortcutStorageError> {
    config
        .validate()
        .map_err(|_| ShortcutStorageError::InvalidConfig)?;
    let permit = storage.begin()?;
    let store = Arc::clone(store.inner());
    tauri::async_runtime::spawn_blocking(move || {
        // The worker owns admission until I/O finishes, even if its caller cancels.
        let _permit = permit;
        let removals: Vec<_> = removals
            .iter()
            .map(|removal| (removal.preset, removal.command))
            .collect();
        store
            .save(config, &baseline, &removals)
            .map_err(ShortcutStorageError::from)?;
        Ok(shortcuts_state(&store))
    })
    .await
    .map_err(|_| ShortcutStorageError::CommitUncertain)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_admission_is_bounded_and_released() {
        let storage = ShortcutStorage::default();
        let permit = storage.begin().expect("first admission");
        assert!(matches!(storage.begin(), Err(ShortcutStorageError::Busy)));
        drop(permit);
        assert!(storage.begin().is_ok());
    }

    #[test]
    fn every_failure_of_the_crate_has_a_generated_error() {
        assert_eq!(
            ShortcutStorageError::from(ShortcutError::InvalidConfig),
            ShortcutStorageError::InvalidConfig
        );
        assert_eq!(
            ShortcutStorageError::from(ShortcutError::FileInvalid),
            ShortcutStorageError::FileInvalid
        );
        assert_eq!(
            ShortcutStorageError::from(ShortcutError::CommitUncertain),
            ShortcutStorageError::CommitUncertain
        );
    }
}
