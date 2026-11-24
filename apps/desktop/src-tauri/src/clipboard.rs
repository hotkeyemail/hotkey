use std::time::Duration;

use hotkey_clipboard::{
    ClipboardGuard, MainThread, MainThreadPasteboard, SystemPasteboard, on_main_thread,
};
use tauri::AppHandle;

use crate::commands::CommandError;

pub struct TauriMainThread {
    app: AppHandle,
}

impl MainThread for TauriMainThread {
    fn is_current(&self) -> bool {
        on_main_thread()
    }

    fn run(&self, task: Box<dyn FnOnce() + Send>) {
        let _ = self.app.run_on_main_thread(task);
    }
}

pub type Guard = ClipboardGuard<MainThreadPasteboard<SystemPasteboard, TauriMainThread>>;

const CLEAR_AFTER: Duration = Duration::from_secs(60);

pub fn guard(app: AppHandle) -> Guard {
    ClipboardGuard::new(
        MainThreadPasteboard::new(SystemPasteboard::default(), TauriMainThread { app }),
        CLEAR_AFTER,
    )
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
