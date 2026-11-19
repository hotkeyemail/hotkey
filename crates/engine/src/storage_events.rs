//! What the engine reports about an account's local storage as it happens: a
//! database that could not be opened (above all one whose migration failed) and the
//! progress of rebuilding the search index.
//!
//! Events carry no mail content. Observers that miss one (nobody was listening when
//! the account opened) read the state with [`Engine::storage_problem`].
use crate::{AccountId, Engine, Error};

/// Why an account's mail database is not usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageProblem {
    /// A schema migration failed. The database is untouched, at its previous
    /// version; the next launch tries again. Nothing is saved for this account
    /// meanwhile, so no save is acknowledged that did not persist.
    MigrationFailed {
        /// A copy of the database from before the migration exists beside it.
        backup_kept: bool,
    },
    /// The database could not be opened for another reason (permissions, a full
    /// disk, damage).
    Unavailable,
}

/// A change in an account's storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageEvent {
    /// The account's mail database could not be opened when the account opened.
    AccountUnavailable {
        account: AccountId,
        problem: StorageProblem,
    },
    /// The search index is being rebuilt: `rebuilt` of `total` messages are in the
    /// new index. Search keeps answering from the old index until the end.
    SearchIndexRebuilding {
        account: AccountId,
        rebuilt: u32,
        total: u32,
    },
    SearchIndexRebuilt {
        account: AccountId,
    },
    /// The rebuild failed; the old index is untouched.
    SearchIndexRebuildFailed {
        account: AccountId,
    },
}

impl Engine {
    /// Events about accounts' storage, from now on. A slow observer may miss events
    /// (the channel keeps only the latest few); progress is always followed by a
    /// final [`StorageEvent::SearchIndexRebuilt`] or `SearchIndexRebuildFailed`.
    pub fn subscribe_storage_events(&self) -> tokio::sync::broadcast::Receiver<StorageEvent> {
        self.storage_events.subscribe()
    }

    /// Why the account's mail database is not usable, or `None` when it is.
    ///
    /// # Errors
    /// `UnknownAccount`.
    pub fn storage_problem(&self, account: AccountId) -> Result<Option<StorageProblem>, Error> {
        Ok(self.find_account(account)?.problem)
    }

    pub(crate) fn report_storage(&self, event: StorageEvent) {
        // No observer is not an error.
        let _ = self.storage_events.send(event);
    }
}
