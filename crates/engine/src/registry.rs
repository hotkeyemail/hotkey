//! Which accounts the engine has open: opening their stores, removing their mail,
//! and sweeping mail left behind by an interrupted removal.
//!
//! The account lifecycle is the authority on which accounts exist. It opens every
//! account it keeps and removes an account's mail after deleting its record, so a
//! directory whose account is gone can always be deleted safely.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use crate::store::{AccountStore, StoreError};
use crate::{
    Account, AccountId, Capabilities, Engine, Error, OpenAccount, StorageEvent, StorageProblem,
};

/// What the lifecycle knows about an account, shown alongside its mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountProfile {
    pub label: String,
    pub provider_label: String,
    pub capabilities: Capabilities,
    /// The account's own address, written as the sender of outgoing mail.
    /// `None` where the account cannot send.
    pub address: Option<String>,
}

/// Local work that removing an account would destroy, for the confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsentWork {
    /// Organizing operations the provider has not confirmed.
    pub pending_operations: u32,
    /// Messages not yet sent: waiting, in flight, refused or uncertain.
    pub unsent_messages: u32,
    /// Drafts the provider does not hold as last written: they exist only here.
    pub unsynced_drafts: u32,
}

/// Work that stopped and waits for the person, for a persistent indicator. Nothing
/// here retries by itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NeedsAttention {
    /// Organizing operations the provider refused: retry or discard.
    pub failed_operations: u32,
    /// Messages the provider refused: nothing was sent.
    pub failed_messages: u32,
    /// Messages that may or may not have been sent.
    pub uncertain_messages: u32,
}

impl NeedsAttention {
    /// Everything waiting on the person.
    #[must_use]
    pub fn total(&self) -> u32 {
        self.failed_operations
            .saturating_add(self.failed_messages)
            .saturating_add(self.uncertain_messages)
    }
}

impl Engine {
    /// Counts the work of the account that is stuck until the person decides.
    ///
    /// # Errors
    /// Returns `UnknownAccount` or `SourceUnavailable`.
    pub async fn needs_attention(&self, id: AccountId) -> Result<NeedsAttention, Error> {
        let store = self.find_account(id)?.store_or_unavailable()?;
        Ok(NeedsAttention {
            failed_operations: store.failed_operation_count().await?,
            failed_messages: store.outgoing_count_in_state("failed").await?,
            uncertain_messages: store.outgoing_count_in_state("uncertain").await?,
        })
    }

    /// Opens the account's mail, creating its storage on first use, or updates the
    /// profile of an account that is already open.
    ///
    /// If the storage cannot be opened the account is still listed, and its mail
    /// operations fail with `SourceUnavailable`, so the failure stays visible.
    ///
    /// # Errors
    /// Returns `SourceUnavailable` when the storage could not be opened.
    pub async fn open_account(&self, id: AccountId, profile: AccountProfile) -> Result<(), Error> {
        let _membership = self.membership.lock().await;
        let existing_store = self
            .find_account(id)
            .ok()
            .and_then(|open| open.store.clone());
        let first_open = existing_store.is_none();
        let mut problem = None;
        let store = match existing_store {
            Some(store) => Some(store),
            None => match AccountStore::open(&self.account_directory(id)).await {
                Ok(store) => Some(Arc::new(store)),
                Err(error) => {
                    problem = Some(self.storage_problem_of(id, &error).await);
                    None
                }
            },
        };
        let opened = store.is_some();
        if let (Some(store), true) = (&store, first_open) {
            // Files a crash left behind, and downloads whose file went missing.
            // Best effort: an account whose files cannot be swept still works.
            let _ = store.sweep_files().await;
            let _ = store
                .evict_to_budget(self.attachment_cache_limit.load(Ordering::Relaxed), None)
                .await;
        }
        if let Some(store) = &store {
            store.set_sender(profile.address.clone());
            let revisions = self.mail_revisions.clone();
            store.set_change_notifier(Arc::new(move || {
                revisions.send_modify(|values| {
                    let revision = values.entry(id).or_default();
                    *revision = revision.saturating_add(1);
                });
            }));
        }

        let analyzed_store = store.clone();
        let open = OpenAccount {
            account: Account {
                id,
                label: profile.label,
                provider_label: profile.provider_label,
                capabilities: profile.capabilities,
                address: profile.address,
            },
            store,
            problem,
        };
        self.accounts_mut()?.insert(id, Arc::new(open));
        if let (Some(store), true) = (analyzed_store, first_open) {
            self.signal_tasks
                .lock()
                .await
                .insert(id, crate::signals::BackfillTask::spawn(store));
        }
        if let Some(problem) = problem {
            self.report_storage(StorageEvent::AccountUnavailable {
                account: id,
                problem,
            });
        }
        if opened {
            Ok(())
        } else {
            Err(Error::SourceUnavailable)
        }
    }

    /// Counts the local work that removing the account would destroy.
    ///
    /// # Errors
    /// Returns `UnknownAccount` or `SourceUnavailable`.
    pub async fn unsent_work(&self, id: AccountId) -> Result<UnsentWork, Error> {
        let store = self.find_account(id)?.store_or_unavailable()?;
        Ok(UnsentWork {
            pending_operations: store.pending_operation_count().await?,
            unsent_messages: store.unsent_message_count().await?,
            unsynced_drafts: store.unsynced_draft_count().await?,
        })
    }

