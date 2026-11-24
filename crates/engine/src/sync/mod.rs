//! Synchronizing an account with its provider (docs/email-engine-design.md,
//! "Synchronization"). One pass, per scope:
//!
//! 1. Store the provider's mailboxes.
//! 2. First time: take the change cursor, then import the most recent messages.
//!    Afterwards: apply the changes since the stored cursor. An expired cursor
//!    starts the scope over; stored mail is kept and re-matched by location.
//! 3. Import one more page of older history, until the scope is complete.
//!
//! The worker runs passes until stopped: after each one it waits for the poll
//! interval or a `sync_now` request, and backs off after temporary failures.
//! Push-capable adapters drain a bounded outbox batch before pulling mail.
mod backfill;
mod drafts;
mod events;
mod import;
mod lanes;
mod monitor;
mod page_walk;
mod pass;
mod sending;
mod settings;
mod worker;

pub use events::{SyncActivity, SyncCoverage, SyncEvent, SyncFailure, SyncObserver};
pub(crate) use sending::now_ms;
pub use settings::SyncSettings;
pub(crate) use worker::Worker;

/// How much mail an account holds on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountStats {
    /// Every message stored, whatever its mailbox.
    pub received: u32,
    /// Messages in the Sent mailbox.
    pub sent: u32,
    /// Messages the provider's spam filter put in Spam.
    pub spam_caught: u32,
}

use std::sync::Arc;

use crate::provider::MailProvider;
use crate::{AccountId, Engine, Error};

impl Engine {
    /// Live aggregate HTTP measurements for an account's current worker.
    pub async fn request_metrics(&self, account: AccountId) -> crate::provider::RequestMetrics {
        self.workers
            .lock()
            .await
            .get(&account)
            .map(|worker| worker.provider().request_metrics())
            .unwrap_or_default()
    }

    /// Starts synchronizing an open account with `provider`, replacing any
    /// worker already running for it. Settings given to
    /// [`Engine::update_sync_settings`] win over `settings`. Events go to `observer`.
    ///
    /// # Errors
    /// Returns `UnknownAccount` or `SourceUnavailable`.
    pub async fn start_sync(
        &self,
        account: AccountId,
        provider: Arc<dyn MailProvider>,
        settings: SyncSettings,
        observer: SyncObserver,
    ) -> Result<(), Error> {
        let _membership = self.membership.lock().await;
        let store = self.find_account(account)?.store_or_unavailable()?;
        self.stop_worker(account).await;
        let mut workers = self.workers.lock().await;
        let settings = self.latest_sync_settings().unwrap_or(settings);
        let worker = Worker::spawn(account, store, provider, settings, observer);
        workers.insert(account, worker);
        Ok(())
    }

