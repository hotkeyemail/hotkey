//! Durable storage for [`Preferences`]. The file is replaced atomically and the saved
//! value is kept in memory, so a caller reads the current preferences without I/O.
//!
//! Every method blocks on the file system. An async caller runs the write methods on a
//! blocking thread; neither lock is ever held across a wait.
use std::{
    fmt,
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use super::Preferences;
use crate::file::{self, FileError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferencesError {
    Unavailable,
    /// The preferences are outside their limits, or cannot be written as a file.
    Invalid,
    WriteFailed,
    /// The file was replaced but the directory could not be synchronized: restart to
    /// reconcile.
    CommitUncertain,
}

impl fmt::Display for PreferencesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "the preferences file is not available",
            Self::Invalid => "the preferences are not valid",
            Self::WriteFailed => "the preferences could not be written",
            Self::CommitUncertain => "the preferences were written but could not be synchronized",
        })
    }
}

impl std::error::Error for PreferencesError {}

impl From<FileError> for PreferencesError {
    fn from(error: FileError) -> Self {
        match error {
            FileError::WriteFailed => Self::WriteFailed,
            FileError::CommitUncertain => Self::CommitUncertain,
            FileError::TooLarge | FileError::InvalidEncoding => Self::Invalid,
            FileError::Unavailable => Self::Unavailable,
        }
    }
}

pub struct PreferencesStore {
    path: PathBuf,
    saved: Mutex<Preferences>,
    /// Serializes writes so the file and the in-memory value cannot diverge.
    writing: Mutex<()>,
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
            writing: Mutex::new(()),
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
    ///
    /// # Errors
    ///
    /// [`PreferencesError::Invalid`] for values outside their limits, and the failures
    /// of the file write.
    pub fn replace(&self, preferences: Preferences) -> Result<(), PreferencesError> {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let current = self.current();
        let preferences = Preferences {
            last_viewed_account_id: current.last_viewed_account_id,
            collapsed_accounts: current.collapsed_accounts,
            ..preferences
        };
        self.write(preferences)
    }

    /// Remembers the account to open next time. Nothing else changes.
    ///
    /// # Errors
    ///
    /// The failures of the file write.
    pub fn remember_account(&self, account_id: Option<u32>) -> Result<(), PreferencesError> {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let current = self.current();
        if current.last_viewed_account_id == account_id {
            return Ok(());
        }
        self.write(Preferences {
            last_viewed_account_id: account_id,
            ..current
        })
    }

    /// Folds or unfolds an account's sidebar section. Nothing else changes.
    ///
    /// # Errors
    ///
    /// [`PreferencesError::Invalid`] when folding would pass the remembered limit, and
    /// the failures of the file write.
    pub fn set_account_collapsed(
        &self,
        account_id: u32,
        collapsed: bool,
    ) -> Result<(), PreferencesError> {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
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
    }

    /// Writes the file, then the in-memory value. The caller holds `writing`.
    fn write(&self, preferences: Preferences) -> Result<(), PreferencesError> {
        preferences
            .validate()
            .map_err(|_| PreferencesError::Invalid)?;
        let json = serde_json::to_string(&preferences).map_err(|_| PreferencesError::Invalid)?;
        file::write(&self.path, &json)?;
        *self.saved.lock().unwrap_or_else(PoisonError::into_inner) = preferences;
        Ok(())
    }
}

