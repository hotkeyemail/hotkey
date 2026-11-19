//! Facts about this build that the interface shows or gates on.
use serde::Serialize;
use specta::Type;

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    /// From the Cargo package version, the single source of the app version.
    version: String,
    /// Developer surfaces (metrics, sync inspector, devtools) exist only in debug builds.
    debug_build: bool,
}

#[tauri::command]
#[specta::specta]
pub fn app_info(app: tauri::AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        debug_build: cfg!(debug_assertions),
    }
}
