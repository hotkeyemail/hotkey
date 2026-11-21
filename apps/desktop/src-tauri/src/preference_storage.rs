//! Durable storage and IPC for [`Preferences`]. The file is replaced atomically
//! (the same routine as shortcut settings) and the saved value is kept in memory,
//! so Rust code such as `send_draft` reads the current preferences without I/O.
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use hotkey_engine::{AccountId, Engine};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::sync::Mutex as AsyncMutex;

use crate::preferences::{
    ExpandedFolder, LabelVisibility, MAX_COLLAPSED_ACCOUNTS, MAX_EXPANDED_FOLDERS,
    MAX_FOLDER_PATH_BYTES, MAX_LABEL_OVERRIDES, PreferenceLimits, Preferences, is_folder_path,
};
use crate::shortcuts::ShortcutStorageError;

// Each path byte needs at most six JSON bytes (a Unicode escape). Per-entry
// allowances cover keys, separators and maximum-width u32 IDs. The fixed fields
// contain only booleans, bounded numbers and enums and fit in 4096 bytes.
const MAX_PREFERENCES_BYTES: usize = MAX_EXPANDED_FOLDERS * (6 * MAX_FOLDER_PATH_BYTES + 64)
    + MAX_LABEL_OVERRIDES * 128
    + MAX_COLLAPSED_ACCOUNTS * 16
    + 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PreferencesError {
    Unavailable,
    InvalidPreferences,
    /// The account to remember is not one the engine has open.
    AccountUnavailable,
    WriteFailed,
    /// Rename succeeded but directory synchronization failed: restart to reconcile.
    CommitUncertain,
}

impl From<ShortcutStorageError> for PreferencesError {
    fn from(error: ShortcutStorageError) -> Self {
        match error {
            ShortcutStorageError::WriteFailed => Self::WriteFailed,
            ShortcutStorageError::CommitUncertain => Self::CommitUncertain,
            ShortcutStorageError::TooLarge
            | ShortcutStorageError::InvalidEncoding
            | ShortcutStorageError::InvalidConfig => Self::InvalidPreferences,
            ShortcutStorageError::Busy | ShortcutStorageError::Unavailable => Self::Unavailable,
        }
    }
}

pub struct PreferencesStore {
    path: PathBuf,
    saved: Mutex<Preferences>,
    /// Serializes writes so the file and the in-memory value cannot diverge.
    writing: AsyncMutex<()>,
}

impl PreferencesStore {
    /// Reads the saved preferences. A missing, unreadable or invalid file starts from
    /// the defaults: preferences must never keep the application from opening, and
    /// the next save replaces the bad file. Runs once at startup, on a tiny file.
    pub fn open(path: PathBuf) -> Self {
        let saved = read_saved(&path).unwrap_or_default();
        Self {
            path,
            saved: Mutex::new(saved),
            writing: AsyncMutex::new(()),
        }
    }

