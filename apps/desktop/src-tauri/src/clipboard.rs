use std::time::Duration;

use hotkey_clipboard::{ClipboardGuard, SystemPasteboard};

use crate::commands::CommandError;

pub type Guard = ClipboardGuard<SystemPasteboard>;

const CLEAR_AFTER: Duration = Duration::from_secs(60);

pub fn guard() -> Guard {
    ClipboardGuard::new(SystemPasteboard, CLEAR_AFTER)
}

#[tauri::command]
#[specta::specta]
pub async fn copy_sensitive_text(
    text: String,
    guard: tauri::State<'_, Guard>,
) -> Result<(), CommandError> {
    guard
        .copy(&text)
        .await
        .map_err(|_| CommandError::OperationUnavailable)
}
