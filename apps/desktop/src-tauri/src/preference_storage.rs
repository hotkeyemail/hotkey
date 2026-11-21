//! IPC for [`Preferences`]. The schema, its limits and the durable store live in
//! `hotkey-dotfiles`; this module runs the store's blocking calls off the interface
//! thread, maps its failures to the generated error type and gives the running sync
//! workers the saved intervals.
use std::sync::Arc;

pub use hotkey_dotfiles::preferences::PreferencesStore;
use hotkey_dotfiles::preferences::{PreferenceLimits, Preferences, PreferencesError as StoreError};
use hotkey_engine::{AccountId, Engine, SyncSettings};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::config_files::ConfigFileStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PreferencesError {
    Unavailable,
    InvalidPreferences,
    /// `config.toml` is not valid, so nothing was saved and the file is as the person left it.
    FileInvalid,
    /// The account to remember is not one the engine has open.
    AccountUnavailable,
    WriteFailed,
    /// Rename succeeded but directory synchronization failed: restart to reconcile.
    CommitUncertain,
}

impl From<StoreError> for PreferencesError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Unavailable => Self::Unavailable,
            StoreError::Invalid => Self::InvalidPreferences,
            StoreError::FileInvalid => Self::FileInvalid,
            StoreError::WriteFailed => Self::WriteFailed,
            StoreError::CommitUncertain => Self::CommitUncertain,
        }
    }
}

/// The engine's synchronization settings with these preferences applied. Settings the
/// person cannot change keep the engine's values.
pub fn sync_settings(preferences: &Preferences) -> SyncSettings {
    SyncSettings {
        poll_interval: preferences.poll_interval(),
        uncertain_recheck_interval: preferences.uncertain_recheck_interval(),
        draft_push_delay: preferences.draft_push_delay(),
        ..SyncSettings::default()
    }
}

/// Runs a blocking store call on a blocking thread, so the file system never stalls the
/// interface. The store's own locks are released before this returns.
async fn blocking(
    store: &Arc<PreferencesStore>,
    work: impl FnOnce(&PreferencesStore) -> Result<(), StoreError> + Send + 'static,
) -> Result<(), PreferencesError> {
    let store = Arc::clone(store);
    tauri::async_runtime::spawn_blocking(move || work(&store))
        .await
        .map_err(|_| PreferencesError::CommitUncertain)?
        .map_err(PreferencesError::from)
}

/// The saved preferences with the limits the interface may offer and the health of
/// the file they came from.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesState {
    values: Preferences,
    limits: PreferenceLimits,
    file: ConfigFileStatus,
}

pub fn preferences_state(store: &PreferencesStore) -> PreferencesState {
    let (values, status) = store.state();
    PreferencesState {
        values,
        limits: PreferenceLimits::current(),
        file: ConfigFileStatus::new(store.config_path(), status),
    }
}

#[tauri::command]
#[specta::specta]
pub fn load_preferences(store: tauri::State<'_, Arc<PreferencesStore>>) -> PreferencesState {
    preferences_state(&store)
}

#[tauri::command]
#[specta::specta]
pub async fn save_preferences(
    preferences: Preferences,
    baseline: Preferences,
    store: tauri::State<'_, Arc<PreferencesStore>>,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), PreferencesError> {
    let engine = mail.engine();
    blocking(store.inner(), move |store| {
        store.replace(preferences, &baseline)
    })
    .await?;
    apply_sync_settings(&store, engine).await;
    Ok(())
}

/// Gives the running sync workers the saved intervals, so a saved change applies
/// without a restart. The saved value was validated, so the engine accepts it.
pub async fn apply_sync_settings(store: &PreferencesStore, engine: &Engine) {
    let _ = engine
        .update_sync_settings(sync_settings(&store.current()))
        .await;
}

/// Records the account the person is viewing, so the next launch starts there. An
/// account the engine does not know is refused.
#[tauri::command]
#[specta::specta]
pub async fn set_last_viewed_account(
    account_id: Option<u32>,
    store: tauri::State<'_, Arc<PreferencesStore>>,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), PreferencesError> {
    let engine = mail.engine();
    if let Some(id) = account_id
        && !engine
            .accounts()
            .iter()
            .any(|account| account.id == AccountId(id))
    {
        return Err(PreferencesError::AccountUnavailable);
    }
    blocking(store.inner(), move |store| {
        store.remember_account(account_id)
    })
    .await
}