    pub fn current(&self) -> Preferences {
        // A poisoned lock still holds a whole value: writes replace it in one assignment.
        self.saved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Validates and stores `preferences`; the in-memory value changes only once the
    /// file is replaced. The last viewed account and the folded sections are not
    /// settings: they stay as they were.
    pub async fn replace(&self, preferences: Preferences) -> Result<(), PreferencesError> {
        let _writing = self.writing.lock().await;
        let current = self.current();
        let preferences = Preferences {
            last_viewed_account_id: current.last_viewed_account_id,
            collapsed_accounts: current.collapsed_accounts,
            label_visibility: current.label_visibility,
            expanded_folders: current.expanded_folders,
            ..preferences
        };
        self.write(preferences).await
    }

    /// Applies a person's show or hide choices for an account's labels: `Some` sets one,
    /// `None` returns the label to the default rule. Nothing else changes.
    pub async fn set_label_visibility(
        &self,
        account_id: u32,
        changes: &[LabelVisibilityChange],
    ) -> Result<(), PreferencesError> {
        let _writing = self.writing.lock().await;
        let current = self.current();
        let mut label_visibility = current.label_visibility.clone();
        for change in changes {
            label_visibility.retain(|entry| {
                entry.account_id != account_id || entry.mailbox_id != change.mailbox_id
            });
            if let Some(shown) = change.shown {
                label_visibility.push(LabelVisibility {
                    account_id,
                    mailbox_id: change.mailbox_id,
                    shown,
                });
            }
        }
        label_visibility.sort_by_key(|entry| (entry.account_id, entry.mailbox_id));
        if label_visibility == current.label_visibility {
            return Ok(());
        }
        self.write(Preferences {
            label_visibility,
            ..current
        })
        .await
    }

    /// Remembers whether a folder of an account's label tree is open. Nothing else
    /// changes.
    pub async fn set_folder_expanded(
        &self,
        account_id: u32,
        path: &str,
        expanded: bool,
    ) -> Result<(), PreferencesError> {
        let _writing = self.writing.lock().await;
        let current = self.current();
        let mut expanded_folders = current.expanded_folders.clone();
        let position = expanded_folders
            .iter()
            .position(|folder| folder.account_id == account_id && folder.path == path);
        match (position, expanded) {
            (None, true) => {
                if !is_folder_path(path) {
                    return Err(PreferencesError::InvalidPreferences);
                }
                expanded_folders.push(ExpandedFolder {
                    account_id,
                    path: path.to_owned(),
                });
            }
            (Some(position), false) => {
                expanded_folders.remove(position);
            }
            _ => return Ok(()),
        }
        self.write(Preferences {
            expanded_folders,
            ..current
        })
        .await
    }

    /// Remembers the account to open next time. Nothing else changes.
    pub async fn remember_account(&self, account_id: Option<u32>) -> Result<(), PreferencesError> {
        let _writing = self.writing.lock().await;
        let current = self.current();
        if current.last_viewed_account_id == account_id {
            return Ok(());
        }
        self.write(Preferences {
            last_viewed_account_id: account_id,
            ..current
        })
        .await
    }

    /// Folds or unfolds an account's sidebar section. Nothing else changes.
    pub async fn set_account_collapsed(
        &self,
        account_id: u32,
        collapsed: bool,
    ) -> Result<(), PreferencesError> {
        let _writing = self.writing.lock().await;
        let current = self.current();
        let mut collapsed_accounts = current.collapsed_accounts.clone();
        match (collapsed_accounts.binary_search(&account_id), collapsed) {
            (Err(position), true) => collapsed_accounts.insert(position, account_id),
            (Ok(position), false) => {
                collapsed_accounts.remove(position);
            }
            _ => return Ok(()),
        }
        self.write(Preferences {
            collapsed_accounts,
            ..current
        })
        .await
    }

    /// Writes the file, then the in-memory value. The caller holds `writing`.
    async fn write(&self, preferences: Preferences) -> Result<(), PreferencesError> {
        preferences
            .validate()
            .map_err(|_| PreferencesError::InvalidPreferences)?;
        let json = serde_json::to_string(&preferences)
            .map_err(|_| PreferencesError::InvalidPreferences)?;
        let path = self.path.clone();
        tauri::async_runtime::spawn_blocking(move || {
            crate::shortcuts::save_bounded(&path, &json, MAX_PREFERENCES_BYTES)
        })
        .await
        .map_err(|_| PreferencesError::CommitUncertain)??;
        *self.saved.lock().unwrap_or_else(PoisonError::into_inner) = preferences;
        Ok(())
    }
}

fn read_saved(path: &Path) -> Option<Preferences> {
    let json = crate::shortcuts::load_bounded(path, MAX_PREFERENCES_BYTES).ok()??;
    let mut preferences: Preferences = serde_json::from_str(&json).ok()?;
    // A hand-edited file may repeat or misorder the folded accounts; `set_account_collapsed`
    // relies on a sorted, unique list.
    preferences.collapsed_accounts.sort_unstable();
    preferences.collapsed_accounts.dedup();
    // The same for the label choices, which `set_label_visibility` keeps sorted and unique
    // per label; a repeated entry keeps its last choice.
    let mut choices = std::collections::BTreeMap::new();
    for entry in &preferences.label_visibility {
        choices.insert((entry.account_id, entry.mailbox_id), entry.shown);
    }
    preferences.label_visibility = choices
        .into_iter()
        .map(|((account_id, mailbox_id), shown)| LabelVisibility {
            account_id,
            mailbox_id,
            shown,
        })
        .collect();
    preferences.validate().ok()?;
    Some(preferences)
}

/// The saved preferences with the limits the interface may offer.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesState {
    values: Preferences,
    limits: PreferenceLimits,
}

