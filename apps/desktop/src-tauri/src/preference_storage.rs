//! IPC for [`Preferences`]. The schema, its limits and the durable store live in
//! `hotkey-dotfiles`; this module runs the store's blocking calls off the interface
//! thread and maps its failures to the generated error type.
use std::sync::Arc;

pub use hotkey_dotfiles::preferences::PreferencesStore;
use hotkey_dotfiles::preferences::{PreferenceLimits, Preferences, PreferencesError as StoreError};
use hotkey_engine::AccountId;
use hotkey_mail::MailRuntime;
use serde::Serialize;
use specta::Type;

use crate::config_files::ConfigFileStatus;
use crate::configuration::{Configuration, Target};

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
    save(preferences, baseline, store.inner(), mail.engine()).await
}

/// Persists an edit before applying the merged preferences to running workers.
pub(crate) async fn save(
    preferences: Preferences,
    baseline: Preferences,
    store: &Arc<PreferencesStore>,
    engine: &impl Target,
) -> Result<(), PreferencesError> {
    blocking(store, move |store| store.replace(preferences, &baseline)).await?;
    Configuration(store)
        .apply(engine)
        .await
        .map_err(|_| PreferencesError::Unavailable)
}

/// Records which account the sidebar is filtered to (`None` is All Accounts), so the next
/// launch starts there. An account the engine does not know is refused.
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
    use super::*;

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
