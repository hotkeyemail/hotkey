//! IPC for the shortcut settings. The schema, its validation and the durable file live
//! in `hotkey-dotfiles`; this module admits one request at a time, runs the file work on
//! a blocking thread and maps failures to the generated error type.
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use hotkey_dotfiles::shortcuts::{ShortcutConfig, ShortcutError};
use serde::Serialize;
use specta::Type;
use tauri::Manager;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ShortcutStorageError {
    Busy,
    Unavailable,
    TooLarge,
    InvalidEncoding,
    InvalidConfig,
    WriteFailed,
    /// Rename succeeded but directory synchronization failed: reload to reconcile.
    CommitUncertain,
}

impl From<ShortcutError> for ShortcutStorageError {
    fn from(error: ShortcutError) -> Self {
        match error {
            ShortcutError::Unavailable => Self::Unavailable,
            ShortcutError::TooLarge => Self::TooLarge,
            ShortcutError::InvalidEncoding => Self::InvalidEncoding,
            ShortcutError::InvalidConfig => Self::InvalidConfig,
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

fn config_path(app: &tauri::AppHandle) -> Result<PathBuf, ShortcutStorageError> {
    app.path()
        .app_config_dir()
        .map(|dir| dir.join("shortcuts.json"))
        .map_err(|_| ShortcutStorageError::Unavailable)
}

#[tauri::command]
#[specta::specta]
pub async fn load_shortcuts(
    app: tauri::AppHandle,
    storage: tauri::State<'_, ShortcutStorage>,
) -> Result<Option<ShortcutConfig>, ShortcutStorageError> {
    let permit = storage.begin()?;
    let path = config_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        // The worker owns admission until I/O finishes, even if its caller cancels.
        let _permit = permit;
        hotkey_dotfiles::shortcuts::load(&path).map_err(ShortcutStorageError::from)
    })
    .await
    .map_err(|_| ShortcutStorageError::Unavailable)?
}

#[tauri::command]
#[specta::specta]
pub async fn save_shortcuts(
    config: ShortcutConfig,
    app: tauri::AppHandle,
    storage: tauri::State<'_, ShortcutStorage>,
) -> Result<(), ShortcutStorageError> {
    config.validate()?;
    let permit = storage.begin()?;
    let path = config_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        hotkey_dotfiles::shortcuts::save(&path, &config).map_err(ShortcutStorageError::from)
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
            ShortcutStorageError::from(ShortcutError::CommitUncertain),
            ShortcutStorageError::CommitUncertain
        );
    }
}