#[tauri::command]
#[specta::specta]
pub fn load_preferences(store: tauri::State<'_, Arc<PreferencesStore>>) -> PreferencesState {
    PreferencesState {
        values: store.current(),
        limits: PreferenceLimits::current(),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn save_preferences(
    preferences: Preferences,
    store: tauri::State<'_, Arc<PreferencesStore>>,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), PreferencesError> {
    let engine = mail.engine();
    store.replace(preferences).await?;
    apply_sync_settings(&store, engine).await;
    Ok(())
}

/// Gives the running sync workers the saved intervals, so a saved change applies
/// without a restart. The saved value was validated, so the engine accepts it.
async fn apply_sync_settings(store: &PreferencesStore, engine: &Engine) {
    let _ = engine
        .update_sync_settings(store.current().sync_settings())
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
    store.remember_account(account_id).await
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
    store.set_account_collapsed(account_id, collapsed).await
}

/// One label's show or hide choice. `shown: None` returns it to the default rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelVisibilityChange {
    pub mailbox_id: u32,
    pub shown: Option<bool>,
}

/// Remembers which of an account's labels the person shows or hides. An account the
/// engine does not know is refused, so a removed account leaves no stale choices behind
/// it, except that returning labels to the default rule is always accepted.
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
    store.set_label_visibility(account_id, &changes).await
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
    store.set_folder_expanded(account_id, &path, expanded).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{SidebarLayout, Theme};

    fn temporary_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "hotkey-preferences-{}-{name}/preferences.json",
            std::process::id()
        ))
    }

    fn remove(path: &Path) {
        if let Some(directory) = path.parent() {
            let _ = std::fs::remove_dir_all(directory);
        }
    }

    #[tokio::test]
    async fn maximum_folder_collections_survive_save_restart_and_settings_changes() {
        let path = temporary_path("maximum-folders");
        let store = PreferencesStore::open(path.clone());
        let preferences = Preferences {
            collapsed_accounts: (0..MAX_COLLAPSED_ACCOUNTS as u32).collect(),
            label_visibility: (0..MAX_LABEL_OVERRIDES as u32)
                .map(|mailbox_id| LabelVisibility {
                    account_id: u32::MAX,
                    mailbox_id,
                    shown: false,
                })
                .collect(),
            expanded_folders: (0..MAX_EXPANDED_FOLDERS as u32)
                .map(|account_id| ExpandedFolder {
                    account_id,
                    // Quotes exercise JSON expansion as well as the path byte cap.
                    path: "\"".repeat(MAX_FOLDER_PATH_BYTES),
                })
                .collect(),
            ..Preferences::default()
        };
        assert_eq!(preferences.validate(), Ok(()));
        let json = serde_json::to_string(&preferences).expect("serialize");
        assert!(json.len() > 64 * 1024);
        assert!(json.len() <= MAX_PREFERENCES_BYTES);
        store
            .write(preferences.clone())
            .await
            .expect("save maximum collections");
        let restarted = PreferencesStore::open(path.clone());
        assert_eq!(restarted.current(), preferences);
        restarted
            .replace(Preferences {
                theme: Theme::Dark,
                ..preferences.clone()
            })
            .await
            .expect("save unrelated setting");
        assert_eq!(
            restarted.current().expanded_folders,
            preferences.expanded_folders
        );
        assert_eq!(restarted.current().theme, Theme::Dark);
        assert_eq!(
            PreferencesStore::open(path.clone()).current(),
            restarted.current()
        );
        remove(&path);
    }

    #[test]
    fn a_missing_file_starts_from_the_defaults() {
        let path = temporary_path("missing");
        assert_eq!(
            PreferencesStore::open(path).current(),
            Preferences::default()
        );
    }

    #[tokio::test]
    async fn saved_preferences_survive_a_restart() {
        let path = temporary_path("restart");
        let store = PreferencesStore::open(path.clone());
        let changed = Preferences {
            theme: Theme::Dark,
            compact: true,
            undo_window_seconds: 30,
            poll_interval_seconds: 120,
            ..Preferences::default()
        };
        store
            .replace(changed.clone())
            .await
            .expect("save preferences");
        assert_eq!(store.current(), changed);
        assert_eq!(PreferencesStore::open(path.clone()).current(), changed);
        remove(&path);
    }

    #[tokio::test]
    async fn the_last_viewed_account_survives_restarts_and_settings_saves() {
        let path = temporary_path("last-account");
        let store = PreferencesStore::open(path.clone());
        store.remember_account(Some(7)).await.expect("remember");
        assert_eq!(
            PreferencesStore::open(path.clone())
                .current()
                .last_viewed_account_id,
            Some(7)
        );

        // The settings screen sends what it loaded earlier, which may be stale.
        let changed = Preferences {
            compact: true,
            last_viewed_account_id: None,
            ..Preferences::default()
        };
        store.replace(changed).await.expect("save preferences");
        let saved = store.current();
        assert!(saved.compact);
        assert_eq!(saved.last_viewed_account_id, Some(7));

        store.remember_account(None).await.expect("forget");
        assert_eq!(store.current().last_viewed_account_id, None);
        remove(&path);
    }

    #[tokio::test]
    async fn folded_accounts_are_kept_sorted_and_survive_restarts_and_settings_saves() {
        let path = temporary_path("collapsed");
        let store = PreferencesStore::open(path.clone());
        store.set_account_collapsed(5, true).await.expect("fold 5");
        store.set_account_collapsed(2, true).await.expect("fold 2");
        store.set_account_collapsed(5, true).await.expect("again");
        assert_eq!(store.current().collapsed_accounts, vec![2, 5]);
        assert_eq!(
            PreferencesStore::open(path.clone())
                .current()
                .collapsed_accounts,
            vec![2, 5]
        );

        // The settings screen sends what it loaded earlier, which may be stale.
        let changed = Preferences {
            sidebar_layout: SidebarLayout::Grouped,
            collapsed_accounts: Vec::new(),
            ..Preferences::default()
        };
        store.replace(changed).await.expect("save preferences");
        assert_eq!(store.current().sidebar_layout, SidebarLayout::Grouped);
        assert_eq!(store.current().collapsed_accounts, vec![2, 5]);

        store.set_account_collapsed(2, false).await.expect("unfold");
        store
            .set_account_collapsed(9, false)
            .await
            .expect("unfolding an unknown account changes nothing");
        assert_eq!(store.current().collapsed_accounts, vec![5]);
        remove(&path);
    }

    #[tokio::test]
    async fn a_hand_edited_list_of_folded_accounts_is_sorted_and_deduplicated_on_load() {
        let path = temporary_path("collapsed-unsorted");
        std::fs::create_dir_all(path.parent().expect("directory")).expect("create directory");
        let mut value = serde_json::to_value(Preferences::default()).expect("serialize");
        value["collapsedAccounts"] = serde_json::json!([5, 2, 5, 2]);
        value["compact"] = true.into();
        std::fs::write(&path, value.to_string()).expect("write file");

        let store = PreferencesStore::open(path.clone());
        assert_eq!(store.current().collapsed_accounts, vec![2, 5]);
        assert!(store.current().compact, "the other settings are kept");
        store.set_account_collapsed(2, false).await.expect("unfold");
        assert_eq!(store.current().collapsed_accounts, vec![5]);
        remove(&path);
    }

    #[tokio::test]
    async fn only_a_bounded_number_of_folded_accounts_is_remembered() {
        let path = temporary_path("collapsed-cap");
        let store = PreferencesStore::open(path.clone());
        let limit = u32::try_from(MAX_COLLAPSED_ACCOUNTS).expect("small limit");
        for id in 0..limit {
            store.set_account_collapsed(id, true).await.expect("fold");
        }
        assert_eq!(
            store.set_account_collapsed(limit, true).await,
            Err(PreferencesError::InvalidPreferences)
        );
        assert_eq!(
            store.current().collapsed_accounts.len(),
            MAX_COLLAPSED_ACCOUNTS
        );
        remove(&path);
    }

    fn change(mailbox_id: u32, shown: Option<bool>) -> LabelVisibilityChange {
        LabelVisibilityChange { mailbox_id, shown }
    }

    #[tokio::test]
    async fn label_choices_are_kept_per_account_survive_restarts_and_settings_saves() {
        let path = temporary_path("label-visibility");
        let store = PreferencesStore::open(path.clone());
        store
            .set_label_visibility(1, &[change(9, Some(false)), change(4, Some(true))])
            .await
            .expect("choose");
        store
            .set_label_visibility(2, &[change(4, Some(false))])
            .await
            .expect("choose in another account");
        // Choosing again replaces the earlier choice for that label.
        store
            .set_label_visibility(1, &[change(9, Some(true))])
            .await
            .expect("change my mind");
        let shown = |account_id, mailbox_id, shown| LabelVisibility {
            account_id,
            mailbox_id,
            shown,
        };
        let expected = vec![shown(1, 4, true), shown(1, 9, true), shown(2, 4, false)];
        assert_eq!(store.current().label_visibility, expected);
        assert_eq!(
            PreferencesStore::open(path.clone())
                .current()
                .label_visibility,
            expected
        );

        // The settings screen sends what it loaded earlier, which may be stale.
        store
            .replace(Preferences {
                compact: true,
                ..Preferences::default()
            })
            .await
            .expect("save preferences");
        assert_eq!(store.current().label_visibility, expected);

        store
            .set_label_visibility(1, &[change(4, None), change(9, None)])
            .await
            .expect("back to the default rule");
        assert_eq!(store.current().label_visibility, vec![shown(2, 4, false)]);
        remove(&path);
    }

    #[tokio::test]
    async fn open_folders_are_remembered_per_account_and_bounded() {
        let path = temporary_path("expanded-folders");
        let store = PreferencesStore::open(path.clone());
        store
            .set_folder_expanded(1, "Clients", true)
            .await
            .expect("open");
        store
            .set_folder_expanded(1, "Clients", true)
            .await
            .expect("again");
        store
            .set_folder_expanded(2, "Clients", true)
            .await
            .expect("open in another account");
        assert_eq!(store.current().expanded_folders.len(), 2);
        assert_eq!(
            PreferencesStore::open(path.clone())
                .current()
                .expanded_folders
                .len(),
            2
        );
        store
            .replace(Preferences::default())
            .await
            .expect("save preferences");
        assert_eq!(store.current().expanded_folders.len(), 2);
        store
            .set_folder_expanded(1, "Clients", false)
            .await
            .expect("close");
        store
            .set_folder_expanded(1, "Never opened", false)
            .await
            .expect("closing an unknown folder changes nothing");
        assert_eq!(store.current().expanded_folders.len(), 1);

        assert_eq!(
            store.set_folder_expanded(1, "", true).await,
            Err(PreferencesError::InvalidPreferences)
        );
        assert_eq!(
            store.set_folder_expanded(1, "bad\npath", true).await,
            Err(PreferencesError::InvalidPreferences)
        );
        for index in 0..MAX_EXPANDED_FOLDERS - 1 {
            store
                .set_folder_expanded(3, &format!("Folder {index}"), true)
                .await
                .expect("open");
        }
        assert_eq!(
            store.set_folder_expanded(3, "One too many", true).await,
            Err(PreferencesError::InvalidPreferences)
        );
        remove(&path);
    }

    #[test]
    fn preferences_saved_before_the_last_account_existed_still_load() {
        let path = temporary_path("older-file");
        std::fs::create_dir_all(path.parent().expect("directory")).expect("create directory");
        let mut value = serde_json::to_value(Preferences::default()).expect("serialize");
        value
            .as_object_mut()
            .expect("object")
            .remove("lastViewedAccountId");
        std::fs::write(&path, value.to_string()).expect("write file");
        assert_eq!(
            PreferencesStore::open(path.clone()).current(),
            Preferences::default()
        );
        remove(&path);
    }

    #[tokio::test]
    async fn invalid_preferences_are_refused_and_change_nothing() {
        let path = temporary_path("invalid");
        let store = PreferencesStore::open(path.clone());
        let invalid = Preferences {
            undo_window_seconds: 3600,
            ..Preferences::default()
        };
        assert_eq!(
            store.replace(invalid).await,
            Err(PreferencesError::InvalidPreferences)
        );
        assert_eq!(store.current(), Preferences::default());
        assert!(!path.exists());
        remove(&path);
    }

    #[test]
    fn a_corrupt_or_out_of_range_file_falls_back_to_the_defaults() {
        let path = temporary_path("corrupt");
        std::fs::create_dir_all(path.parent().expect("directory")).expect("create directory");
        let out_of_range = Preferences {
            poll_interval_seconds: 1,
            ..Preferences::default()
        };
        let out_of_range_json = serde_json::to_string(&out_of_range).expect("serialize");
        for contents in ["not json", r#"{"version":1}"#, out_of_range_json.as_str()] {
            std::fs::write(&path, contents).expect("write file");
            assert_eq!(
                PreferencesStore::open(path.clone()).current(),
                Preferences::default()
            );
        }
        remove(&path);
    }
}