    /// Closes the account and permanently deletes its local mail. Removing an
    /// account that is not open still deletes any mail left on disk.
    ///
    /// # Errors
    /// Returns `SourceUnavailable` if the files could not be deleted. The account
    /// is closed either way; [`Engine::remove_unknown_accounts`] retries later.
    pub async fn remove_account(&self, id: AccountId) -> Result<(), Error> {
        let _membership = self.membership.lock().await;
        // Serialize worker startup with removal and stop before closing the store.
        self.stop_worker(id).await;
        let signal_task = self.signal_tasks.lock().await.remove(&id);
        if let Some(task) = signal_task {
            task.stop().await;
        }
        let removed = self.accounts_mut()?.remove(&id);
        if let Some(store) = removed.and_then(|open| open.store.clone()) {
            let _synchronization = store.synchronization.lock().await;
            store.close().await;
        }
        delete_directory(self.account_directory(id)).await
    }

    /// Stops every worker and closes every account, for application exit.
    ///
    /// Workers get until `grace` to finish; any still running then are aborted.
    /// That is safe: writes are transactions, queued changes stay in the durable
    /// outbox, and synchronization resumes from its saved checkpoints next
    /// launch. Closing folds each write-ahead log into its database. The engine
    /// has no open accounts afterwards.
    pub async fn shutdown(&self, grace: std::time::Duration) {
        let deadline = tokio::time::Instant::now() + grace;
        let _membership = self.membership.lock().await;
        let workers = std::mem::take(&mut *self.workers.lock().await);
        for worker in workers.values() {
            worker.request_stop();
        }
        for worker in workers.into_values() {
            worker.stop_by(deadline).await;
        }
        let signal_tasks = std::mem::take(&mut *self.signal_tasks.lock().await);
        for task in signal_tasks.values() {
            task.request_stop();
        }
        for task in signal_tasks.into_values() {
            task.stop_by(deadline).await;
        }
        let accounts = match self.accounts_mut() {
            Ok(mut open) => std::mem::take(&mut *open),
            Err(_) => return,
        };
        for open in accounts.values() {
            if let Some(store) = &open.store {
                let _synchronization = store.synchronization.lock().await;
                store.close().await;
            }
        }
    }

    /// Deletes the mail of every account not in `known`: what an interrupted
    /// removal left behind. Directories the engine did not name are left alone.
    ///
    /// # Errors
    /// Returns `SourceUnavailable` if the accounts directory cannot be listed or a
    /// leftover cannot be deleted.
    pub async fn remove_unknown_accounts(&self, known: &BTreeSet<AccountId>) -> Result<(), Error> {
        let _membership = self.membership.lock().await;
        let directory = self.accounts_directory.clone();
        let stored = tokio::task::spawn_blocking(move || stored_account_ids(&directory))
            .await
            .map_err(|_| Error::SourceUnavailable)?
            .map_err(|_| Error::SourceUnavailable)?;
        let open: BTreeSet<AccountId> = self
            .accounts
            .read()
            .map_err(|_| Error::SourceUnavailable)?
            .keys()
            .copied()
            .collect();
        for id in stored {
            if !known.contains(&id) && !open.contains(&id) {
                delete_directory(self.account_directory(id)).await?;
            }
        }
        Ok(())
    }

    /// What the person is told about an account that did not open. A failed
    /// migration keeps its pre-migration copy, so say whether one exists.
    async fn storage_problem_of(&self, id: AccountId, error: &StoreError) -> StorageProblem {
        if !matches!(error, StoreError::MigrationFailed) {
            return StorageProblem::Unavailable;
        }
        let directory = self.account_directory(id);
        let backup_kept = tokio::task::spawn_blocking(move || has_backup(&directory))
            .await
            .unwrap_or(false);
        StorageProblem::MigrationFailed { backup_kept }
    }

    fn account_directory(&self, id: AccountId) -> PathBuf {
        self.accounts_directory.join(id.0.to_string())
    }

    fn accounts_mut(
        &self,
    ) -> Result<std::sync::RwLockWriteGuard<'_, BTreeMap<AccountId, Arc<OpenAccount>>>, Error> {
        self.accounts.write().map_err(|_| Error::SourceUnavailable)
    }
}

/// Whether a pre-migration copy of the account's database sits beside it.
fn has_backup(directory: &Path) -> bool {
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.contains(".backup-v"))
        })
}

/// Account IDs with a directory under `accounts_directory`. Names that are not an
/// account ID are skipped. A missing directory means no accounts have mail yet.
fn stored_account_ids(accounts_directory: &Path) -> io::Result<Vec<AccountId>> {
    let entries = match std::fs::read_dir(accounts_directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut ids = Vec::new();
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name();
        if let Some(id) = name.to_str().and_then(|name| name.parse::<u32>().ok()) {
            ids.push(AccountId(id));
        }
    }
    Ok(ids)
}

async fn delete_directory(directory: PathBuf) -> Result<(), Error> {
    let deleted = tokio::task::spawn_blocking(move || match std::fs::remove_dir_all(directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    })
    .await;
    match deleted {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_)) | Err(_) => Err(Error::SourceUnavailable),
    }
}