    /// Runs one synchronization pass for an open account and waits for it.
    ///
    /// # Errors
    /// `SyncFailure::Storage` when the account is unknown or its storage failed,
    /// `InvalidSettings` for a zero page size, or the provider failure that stopped
    /// the pass.
    pub async fn synchronize_once<P: MailProvider + 'static>(
        &self,
        account: AccountId,
        provider: &Arc<P>,
        settings: SyncSettings,
    ) -> Result<(), SyncFailure> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        let provider: Arc<dyn MailProvider> = provider.clone();
        pass::synchronize(&store, &provider, settings, &|_| {}).await
    }

    /// Stops the account's worker, if any, and waits for it. Local mail stays.
    pub async fn stop_sync(&self, account: AccountId) {
        let _membership = self.membership.lock().await;
        self.stop_worker(account).await;
    }

    /// Called with the membership lock held to serialize worker replacement.
    pub(crate) async fn stop_worker(&self, account: AccountId) {
        let worker = self.workers.lock().await.remove(&account);
        if let Some(worker) = worker {
            worker.stop().await;
        }
    }

    /// Reads the persisted coverage of the account's mail.
    ///
    /// # Errors
    /// Returns an error if the account or local mail storage is unavailable.
    pub async fn sync_coverage(&self, account: AccountId) -> Result<SyncCoverage, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        Ok(store.sync_coverage().await?)
    }

    /// Whether downloads are paused for the account. `false` when no worker runs:
    /// nothing is being held back by the user.
    pub async fn backfill_paused(&self, account: AccountId) -> bool {
        self.workers
            .lock()
            .await
            .get(&account)
            .is_some_and(|worker| worker.backfill_paused())
    }

    /// How many messages are stored for the account, whatever their coverage. It
    /// shows first-synchronization progress: the provider does not say how many
    /// messages remain, so there is no total to compare it with.
    ///
    /// # Errors
    /// Returns an error if the account or local mail storage is unavailable.
    pub async fn stored_message_count(&self, account: AccountId) -> Result<u32, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        Ok(store.stored_message_count().await?)
    }

    /// What the account's stored mail adds up to, for a summary the person can enjoy. The counts
    /// are of mail on this device, so they are lower bounds until the history has downloaded.
    ///
    /// # Errors
    /// Returns an error if the account or local mail storage is unavailable.
    pub async fn account_stats(&self, account: AccountId) -> Result<AccountStats, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        Ok(AccountStats {
            received: store.stored_message_count().await?,
            sent: store.role_message_count("sent").await?,
            spam_caught: store.role_message_count("spam").await?,
        })
    }

    /// Pauses recent and historical downloads between passes. Incremental
    /// synchronization keeps running and resuming uses the same checkpoints.
    pub async fn set_backfill_paused(&self, account: AccountId, paused: bool) {
        if let Some(worker) = self.workers.lock().await.get(&account) {
            worker.set_backfill_paused(paused);
        }
    }

    fn latest_sync_settings(&self) -> Option<SyncSettings> {
        *self
            .updated_sync_settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Gives every running worker new settings without restarting it. Poll interval,
    /// uncertain-send re-check and draft push delay apply from the worker's next step.
    ///
    /// # Errors
    /// `InvalidSettings` for a zero page size or a share outside 1 to 100; no worker
    /// changes.
    pub async fn update_sync_settings(&self, settings: SyncSettings) -> Result<(), SyncFailure> {
        pass::validate(settings)?;
        let workers = self.workers.lock().await;
        *self
            .updated_sync_settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(settings);
        for worker in workers.values() {
            worker.update_settings(settings);
        }
        Ok(())
    }

    /// Suspends or resumes the account's worker for a lifecycle event, such as the
    /// system going to sleep. A suspended worker starts no pass and drops running
    /// incremental or history work, which resumes from its checkpoints. The
    /// person's changes keep being saved and wait in the durable outbox; resuming
    /// pushes them. Does nothing without a worker.
    pub async fn set_sync_suspended(&self, account: AccountId, suspended: bool) {
        if let Some(worker) = self.workers.lock().await.get(&account) {
            worker.set_suspended(suspended);
        }
    }

    /// Whether the account's worker is suspended. `false` without a worker.
    pub async fn sync_suspended(&self, account: AccountId) -> bool {
        self.workers
            .lock()
            .await
            .get(&account)
            .is_some_and(|worker| worker.is_suspended())
    }

    /// How the account learns about new mail, or `None` without a worker.
    pub async fn notification_mode(&self, account: AccountId) -> Option<crate::ChannelMode> {
        self.workers
            .lock()
            .await
            .get(&account)
            .map(|worker| worker.channel_mode())
    }

    /// Wakes running workers when the desktop regains focus or connectivity.
    pub async fn sync_active_accounts(&self) {
        for worker in self.workers.lock().await.values() {
            worker.sync_now();
        }
    }

    /// Reports whether the account currently has a worker that can push edits.
    pub async fn can_push_changes(&self, account: AccountId) -> bool {
        self.workers
            .lock()
            .await
            .get(&account)
            .is_some_and(|worker| worker.pushes_edits() && worker.is_running())
    }

    /// Tells the account's worker the person made a change to push. The worker
    /// pushes it at once and reads what the provider says afterwards.
    pub(crate) async fn wake_outbox(&self, account: AccountId) {
        if let Some(worker) = self.workers.lock().await.get(&account)
            && worker.pushes_edits()
        {
            worker.request_foreground();
        }
    }

    /// Tells the account's worker the person opened a message whose body has not
    /// downloaded, so it is fetched ahead of history.
    pub(crate) async fn wake_for_body(&self, account: AccountId) {
        if let Some(worker) = self.workers.lock().await.get(&account) {
            worker.request_foreground();
        }
    }

    /// Tells the account's worker a draft changed, so it pushes it once it has been
    /// left alone for the push delay.
    pub(crate) async fn draft_edited(&self, account: AccountId) {
        if let Some(worker) = self.workers.lock().await.get(&account) {
            worker.draft_edited();
        }
    }

    /// Asks the account's worker to run a pass now instead of waiting.
    pub async fn sync_now(&self, account: AccountId) {
        if let Some(worker) = self.workers.lock().await.get(&account) {
            worker.sync_now();
        }
    }
}
