//! The long-running task that keeps one account synchronized.
use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::pass::synchronize;
use super::{SyncActivity, SyncEvent, SyncFailure, SyncObserver, SyncSettings};
use crate::AccountId;
use crate::provider::{MailProvider, ProviderError};
use crate::store::AccountStore;

/// A running worker and how to stop it.
pub(crate) struct Worker {
    stop: watch::Sender<bool>,
    wake: Arc<Notify>,
    /// Signalled when a draft is saved or discarded, so the worker works out when
    /// to push it without running a whole pass.
    draft_edited: Arc<Notify>,
    backfill_paused: watch::Sender<bool>,
    pushes_edits: bool,
    /// The adapter the worker synchronizes with, for requests that need the
    /// provider immediately rather than through the outbox (label management).
    provider: Arc<dyn MailProvider>,
    task: JoinHandle<()>,
}

impl Worker {
    /// Asks the worker to run a pass now instead of waiting for the next check.
    pub(crate) fn sync_now(&self) {
        self.wake.notify_one();
    }

    /// Tells the worker a draft changed.
    pub(crate) fn draft_edited(&self) {
        self.draft_edited.notify_one();
    }

    /// Pauses or resumes recent and historical downloads between passes. Resuming
    /// wakes the worker so it does not wait out the poll interval.
    pub(crate) fn set_backfill_paused(&self, paused: bool) {
        self.backfill_paused.send_if_modified(|current| {
            if *current == paused {
                return false;
            }
            *current = paused;
            true
        });
        self.sync_now();
    }

    /// Whether downloads of recent and historical mail are paused.
    pub(crate) fn backfill_paused(&self) -> bool {
        *self.backfill_paused.borrow()
    }

    /// Whether the provider accepts the account's queued organizing changes.
    pub(crate) fn pushes_edits(&self) -> bool {
        self.pushes_edits
    }

    pub(crate) fn provider(&self) -> Arc<dyn MailProvider> {
        Arc::clone(&self.provider)
    }

    /// False once the task ended: stopped by a permanent failure or rejected
    /// credentials.
    pub(crate) fn is_running(&self) -> bool {
        !self.task.is_finished()
    }

    /// Stops the worker and waits for it, so its store can be closed safely.
    pub(crate) async fn stop(self) {
        // An error means the worker already ended, which is what we want.
        let _ = self.stop.send(true);
        let _ = self.task.await;
    }

    /// Like [`Worker::stop`], but gives up at `deadline` and aborts the task. A
    /// pass interrupted this way is safe: every write is a transaction and the
    /// next start resumes from the saved checkpoints.
    pub(crate) async fn stop_by(mut self, deadline: Instant) {
        let _ = self.stop.send(true);
        if tokio::time::timeout_at(deadline, &mut self.task)
            .await
            .is_err()
        {
            self.task.abort();
            let _ = self.task.await;
        }
    }

    pub(crate) fn spawn(
        account: AccountId,
        store: Arc<AccountStore>,
        provider: Arc<dyn MailProvider>,
        settings: SyncSettings,
        observer: SyncObserver,
    ) -> Self {
        spawn_worker(account, store, provider, settings, observer)
    }
}

