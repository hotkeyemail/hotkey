//! Typed desktop integration boundary. Native diagnostics never cross IPC.
mod links;
mod notifications;
mod startup;

use crate::preference_storage::PreferencesStore;
use serde::Serialize;
use specta::Type;
use startup::{LoginItem, NativeLogin};
use std::sync::{Arc, Mutex, PoisonError};

pub use notifications::{NotificationOpened, NotificationWorker};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum IntegrationError {
    InstalledAppRequired,
    StartupUnavailable,
    StartupUpdateFailed,
    StartupUnconfirmed,
    NotificationSettingsUnavailable,
    TestNotificationFailed,
    AlertLimitReached,
    /// The address is not a web link, so it is not handed to the system.
    LinkNotOpenable,
    BrowserUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum NotificationProblem {
    QueueUnavailable,
    PreparationFailed,
    /// This launch is tracking as many alerts as it may; see `notifications::budget`.
    LimitReached,
}

pub struct DesktopIntegration {
    problem: Mutex<Option<NotificationProblem>>,
    // Explicit user actions serialize OS edits without holding a data lock over awaits.
    editing: tokio::sync::Semaphore,
}

impl DesktopIntegration {
    pub fn new() -> Self {
        Self {
            problem: Mutex::new(None),
            editing: tokio::sync::Semaphore::new(1),
        }
    }
    fn problem(&self) -> Option<NotificationProblem> {
        *self.problem.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn set_problem(&self, problem: Option<NotificationProblem>) {
        *self.problem.lock().unwrap_or_else(PoisonError::into_inner) = problem;
    }
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesktopSettings {
    launch_at_login: startup::LoginState,
    can_register_login: bool,
    notification_problem: Option<NotificationProblem>,
}

fn read_settings(
    app: &tauri::AppHandle,
    integration: &DesktopIntegration,
) -> Result<DesktopSettings, IntegrationError> {
    let login = NativeLogin(app.clone());
    Ok(DesktopSettings {
        launch_at_login: login.state()?,
        can_register_login: login.can_register(),
        notification_problem: integration.problem(),
    })
}

#[tauri::command]
#[specta::specta]
pub async fn desktop_settings(
    app: tauri::AppHandle,
    integration: tauri::State<'_, Arc<DesktopIntegration>>,
) -> Result<DesktopSettings, IntegrationError> {
    let integration = Arc::clone(&integration);
    tauri::async_runtime::spawn_blocking(move || read_settings(&app, &integration))
        .await
        .map_err(|_| IntegrationError::StartupUnavailable)?
}

#[tauri::command]
#[specta::specta]
pub async fn set_launch_at_login(
    enabled: bool,
    app: tauri::AppHandle,
    integration: tauri::State<'_, Arc<DesktopIntegration>>,
) -> Result<DesktopSettings, IntegrationError> {
    let _permit = integration
        .editing
        .acquire()
        .await
        .map_err(|_| IntegrationError::StartupUnavailable)?;
    let integration = Arc::clone(&integration);
    tauri::async_runtime::spawn_blocking(move || {
        startup::apply(&NativeLogin(app.clone()), enabled)?;
        read_settings(&app, &integration)
    })
    .await
    .map_err(|_| IntegrationError::StartupUnavailable)?
}

/// Shows one alert on request, because the plugin cannot read the system's permission
/// on desktop: seeing it is the person's confirmation that alerts reach them.
#[tauri::command]
#[specta::specta]
pub async fn send_test_notification(
    app: tauri::AppHandle,
    worker: tauri::State<'_, NotificationWorker>,
) -> Result<(), IntegrationError> {
    worker.send_test(&app).map_err(|problem| match problem {
        NotificationProblem::LimitReached => IntegrationError::AlertLimitReached,
        _ => IntegrationError::TestNotificationFailed,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn open_notification_settings() -> Result<(), IntegrationError> {
    // Desktop plugin permissions are synthetic Granted, never OS authorization.
    // Opening the OS panel is an explicit user action, not an enable-side prompt.
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(target_os = "macos")]
        return open::that("x-apple.systempreferences:com.apple.Notifications-Settings.extension")
            .map_err(|_| IntegrationError::NotificationSettingsUnavailable);
        #[cfg(not(target_os = "macos"))]
        Err(IntegrationError::NotificationSettingsUnavailable)
    })
    .await
    .map_err(|_| IntegrationError::NotificationSettingsUnavailable)?
}

/// Opens a link the person clicked in a message in the default browser.
#[tauri::command]
#[specta::specta]
pub async fn open_link(url: String) -> Result<(), IntegrationError> {
    if !links::is_web_link(&url) {
        return Err(IntegrationError::LinkNotOpenable);
    }
    tauri::async_runtime::spawn_blocking(move || open::that_detached(url))
        .await
        .map_err(|_| IntegrationError::BrowserUnavailable)?
        .map_err(|_| IntegrationError::BrowserUnavailable)
}