/// Remembers whether an account's sidebar section is folded. An account the engine does
/// not know is refused, except to unfold it, so a removed account's entry can be cleared.
#[tauri::command]
#[specta::specta]
pub async fn set_account_collapsed(
    account_id: u32,
    collapsed: bool,
    store: tauri::State<'_, Arc<PreferencesStore>>,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), PreferencesError> {
    let known = mail
        .engine()
        .accounts()
        .iter()
        .any(|account| account.id == AccountId(account_id));
    if collapsed && !known {
        return Err(PreferencesError::AccountUnavailable);
    }
    blocking(store.inner(), move |store| {
        store.set_account_collapsed(account_id, collapsed)
    })
    .await
}

/// One label's show or hide choice. `None` returns it to the default rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelVisibilityChange {
    pub mailbox_id: u32,
    pub shown: Option<bool>,
}

/// Remembers which of an account's labels the person shows or hides.
#[tauri::command]
#[specta::specta]
pub async fn set_label_visibility(
    account_id: u32,
    changes: Vec<LabelVisibilityChange>,
    store: tauri::State<'_, Arc<PreferencesStore>>,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), PreferencesError> {
    let known = mail
        .engine()
        .accounts()
        .iter()
        .any(|account| account.id == AccountId(account_id));
    if !known && changes.iter().any(|change| change.shown.is_some()) {
        return Err(PreferencesError::AccountUnavailable);
    }
    let changes: Vec<(u32, Option<bool>)> = changes
        .into_iter()
        .map(|change| (change.mailbox_id, change.shown))
        .collect();
    blocking(store.inner(), move |store| {
        store.set_label_visibility(account_id, &changes)
    })
    .await
}

/// Remembers whether a folder of an account's label tree is open.
#[tauri::command]
#[specta::specta]
pub async fn set_folder_expanded(
    account_id: u32,
    path: String,
    expanded: bool,
    store: tauri::State<'_, Arc<PreferencesStore>>,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), PreferencesError> {
    let known = mail
        .engine()
        .accounts()
        .iter()
        .any(|account| account.id == AccountId(account_id));
    if expanded && !known {
        return Err(PreferencesError::AccountUnavailable);
    }
    blocking(store.inner(), move |store| {
        store.set_folder_expanded(account_id, &path, expanded)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hotkey_dotfiles::preferences::{
        DEFAULT_DRAFT_PUSH_DELAY_SECONDS, DEFAULT_POLL_INTERVAL_SECONDS,
        DEFAULT_UNCERTAIN_RECHECK_SECONDS, DEFAULT_UNDO_WINDOW_SECONDS, MAX_UNDO_WINDOW_SECONDS,
    };
    use hotkey_engine::{DEFAULT_UNDO_WINDOW, MAX_UNDO_WINDOW};

    use super::*;

    #[test]
    fn the_defaults_and_the_cap_match_the_engines() {
        let engine = SyncSettings::default();
        let seconds = |duration: Duration| u32::try_from(duration.as_secs()).expect("small");
        assert_eq!(DEFAULT_UNDO_WINDOW_SECONDS, seconds(DEFAULT_UNDO_WINDOW));
        assert_eq!(MAX_UNDO_WINDOW_SECONDS, seconds(MAX_UNDO_WINDOW));
        assert_eq!(DEFAULT_POLL_INTERVAL_SECONDS, seconds(engine.poll_interval));
        assert_eq!(
            DEFAULT_UNCERTAIN_RECHECK_SECONDS,
            seconds(engine.uncertain_recheck_interval)
        );
        assert_eq!(
            DEFAULT_DRAFT_PUSH_DELAY_SECONDS,
            seconds(engine.draft_push_delay)
        );
        assert_eq!(Preferences::default().undo_window(), DEFAULT_UNDO_WINDOW);
        assert_eq!(sync_settings(&Preferences::default()), engine);
    }

    #[test]
    fn preferences_are_applied_to_the_engines_sync_settings() {
        let preferences = Preferences {
            poll_interval_seconds: 300,
            uncertain_recheck_seconds: 120,
            draft_push_delay_seconds: 20,
            ..Preferences::default()
        };
        let settings = sync_settings(&preferences);
        assert_eq!(settings.poll_interval, Duration::from_secs(300));
        assert_eq!(
            settings.uncertain_recheck_interval,
            Duration::from_secs(120)
        );
        assert_eq!(settings.draft_push_delay, Duration::from_secs(20));
        // Settings the person cannot change keep the engine's values.
        assert_eq!(settings.page_size, SyncSettings::default().page_size);
    }

    #[test]
    fn every_store_failure_has_a_generated_error() {
        assert_eq!(
            PreferencesError::from(StoreError::Invalid),
            PreferencesError::InvalidPreferences
        );
        assert_eq!(
            PreferencesError::from(StoreError::FileInvalid),
            PreferencesError::FileInvalid
        );
        assert_eq!(
            PreferencesError::from(StoreError::CommitUncertain),
            PreferencesError::CommitUncertain
        );
    }
}
