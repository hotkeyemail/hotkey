//! The machine-local part of the preferences: the account last viewed and the folded
//! sidebar sections. Both hold local account ids, so they stay out of the settings file
//! that a person keeps in a dotfiles repository.
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};

use super::{MAX_COLLAPSED_ACCOUNTS, PreferencesError};
use crate::file;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct State {
    pub last_viewed_account_id: Option<u32>,
    /// Sorted and unique: `set_account_collapsed` relies on it.
    pub collapsed_accounts: Vec<u32>,
}

/// `state.json`, replaced atomically, with the saved value kept in memory.
pub struct StateStore {
    path: PathBuf,
    saved: Mutex<State>,
    /// Serializes writes; `true` requires reconciliation and a durable replacement.
    writing: Mutex<bool>,
}

impl StateStore {
    /// Reads the saved state. A missing, unreadable or invalid file starts empty: the
    /// state is a convenience and must never keep the application from opening.
    pub fn open(path: PathBuf) -> Self {
        let saved = read_saved(&path).unwrap_or_default();
        Self {
            path,
            saved: Mutex::new(saved),
            writing: Mutex::new(false),
        }
    }

    pub fn current(&self) -> State {
        // A poisoned lock still holds a whole value: writes replace it in one assignment.
        self.saved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn remember_account(&self, account_id: Option<u32>) -> Result<(), PreferencesError> {
        let mut reconcile = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        self.reconcile(*reconcile)?;
        let current = self.current();
        if current.last_viewed_account_id == account_id && !*reconcile {
            return Ok(());
        }
        self.write(
            State {
                last_viewed_account_id: account_id,
                ..current
            },
            &mut reconcile,
            file::write,
        )
    }

    pub fn set_account_collapsed(
        &self,
        account_id: u32,
        collapsed: bool,
    ) -> Result<(), PreferencesError> {
        let mut reconcile = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        self.reconcile(*reconcile)?;
        let current = self.current();
        let mut collapsed_accounts = current.collapsed_accounts.clone();
        match (collapsed_accounts.binary_search(&account_id), collapsed) {
            (Err(position), true) => collapsed_accounts.insert(position, account_id),
            (Ok(position), false) => {
                collapsed_accounts.remove(position);
            }
            _ if !*reconcile => return Ok(()),
            _ => {}
        }
        self.write(
            State {
                collapsed_accounts,
                ..current
            },
            &mut reconcile,
            file::write,
        )
    }

    /// Reconciles an uncertain replacement before accepting any later mutation.
    fn reconcile(&self, needed: bool) -> Result<(), PreferencesError> {
        if needed {
            let state = read_saved(&self.path).ok_or(PreferencesError::Unavailable)?;
            *self.saved.lock().unwrap_or_else(PoisonError::into_inner) = state;
            // Reading reconciles values, but only a durable replacement settles the
            // uncertain commit. A repeated same-value request must persist it too.
        }
        Ok(())
    }

    /// Writes the file, then the in-memory value. The caller holds `writing`.
    fn write(
        &self,
        state: State,
        reconcile: &mut bool,
        write: impl FnOnce(&Path, &str) -> Result<file::FileStamp, file::FileError>,
    ) -> Result<(), PreferencesError> {
        if state.collapsed_accounts.len() > MAX_COLLAPSED_ACCOUNTS {
            return Err(PreferencesError::Invalid);
        }
        let json = serde_json::to_string(&state).map_err(|_| PreferencesError::Invalid)?;
        if let Err(error) = write(&self.path, &json) {
            if error == file::FileError::CommitUncertain {
                *reconcile = true;
            }
            return Err(error.into());
        }
        *self.saved.lock().unwrap_or_else(PoisonError::into_inner) = state;
        *reconcile = false;
        Ok(())
    }
}

fn read_saved(path: &Path) -> Option<State> {
    let json = file::read(path).ok()??.text;
    let mut state: State = serde_json::from_str(&json).ok()?;
    // A hand-edited file may repeat or misorder the folded accounts.
    state.collapsed_accounts.sort_unstable();
    state.collapsed_accounts.dedup();
    (state.collapsed_accounts.len() <= MAX_COLLAPSED_ACCOUNTS).then_some(state)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::test_support::TestDirectory;

    fn path(dir: &TestDirectory) -> PathBuf {
        dir.path().join("state.json")
    }

    fn uncertain_account_write(store: &StateStore) {
        let mut reconcile = store.writing.lock().expect("lock");
        let result = store.write(
            State {
                last_viewed_account_id: Some(7),
                ..store.current()
            },
            &mut reconcile,
            |path, json| {
                file::write(path, json)?;
                Err(file::FileError::CommitUncertain)
            },
        );
        assert_eq!(result, Err(PreferencesError::CommitUncertain));
    }

    #[test]
    fn a_repeated_account_request_makes_an_uncertain_commit_durable() {
        let dir = TestDirectory::new();
        let store = StateStore::open(path(&dir));
        uncertain_account_write(&store);
        assert!(*store.writing.lock().expect("lock"));
        let old_time =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        fs::File::options()
            .write(true)
            .open(path(&dir))
            .expect("open")
            .set_modified(old_time)
            .expect("old mtime");
        store
            .remember_account(Some(7))
            .expect("retry replacement and sync");
        assert_ne!(
            fs::metadata(path(&dir))
                .expect("metadata")
                .modified()
                .expect("mtime"),
            old_time
        );
        assert!(!*store.writing.lock().expect("lock"));
        assert_eq!(
            StateStore::open(path(&dir))
                .current()
                .last_viewed_account_id,
            Some(7)
        );
    }

    #[test]
    fn a_failed_replacement_keeps_the_uncertain_commit_pending() {
        let dir = TestDirectory::new();
        let store = StateStore::open(path(&dir));
        uncertain_account_write(&store);
        {
            let mut pending = store.writing.lock().expect("lock");
            store.reconcile(*pending).expect("read committed values");
            assert!(*pending, "reading does not prove durability");
            assert_eq!(
                store.write(store.current(), &mut pending, |_, _| Err(
                    file::FileError::WriteFailed
                )),
                Err(PreferencesError::WriteFailed)
            );
            assert!(
                *pending,
                "failed replacement does not clear the pending commit"
            );
        }
        store.remember_account(Some(7)).expect("retry");
        assert!(!*store.writing.lock().expect("lock"));
    }

    #[test]
    fn a_no_op_sidebar_request_also_settles_an_uncertain_commit() {
        let dir = TestDirectory::new();
        let store = StateStore::open(path(&dir));
        uncertain_account_write(&store);
        store
            .set_account_collapsed(2, false)
            .expect("retry replacement and sync");
        assert!(!*store.writing.lock().expect("lock"));
        assert_eq!(
            StateStore::open(path(&dir))
                .current()
                .last_viewed_account_id,
            Some(7)
        );
    }

    #[test]
    fn an_uncertain_write_is_reconciled_before_a_different_mutation() {
        let dir = TestDirectory::new();
        let store = StateStore::open(path(&dir));
        uncertain_account_write(&store);
        store.set_account_collapsed(2, true).expect("fold");
        assert_eq!(store.current().last_viewed_account_id, Some(7));
        assert_eq!(StateStore::open(path(&dir)).current(), store.current());
    }

    #[test]
    fn failed_reconciliation_blocks_mutations_until_the_file_can_be_read() {
        let dir = TestDirectory::new();
        let store = StateStore::open(path(&dir));
        uncertain_account_write(&store);
        fs::write(path(&dir), "broken").expect("corrupt");
        assert_eq!(
            store.set_account_collapsed(2, true),
            Err(PreferencesError::Unavailable)
        );
        assert_eq!(fs::read_to_string(path(&dir)).expect("file"), "broken");
        fs::write(path(&dir), r#"{"lastViewedAccountId":7}"#).expect("repair");
        store.set_account_collapsed(2, true).expect("fold");
        assert_eq!(store.current().last_viewed_account_id, Some(7));
    }

    #[test]
    fn the_last_viewed_account_survives_restarts() {
        let dir = TestDirectory::new();
        let store = StateStore::open(path(&dir));
        assert_eq!(store.current(), State::default());
        store.remember_account(Some(7)).expect("remember");
        assert_eq!(
            StateStore::open(path(&dir))
                .current()
                .last_viewed_account_id,
            Some(7)
        );
        store.remember_account(None).expect("forget");
        assert_eq!(store.current().last_viewed_account_id, None);
    }

    #[test]
    fn folded_accounts_are_kept_sorted_and_survive_restarts() {
        let dir = TestDirectory::new();
        let store = StateStore::open(path(&dir));
        store.set_account_collapsed(5, true).expect("fold 5");
        store.set_account_collapsed(2, true).expect("fold 2");
        store.set_account_collapsed(5, true).expect("again");
        assert_eq!(store.current().collapsed_accounts, vec![2, 5]);
        assert_eq!(
            StateStore::open(path(&dir)).current().collapsed_accounts,
            vec![2, 5]
        );
        store.set_account_collapsed(2, false).expect("unfold");
        store
            .set_account_collapsed(9, false)
            .expect("unfolding an unknown account changes nothing");
        assert_eq!(store.current().collapsed_accounts, vec![5]);
    }

    #[test]
    fn a_hand_edited_list_of_folded_accounts_is_sorted_and_deduplicated_on_load() {
        let dir = TestDirectory::new();
        fs::write(
            path(&dir),
            r#"{"collapsedAccounts":[5,2,5,2],"lastViewedAccountId":3}"#,
        )
        .expect("write file");
        let store = StateStore::open(path(&dir));
        assert_eq!(store.current().collapsed_accounts, vec![2, 5]);
        assert_eq!(store.current().last_viewed_account_id, Some(3));
        store.set_account_collapsed(2, false).expect("unfold");
        assert_eq!(store.current().collapsed_accounts, vec![5]);
    }

    #[test]
    fn only_a_bounded_number_of_folded_accounts_is_remembered() {
        let dir = TestDirectory::new();
        let store = StateStore::open(path(&dir));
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
    fn a_corrupt_file_starts_empty() {
        let dir = TestDirectory::new();
        for contents in ["not json", "[1,2]"] {
            fs::write(path(&dir), contents).expect("write file");
            assert_eq!(StateStore::open(path(&dir)).current(), State::default());
        }
    }
}
