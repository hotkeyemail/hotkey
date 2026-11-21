//! Bounded, validated desktop shortcut preferences with atomic replacement.
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use serde::Serialize;
use specta::Type;
use tauri::Manager;

use crate::shortcut_config::ShortcutConfig;

const MAX_BYTES: usize = 64 * 1024;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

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
        let Some(json) = load(&path)? else {
            return Ok(None);
        };
        let config = ShortcutConfig::from_stored_json(&json)?;
        config.validate()?;
        Ok(Some(config))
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
        let json =
            serde_json::to_string(&config).map_err(|_| ShortcutStorageError::InvalidConfig)?;
        save(&path, &json)
    })
    .await
    .map_err(|_| ShortcutStorageError::CommitUncertain)?
}

fn regular_file_or_missing(path: &Path) -> Result<bool, ShortcutStorageError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(ShortcutStorageError::Unavailable),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(ShortcutStorageError::Unavailable),
    }
}

pub(crate) fn load(path: &Path) -> Result<Option<String>, ShortcutStorageError> {
    load_bounded(path, MAX_BYTES)
}

pub(crate) fn load_bounded(
    path: &Path,
    max_bytes: usize,
) -> Result<Option<String>, ShortcutStorageError> {
    if !regular_file_or_missing(path)? {
        return Ok(None);
    }
    let file = File::open(path).map_err(|_| ShortcutStorageError::Unavailable)?;
    let mut bytes = Vec::new();
    file.take((max_bytes + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| ShortcutStorageError::Unavailable)?;
    if bytes.len() > max_bytes {
        return Err(ShortcutStorageError::TooLarge);
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| ShortcutStorageError::InvalidEncoding)
}

struct TemporaryFile(PathBuf);
impl Drop for TemporaryFile {
    fn drop(&mut self) {
        // Never remove the committed destination. A failed cleanup leaves only
        // an unreferenced bounded temp file, which load never treats as saved.
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn save(path: &Path, config: &str) -> Result<(), ShortcutStorageError> {
    save_bounded(path, config, MAX_BYTES)
}

pub(crate) fn save_bounded(
    path: &Path,
    config: &str,
    max_bytes: usize,
) -> Result<(), ShortcutStorageError> {
    if config.len() > max_bytes {
        return Err(ShortcutStorageError::TooLarge);
    }
    let directory = path.parent().ok_or(ShortcutStorageError::Unavailable)?;
    fs::create_dir_all(directory).map_err(|_| ShortcutStorageError::WriteFailed)?;
    regular_file_or_missing(path)?;
    // Sync the directory's entry as well as the eventual file replacement.
    #[cfg(unix)]
    if let Some(parent) = directory.parent() {
        File::open(parent)
            .and_then(|file| file.sync_all())
            .map_err(|_| ShortcutStorageError::WriteFailed)?;
    }
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary_path = directory.join(format!(".config-{}-{sequence}.tmp", std::process::id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary_path)
        .map_err(|_| ShortcutStorageError::WriteFailed)?;
    let temporary = TemporaryFile(temporary_path);
    file.write_all(config.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|_| ShortcutStorageError::WriteFailed)?;
    drop(file);
    fs::rename(&temporary.0, path).map_err(|_| ShortcutStorageError::WriteFailed)?;
    #[cfg(unix)]
    File::open(directory)
        .and_then(|file| file.sync_all())
        .map_err(|_| ShortcutStorageError::CommitUncertain)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "hotkey-shortcuts-test-{}-{sequence}",
                std::process::id()
            ));
            fs::create_dir(&path).expect("unique test directory must be creatable");
            Self(path)
        }
        fn file(&self) -> PathBuf {
            self.0.join("preferences/shortcuts.json")
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_config_and_atomic_replacement_roundtrip() {
        let dir = TestDirectory::new();
        let path = dir.file();
        assert_eq!(load(&path), Ok(None));
        save(&path, "{\"version\":1}").expect("initial save");
        assert_eq!(load(&path), Ok(Some("{\"version\":1}".into())));
        save(&path, "{\"version\":2}").expect("replacement save");
        assert_eq!(load(&path), Ok(Some("{\"version\":2}".into())));
        assert_eq!(
            fs::read_dir(path.parent().expect("parent"))
                .expect("entries")
                .count(),
            1
        );
    }

    #[test]
    fn oversized_save_preserves_existing_configuration() {
        let dir = TestDirectory::new();
        let path = dir.file();
        save(&path, "original").expect("initial save");
        assert_eq!(
            save(&path, &"x".repeat(MAX_BYTES + 1)),
            Err(ShortcutStorageError::TooLarge)
        );
        assert_eq!(load(&path), Ok(Some("original".into())));
        fs::write(&path, vec![b'x'; MAX_BYTES + 1]).expect("oversized fixture");
        assert_eq!(load(&path), Err(ShortcutStorageError::TooLarge));
    }

    #[test]
    fn corrupt_encoding_and_filesystem_failure_are_visible() {
        let dir = TestDirectory::new();
        let path = dir.file();
        fs::create_dir_all(path.parent().expect("parent")).expect("parent creation");
        fs::write(&path, [255]).expect("corrupt fixture");
        assert_eq!(load(&path), Err(ShortcutStorageError::InvalidEncoding));
        let blocked = dir.0.join("blocked");
        fs::write(&blocked, "file").expect("blocking fixture");
        assert_eq!(
            save(&blocked.join("shortcuts.json"), "new"),
            Err(ShortcutStorageError::WriteFailed)
        );
    }

    #[test]
    fn concurrent_admission_is_bounded_and_released() {
        let storage = ShortcutStorage::default();
        let permit = storage.begin().expect("first admission");
        assert!(matches!(storage.begin(), Err(ShortcutStorageError::Busy)));
        drop(permit);
        assert!(storage.begin().is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_rejected_without_overwriting_target() {
        let dir = TestDirectory::new();
        let target = dir.0.join("target");
        fs::write(&target, "preserved").expect("target fixture");
        let path = dir.0.join("shortcuts.json");
        std::os::unix::fs::symlink(&target, &path).expect("symlink fixture");
        assert_eq!(load(&path), Err(ShortcutStorageError::Unavailable));
        assert_eq!(save(&path, "new"), Err(ShortcutStorageError::Unavailable));
        assert_eq!(
            fs::read_to_string(target).expect("target read"),
            "preserved"
        );
    }
}