fn spawn_worker(
    account: AccountId,
    store: Arc<AccountStore>,
    provider: Arc<dyn MailProvider>,
    settings: SyncSettings,
    observer: SyncObserver,
) -> Worker {
    let pushes_edits = provider.supports_organizing_push();
    let shared_provider = Arc::clone(&provider);
    let (stop, mut stopped) = watch::channel(false);
    let (backfill_paused, paused) = watch::channel(false);
    let wake = Arc::new(Notify::new());
    let woken = Arc::clone(&wake);
    let draft_edited = Arc::new(Notify::new());
    let draft_edits = Arc::clone(&draft_edited);
    let supervisor_observer = Arc::clone(&observer);
    let run = tokio::spawn(async move {
        let mut failures: u32 = 0;
        let report = |activity| observer(account, SyncEvent::Activity(activity));
        loop {
            let mut pass_settings = settings;
            let downloads_paused = *paused.borrow();
            if downloads_paused {
                pass_settings.backfill_pages_per_pass = 0;
            }
            let pass = tokio::select! {
                _ = stopped.changed() => return,
                result = synchronize(&store, provider.as_ref(), pass_settings, &report) => result,
            };
            let mut draft_due = None;
            let wait = match pass {
                Ok(result) => {
                    failures = 0;
                    draft_due = result.next_draft_push;
                    observer(account, SyncEvent::Synchronized);
                    let wait = if result.more_work {
                        Duration::from_millis(250).min(settings.poll_interval)
                    } else {
                        report(if downloads_paused {
                            SyncActivity::DownloadsPaused
                        } else {
                            SyncActivity::WaitingForNextCheck
                        });
                        settings.poll_interval
                    };
                    until_due(result.next_send).map_or(wait, |due| wait.min(due))
                }
                Err(SyncFailure::Provider(
                    ProviderError::Temporary | ProviderError::PageExpired,
                )) => {
                    failures = failures.saturating_add(1);
                    observer(account, SyncEvent::Retrying);
                    backoff(failures, settings.max_backoff)
                }
                Err(SyncFailure::Provider(ProviderError::AuthorizationRejected)) => {
                    observer(account, SyncEvent::AuthorizationRejected);
                    return;
                }
                Err(_) => {
                    observer(account, SyncEvent::Failed);
                    return;
                }
            };
            // Wait for the next pass. Meanwhile drafts are pushed when they are due,
            // without a whole pass, which would be far more than a saved draft needs.
            let next_pass = Instant::now() + wait;
            let mut draft_due = draft_due.map(instant_at);
            loop {
                let wake_at = draft_due.map_or(next_pass, |due| due.min(next_pass));
                tokio::select! {
                    _ = stopped.changed() => return,
                    () = woken.notified() => break,
                    () = draft_edits.notified() => {
                        draft_due = next_draft_push(&store, provider.as_ref(), settings)
                            .await
                            .map(instant_at);
                    }
                    () = tokio::time::sleep_until(wake_at) => {
                        if wake_at >= next_pass {
                            break;
                        }
                        draft_due = push_drafts(&store, provider.as_ref(), settings)
                            .await
                            .map(instant_at);
                    }
                }
            }
            if *stopped.borrow() {
                return;
            }
        }
    });
    // A panic ends the loop without a final event, which would leave the account
    // looking healthy forever. The supervisor reports it as a failure instead.
    let task = tokio::spawn(async move {
        if let Err(error) = run.await
            && error.is_panic()
        {
            supervisor_observer(account, SyncEvent::Failed);
        }
    });
    Worker {
        stop,
        wake,
        draft_edited,
        backfill_paused,
        pushes_edits,
        provider: shared_provider,
        task,
    }
}

/// How long until `due` (milliseconds since the epoch), or `None` without one.
fn until_due(due: Option<i64>) -> Option<Duration> {
    let remaining = due?.saturating_sub(super::sending::now_ms()).max(0);
    Some(Duration::from_millis(u64::try_from(remaining).unwrap_or(0)))
}

/// The moment `due` (milliseconds since the epoch) arrives, now if it has passed.
fn instant_at(due: i64) -> Instant {
    Instant::now() + until_due(Some(due)).unwrap_or_default()
}

async fn next_draft_push(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
) -> Option<i64> {
    super::drafts::next_push_time(store, provider, settings).await
}

/// Pushes the drafts that are due, between passes. A failure is left for the next
/// pass, which also reports rejected credentials.
async fn push_drafts(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
) -> Option<i64> {
    // Never alongside a pass: both write drafts and read the provider's list.
    let _synchronization = store.synchronization.lock().await;
    super::drafts::synchronize_drafts(store, provider, settings)
        .await
        .ok()
        .flatten()
}

/// Exponential backoff from 5 seconds up to `max`, with up to 20% random jitter
/// so many accounts do not retry in lockstep.
fn backoff(failures: u32, max: Duration) -> Duration {
    let exponent = failures.saturating_sub(1).min(16);
    let base = Duration::from_secs(5)
        .saturating_mul(1 << exponent)
        .min(max);
    let jitter_percent = RandomState::new().hash_one(failures) % 21;
    base.saturating_add(base * u32::try_from(jitter_percent).unwrap_or(0) / 100)
        .min(max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_stays_below_the_cap_with_jitter() {
        let max = Duration::from_secs(300);
        let first = backoff(1, max);
        assert!(first >= Duration::from_secs(5) && first <= Duration::from_secs(6));
        let third = backoff(3, max);
        assert!(third >= Duration::from_secs(20) && third <= Duration::from_secs(24));
        let many = backoff(40, max);
        assert_eq!(many, max);
    }
}
