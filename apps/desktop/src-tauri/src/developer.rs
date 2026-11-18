//! Local diagnostics exposed only to the trusted application window.
use serde::Serialize;
use specta::Type;

#[derive(Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DeveloperError {
    DebugBuildRequired,
}

/// Empty round trip: measures transport overhead without accessing mail.
#[tauri::command]
#[specta::specta]
pub fn bridge_ping() {}

/// Whether this native build permits opening the webview inspector.
#[tauri::command]
#[specta::specta]
pub fn developer_tools_available() -> bool {
    cfg!(debug_assertions)
}

#[tauri::command]
#[specta::specta]
pub fn open_developer_tools(window: tauri::WebviewWindow) -> Result<(), DeveloperError> {
    if !cfg!(debug_assertions) {
        return Err(DeveloperError::DebugBuildRequired);
    }
    #[cfg(debug_assertions)]
    window.open_devtools();
    #[cfg(not(debug_assertions))]
    let _ = window;
    Ok(())
}