fn read_saved(path: &std::path::Path) -> Option<Preferences> {
    let json = file::read(path).ok()??.text;
    let mut preferences: Preferences = serde_json::from_str(&json).ok()?;
    // A hand-edited file may repeat or misorder the folded accounts; `set_account_collapsed`
    // relies on a sorted, unique list.
    preferences.collapsed_accounts.sort_unstable();
    preferences.collapsed_accounts.dedup();
    preferences.validate().ok()?;
    Some(preferences)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{
        preferences::{MAX_COLLAPSED_ACCOUNTS, SidebarLayout, Theme},
        test_support::TestDirectory,
    };

    fn path(dir: &TestDirectory) -> PathBuf {
        dir.path().join("preferences.json")
    }

    #[test]
    fn a_missing_file_starts_from_the_defaults() {
        let dir = TestDirectory::new();
        assert_eq!(
            PreferencesStore::open(path(&dir)).current(),
            Preferences::default()
        );
    }

    #[test]
    fn saved_preferences_survive_a_restart() {
        let dir = TestDirectory::new();
        let store = PreferencesStore::open(path(&dir));
        let changed = Preferences {
            theme: Theme::Dark,
            compact: true,
            undo_window_seconds: 30,
            poll_interval_seconds: 120,
            ..Preferences::default()
        };
        store.replace(changed.clone()).expect("save preferences");
        assert_eq!(store.current(), changed);
        assert_eq!(PreferencesStore::open(path(&dir)).current(), changed);
    }

    #[test]
    fn the_last_viewed_account_survives_restarts_and_settings_saves() {
        let dir = TestDirectory::new();
        let store = PreferencesStore::open(path(&dir));
        store.remember_account(Some(7)).expect("remember");
        assert_eq!(
            PreferencesStore::open(path(&dir))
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
        store.replace(changed).expect("save preferences");
        let saved = store.current();
        assert!(saved.compact);
        assert_eq!(saved.last_viewed_account_id, Some(7));

        store.remember_account(None).expect("forget");
        assert_eq!(store.current().last_viewed_account_id, None);
    }

    #[test]
    fn folded_accounts_are_kept_sorted_and_survive_restarts_and_settings_saves() {
        let dir = TestDirectory::new();
        let store = PreferencesStore::open(path(&dir));
        store.set_account_collapsed(5, true).expect("fold 5");
        store.set_account_collapsed(2, true).expect("fold 2");
        store.set_account_collapsed(5, true).expect("again");
        assert_eq!(store.current().collapsed_accounts, vec![2, 5]);
        assert_eq!(
            PreferencesStore::open(path(&dir))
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
        store.replace(changed).expect("save preferences");
        assert_eq!(store.current().sidebar_layout, SidebarLayout::Grouped);
        assert_eq!(store.current().collapsed_accounts, vec![2, 5]);

        store.set_account_collapsed(2, false).expect("unfold");
        store
            .set_account_collapsed(9, false)
            .expect("unfolding an unknown account changes nothing");
        assert_eq!(store.current().collapsed_accounts, vec![5]);
    }

    #[test]
    fn a_hand_edited_list_of_folded_accounts_is_sorted_and_deduplicated_on_load() {
        let dir = TestDirectory::new();
        let mut value = serde_json::to_value(Preferences::default()).expect("serialize");
        value["collapsedAccounts"] = serde_json::json!([5, 2, 5, 2]);
        value["compact"] = true.into();
        fs::write(path(&dir), value.to_string()).expect("write file");

        let store = PreferencesStore::open(path(&dir));
        assert_eq!(store.current().collapsed_accounts, vec![2, 5]);
        assert!(store.current().compact, "the other settings are kept");
        store.set_account_collapsed(2, false).expect("unfold");
        assert_eq!(store.current().collapsed_accounts, vec![5]);
    }

    #[test]
    fn only_a_bounded_number_of_folded_accounts_is_remembered() {
        let dir = TestDirectory::new();
        let store = PreferencesStore::open(path(&dir));
        let limit = u32::try_from(MAX_COLLAPSED_ACCOUNTS).expect("small limit");
        for id in 0..limit {
            store.set_account_collapsed(id, true).expect("fold");
        }
        assert_eq!(
            store.set_account_collapsed(limit, true),
            Err(PreferencesError::Invalid)
        );
        assert_eq!(
            store.current().collapsed_accounts.len(),
            MAX_COLLAPSED_ACCOUNTS
        );
    }

    #[test]
    fn preferences_saved_before_the_last_account_existed_still_load() {
        let dir = TestDirectory::new();
        let mut value = serde_json::to_value(Preferences::default()).expect("serialize");
        value
            .as_object_mut()
            .expect("object")
            .remove("lastViewedAccountId");
        fs::write(path(&dir), value.to_string()).expect("write file");
        assert_eq!(
            PreferencesStore::open(path(&dir)).current(),
            Preferences::default()
        );
    }

    #[test]
    fn invalid_preferences_are_refused_and_change_nothing() {
        let dir = TestDirectory::new();
        let store = PreferencesStore::open(path(&dir));
        let invalid = Preferences {
            undo_window_seconds: 3600,
            ..Preferences::default()
        };
        assert_eq!(store.replace(invalid), Err(PreferencesError::Invalid));
        assert_eq!(store.current(), Preferences::default());
        assert!(!path(&dir).exists());
    }

    #[test]
    fn a_corrupt_or_out_of_range_file_falls_back_to_the_defaults() {
        let dir = TestDirectory::new();
        let out_of_range = Preferences {
            poll_interval_seconds: 1,
            ..Preferences::default()
        };
        let out_of_range_json = serde_json::to_string(&out_of_range).expect("serialize");
        for contents in ["not json", r#"{"version":1}"#, out_of_range_json.as_str()] {
            fs::write(path(&dir), contents).expect("write file");
            assert_eq!(
                PreferencesStore::open(path(&dir)).current(),
                Preferences::default()
            );
        }
    }
}
