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
use std::collections::BTreeSet;
use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::{Notify, Semaphore, watch};
use tokio::task::JoinHandle;

use crate::provider::{MailProvider, ProviderError, RemoteState};
use crate::store::{AccountStore, SyncState};
use crate::{AccountId, Engine, Error, NewMailbox, NewMessage, RemoteLocation};
use crate::{mime, organize::MembershipModel};

/// How much to fetch and how often. Every value is a setting, not a constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncSettings {
    /// Priority conversations imported per scope before the first pass ends.
    /// Providers without a priority view count individual messages instead.
    pub recent_messages: u32,
    /// The recent cross-mailbox window, fixed when the initial scan starts.
    pub recent_window: Duration,
    /// Messages per provider request.
    pub page_size: u32,
    /// Pages of older history imported per pass.
    pub backfill_pages_per_pass: u32,
    /// The wait between passes.
    pub poll_interval: Duration,
    /// The longest wait after repeated temporary failures.
    pub max_backoff: Duration,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            recent_messages: 200,
            recent_window: Duration::from_secs(30 * 24 * 60 * 60),
            page_size: 100,
            backfill_pages_per_pass: 1,
            poll_interval: Duration::from_secs(60),
            max_backoff: Duration::from_secs(5 * 60),
        }
    }
}

/// Which parts of the account's history are available locally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncCoverage {
    NotStarted,
    RecentHeaders,
    History,
    Complete,
}

/// The work an account is doing or waiting to do. Contains no provider data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncActivity {
    CheckingMailboxes,
    CheckingForChanges,
    DownloadingInbox,
    ReconcilingMailbox,
    DownloadingRecentHeaders,
    DownloadingBodies,
    DownloadingOlderMail,
    WaitingForNextCheck,
    DownloadsPaused,
}

/// What the worker reports during and after each pass. Carries no provider diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncEvent {
    Activity(SyncActivity),
    /// A pass completed; older history may still be backfilling.
    Synchronized,
    /// A temporary failure; the worker retries after a delay.
    Retrying,
    /// The provider rejected the credentials. The worker has stopped; the account
    /// must reconnect before synchronization starts again.
    AuthorizationRejected,
    /// A failure retrying will not fix, or local storage failed. The worker has
    /// stopped.
    Failed,
}

/// Receives the worker's events, for example to update the account status.
pub type SyncObserver = Arc<dyn Fn(AccountId, SyncEvent) + Send + Sync>;

/// Why a pass stopped early. Everything stored before the failure stays stored;
/// the next pass continues from there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncFailure {
    Provider(ProviderError),
    Storage,
    /// The requested page size is zero and cannot make progress.
    InvalidSettings,
}

impl std::fmt::Display for SyncFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Provider(error) => error.fmt(f),
            Self::Storage => f.write_str("local mail storage is unavailable"),
            Self::InvalidSettings => f.write_str("invalid synchronization settings"),
        }
    }
}

impl std::error::Error for SyncFailure {}

impl From<ProviderError> for SyncFailure {
    fn from(error: ProviderError) -> Self {
        Self::Provider(error)
    }
}

impl From<crate::store::StoreError> for SyncFailure {
    fn from(_: crate::store::StoreError) -> Self {
        Self::Storage
    }
}

impl From<Error> for SyncFailure {
    fn from(_: Error) -> Self {
        Self::Storage
    }
}

/// One synchronization pass over every scope.
async fn synchronize(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
    report: &(dyn Fn(SyncActivity) + Sync),
) -> Result<bool, SyncFailure> {
    if settings.page_size == 0 {
        return Err(SyncFailure::InvalidSettings);
    }
    // A single pass may run for an account at a time, including explicit passes.
    let _synchronization = store.synchronization.lock().await;
    report(SyncActivity::CheckingMailboxes);
    store_mailboxes(store, provider).await?;
    let more_push_work = crate::outbox::push_outbox(store, provider).await?;
    let scopes = provider.scopes().await?;
    let mut states = Vec::with_capacity(scopes.len());
    for scope in &scopes {
        states.push(catch_up_scope(store, provider, settings, scope, report).await?);
    }
    let mut backfill_pending = false;
    for (scope, state) in scopes.iter().zip(states) {
        backfill_pending |=
            advance_backfill(store, provider, settings, scope, state, report).await?;
    }
    Ok(more_push_work || backfill_pending)
}

async fn store_mailboxes(
    store: &AccountStore,
    provider: &dyn MailProvider,
) -> Result<(), SyncFailure> {
    let mailboxes: Vec<NewMailbox> = provider
        .mailboxes()
        .await?
        .into_iter()
        .map(|mailbox| NewMailbox {
            name: mailbox.name,
            role: mailbox.role,
            provider_ref: Some(mailbox.reference),
        })
        .collect();
    store.add_mailboxes(&mailboxes).await?;
    Ok(())
}

async fn catch_up_scope(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
    scope: &str,
    report: &(dyn Fn(SyncActivity) + Sync),
) -> Result<SyncState, SyncFailure> {
    let mut state = store.sync_state(scope).await?;
    let caught_up = match &state.cursor {
        Some(cursor) => {
            report(SyncActivity::CheckingForChanges);
            apply_changes(store, provider, scope, cursor).await
        }
        None => Err(SyncFailure::Provider(ProviderError::CursorExpired)),
    };
    match caught_up {
        Ok(cursor) => state.cursor = Some(cursor),
        Err(SyncFailure::Provider(ProviderError::CursorExpired)) => {
            // First sync, or the provider forgot our cursor: read the scope again.
            report(if state.cursor.is_some() {
                SyncActivity::ReconcilingMailbox
            } else {
                SyncActivity::DownloadingInbox
            });
            let cursor = provider.current_cursor(scope).await?;
            if state.cursor.is_some() {
                reconcile_missing(store, provider, scope).await?;
            }
            state = start_scope(store, provider, settings, scope, cursor).await?;
        }
        Err(failure) => return Err(failure),
    }
    store.save_sync_state(scope, &state).await?;
    Ok(state)
}

async fn advance_backfill(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
    scope: &str,
    mut state: SyncState,
    report: &(dyn Fn(SyncActivity) + Sync),
) -> Result<bool, SyncFailure> {
    if settings.backfill_pages_per_pass == 0 {
        return Ok(false);
    }

    if !state.recent_complete {
        report(SyncActivity::DownloadingRecentHeaders);
        let since = match state.recent_since {
            Some(since) => since,
            None => {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| SyncFailure::Storage)?;
                let cutoff = now.saturating_sub(settings.recent_window);
                let since = i64::try_from(cutoff.as_millis()).map_err(|_| SyncFailure::Storage)?;
                state.recent_since = Some(since);
                // Persist the fixed cutoff before requesting the first page.
                store.save_sync_state(scope, &state).await?;
                since
            }
        };
        let recent = provider
            .recent_list(
                scope,
                since,
                state.recent_page.as_deref(),
                settings.page_size,
            )
            .await;
        match recent {
            Err(ProviderError::PageExpired) if state.recent_page.is_some() => {
                state.recent_page = None;
                store.save_sync_state(scope, &state).await?;
                return Ok(true);
            }
            Err(error) => return Err(error.into()),
            Ok(Some(listed)) => {
                if listed.next_page.is_some() && listed.next_page == state.recent_page {
                    return Err(ProviderError::Failed.into());
                }
                for batch in listed.references.chunks(50) {
                    refresh(store, provider, scope, batch).await?;
                    import(store, provider, scope, batch, true).await?;
                }
                state.recent_complete = listed.next_page.is_none();
                state.recent_page = listed.next_page;
                store.save_sync_state(scope, &state).await?;
                return Ok(true);
            }
            Ok(None) => {
                state.recent_complete = true;
                store.save_sync_state(scope, &state).await?;
            }
        }
    }

    let pending = store.pending_bodies(scope, settings.page_size).await?;
    if !pending.is_empty() {
        report(SyncActivity::DownloadingBodies);
        for reference in pending {
            match provider.raw(scope, &reference).await {
                Ok(raw) => {
                    let parsed = parse_message(raw).await?;
                    store.complete_body(scope, &reference, &parsed).await?;
                }
                Err(ProviderError::MessageMissing) => {
                    store.remove_location(scope, &reference).await?;
                }
                Err(error) => return Err(error.into()),
            }
        }
        return Ok(true);
    }

    for _ in 0..settings.backfill_pages_per_pass {
        if state.backfill_complete {
            break;
        }
        report(SyncActivity::DownloadingOlderMail);
        let page = state.backfill_page.as_deref();
        let listed = match provider.list(scope, page, settings.page_size).await {
            Ok(listed) => listed,
            Err(ProviderError::PageExpired) if page.is_some() => {
                state.backfill_page = None;
                store.save_sync_state(scope, &state).await?;
                return Ok(true);
            }
            Err(error) => return Err(error.into()),
        };
        if listed.next_page.is_some() && listed.next_page.as_deref() == page {
            return Err(ProviderError::Failed.into());
        }
        for batch in listed.references.chunks(50) {
            refresh(store, provider, scope, batch).await?;
            import(store, provider, scope, batch, true).await?;
        }
        state.backfill_complete = listed.next_page.is_none();
        state.backfill_page = listed.next_page;
        store.save_sync_state(scope, &state).await?;
        // Complete this page's bodies before importing the next older page.
        if !store.pending_bodies(scope, 1).await?.is_empty() {
            return Ok(true);
        }
    }
    Ok(!state.backfill_complete)
}

/// Takes the cursor first, so nothing that changes while listing is missed, then
/// imports the most recent messages and leaves backfill to continue after them.
async fn start_scope(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
    scope: &str,
    cursor: String,
) -> Result<SyncState, SyncFailure> {
    let mut page: Option<String> = None;
    let mut imported = 0_u32;
    let mut complete = false;
    let mut priority = None;
    let mut seen_pages = BTreeSet::new();
    while imported < settings.recent_messages {
        let limit = settings.page_size.min(settings.recent_messages - imported);
        let priority_page = if priority != Some(false) {
            provider
                .priority_list(scope, page.as_deref(), limit)
                .await?
        } else {
            None
        };
        let (references, count, next_page) = match priority_page {
            Some(listed) => {
                priority = Some(true);
                (listed.references, listed.conversations, listed.next_page)
            }
            None => {
                if priority == Some(true) {
                    return Err(ProviderError::Failed.into());
                }
                priority = Some(false);
                let listed = provider.list(scope, page.as_deref(), limit).await?;
                let count = u32::try_from(listed.references.len()).unwrap_or(u32::MAX);
                (listed.references, count, listed.next_page)
            }
        };
        for batch in references.chunks(50) {
            refresh(store, provider, scope, batch).await?;
            import(store, provider, scope, batch, false).await?;
        }
        imported = imported.saturating_add(count);
        page = next_page;
        let Some(next) = &page else {
            complete = true;
            break;
        };
        if !seen_pages.insert(next.clone()) {
            return Err(ProviderError::Failed.into());
        }
    }
    // Inbox priority is a separate view. Backfill starts at the beginning of
    // the full scope; existing locations make the overlap idempotent.
    if priority == Some(true) {
        page = None;
        complete = false;
    }
    Ok(SyncState {
        cursor: Some(cursor),
        backfill_page: page,
        backfill_complete: complete,
        recent_since: None,
        recent_page: None,
        recent_complete: false,
    })
}

/// Check previously stored copies after cursor expiry. Each batch is queried
/// before deleting anything in it, so a failed request cannot masquerade as an
/// empty mailbox. The cursor was captured before these checks.
async fn reconcile_missing(
    store: &AccountStore,
    provider: &dyn MailProvider,
    scope: &str,
) -> Result<(), SyncFailure> {
    let mut after = None;
    loop {
        let references = store
            .scope_references_after(scope, after.as_deref())
            .await?;
        if references.is_empty() {
            break;
        }
        let present: BTreeSet<String> = provider
            .states(scope, &references)
            .await?
            .into_iter()
            .map(|state| state.reference)
            .collect();
        for reference in &references {
            if !present.contains(reference) {
                store.remove_location(scope, reference).await?;
            }
        }
        after = references.last().cloned();
    }
    Ok(())
}

/// Applies the changes since `cursor` and returns the new cursor.
async fn apply_changes(
    store: &AccountStore,
    provider: &dyn MailProvider,
    scope: &str,
    cursor: &str,
) -> Result<String, SyncFailure> {
    let mut page = None;
    let mut seen_pages = BTreeSet::new();
    loop {
        let result = provider
            .changes_page(scope, cursor, page.as_deref())
            .await?;
        for batch in result.changes.changed.chunks(50) {
            refresh(store, provider, scope, batch).await?;
            import(store, provider, scope, batch, false).await?;
        }
        for reference in &result.changes.removed {
            store.remove_location(scope, reference).await?;
        }
        match result.next_page {
            Some(next) => {
                if !seen_pages.insert(next.clone()) {
                    return Err(ProviderError::Failed.into());
                }
                page = Some(next);
            }
            None => return Ok(result.changes.cursor),
        }
    }
}

/// Updates the mailboxes and read state of the stored messages among
/// `references`. Unknown ones are left to `import`.
async fn refresh(
    store: &AccountStore,
    provider: &dyn MailProvider,
    scope: &str,
    references: &[String],
) -> Result<(), SyncFailure> {
    let known: Vec<String> = store
        .known_references(scope, references)
        .await?
        .into_iter()
        .collect();
    if known.is_empty() {
        return Ok(());
    }
    let mailbox_ids = store.mailbox_references().await?;
    let model = MembershipModel::from_capabilities(provider.capabilities());
    for state in provider.states(scope, &known).await? {
        let mailboxes: BTreeSet<_> = state
            .mailboxes
            .iter()
            .filter_map(|reference| mailbox_ids.get(reference).copied())
            .collect();
        store
            .apply_remote_state(scope, &state.reference, &mailboxes, state.unread, model)
            .await?;
    }
    Ok(())
}

/// Stores new messages one at a time to bound SQLite writer contention and
/// memory use. A replay skips locations already committed.
async fn import(
    store: &AccountStore,
    provider: &dyn MailProvider,
    scope: &str,
    references: &[String],
    headers_first: bool,
) -> Result<(), SyncFailure> {
    let known = store.known_references(scope, references).await?;
    let unknown: Vec<String> = references
        .iter()
        .filter(|reference| !known.contains(*reference))
        .cloned()
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    let mailbox_ids = store.mailbox_references().await?;
    for state in provider.states(scope, &unknown).await? {
        let headers = if headers_first {
            match provider.headers(scope, &state.reference).await {
                Ok(headers) => headers,
                Err(ProviderError::MessageMissing) => continue,
                Err(error) => return Err(error.into()),
            }
        } else {
            None
        };
        if let Some(headers) = headers {
            let parsed = parse_message(headers).await?;
            let message = new_message(scope, state, parsed, &mailbox_ids);
            store.add_header(&message).await?;
        } else {
            let raw = match provider.raw(scope, &state.reference).await {
                Ok(raw) => raw,
                Err(ProviderError::MessageMissing) => continue,
                Err(error) => return Err(error.into()),
            };
            let parsed = parse_message(raw).await?;
            let message = new_message(scope, state, parsed, &mailbox_ids);
            store.add_messages(&[message]).await?;
        }
    }
    Ok(())
}

async fn parse_message(raw: Vec<u8>) -> Result<mime::ParsedMessage, SyncFailure> {
    static PARSERS: Semaphore = Semaphore::const_new(2);
    let permit = PARSERS.acquire().await.map_err(|_| SyncFailure::Storage)?;
    tokio::task::spawn_blocking(move || {
        // Keep the permit until the parse ends, even when the worker stops.
        let _permit = permit;
        mime::parse(&raw)
    })
    .await
    .map_err(|_| SyncFailure::Storage)
}

fn new_message(
    scope: &str,
    state: RemoteState,
    parsed: mime::ParsedMessage,
    mailbox_ids: &std::collections::BTreeMap<String, crate::MailboxId>,
) -> NewMessage {
    NewMessage {
        received_at: state.received_at,
        sender: parsed.sender,
        subject: parsed.subject,
        body: parsed.body,
        unread: state.unread,
        // A mailbox the provider did not list (a race with a new label) is
        // picked up on the next pass's refresh.
        mailboxes: state
            .mailboxes
            .iter()
            .filter_map(|reference| mailbox_ids.get(reference).copied())
            .collect(),
        provider_thread: state.thread,
        location: Some(RemoteLocation {
            scope: scope.to_owned(),
            reference: state.reference,
        }),
        rfc_message_id: parsed.message_id,
    }
}

/// A running worker and how to stop it.
pub(crate) struct Worker {
    stop: watch::Sender<bool>,
    wake: Arc<Notify>,
    backfill_paused: watch::Sender<bool>,
    can_push: bool,
    task: JoinHandle<()>,
}

impl Worker {
    pub(crate) fn sync_now(&self) {
        self.wake.notify_one();
    }

    /// Stops the worker and waits for it, so its store can be closed safely.
    pub(crate) async fn stop(self) {
        // An error means the worker already ended, which is what we want.
        let _ = self.stop.send(true);
        let _ = self.task.await;
    }
}

pub(crate) fn spawn_worker(
    account: AccountId,
    store: Arc<AccountStore>,
    provider: Arc<dyn MailProvider>,
    settings: SyncSettings,
    observer: SyncObserver,
) -> Worker {
    let can_push = provider.supports_organizing_push();
    let (stop, mut stopped) = watch::channel(false);
    let (backfill_paused, paused) = watch::channel(false);
    let wake = Arc::new(Notify::new());
    let woken = Arc::clone(&wake);
    let task = tokio::spawn(async move {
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
            let wait = match pass {
                Ok(backfill_pending) => {
                    failures = 0;
                    observer(account, SyncEvent::Synchronized);
                    if backfill_pending {
                        Duration::from_millis(250).min(settings.poll_interval)
                    } else {
                        report(if downloads_paused {
                            SyncActivity::DownloadsPaused
                        } else {
                            SyncActivity::WaitingForNextCheck
                        });
                        settings.poll_interval
                    }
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
            tokio::select! {
                _ = stopped.changed() => return,
                () = woken.notified() => {}
                () = tokio::time::sleep(wait) => {}
            }
            if *stopped.borrow() {
                return;
            }
        }
    });
    Worker {
        stop,
        wake,
        backfill_paused,
        can_push,
        task,
    }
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

impl Engine {
    /// Starts synchronizing an open account with `provider`, replacing any
    /// worker already running for it. Events go to `observer`.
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
        self.stop_sync(account).await;
        let worker = spawn_worker(account, store, provider, settings, observer);
        self.workers.lock().await.insert(account, worker);
        Ok(())
    }

    /// Runs one synchronization pass for an open account and waits for it.
    ///
    /// # Errors
    /// `SyncFailure::Storage` when the account is unknown or its storage failed,
    /// `InvalidSettings` for a zero page size, or the provider failure that stopped
    /// the pass.
    pub async fn synchronize_once(
        &self,
        account: AccountId,
        provider: &dyn MailProvider,
        settings: SyncSettings,
    ) -> Result<(), SyncFailure> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        synchronize(&store, provider, settings, &|_| {})
            .await
            .map(|_| ())
    }

    /// Stops the account's worker, if any, and waits for it. Local mail stays.
    pub async fn stop_sync(&self, account: AccountId) {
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

    /// Pauses recent and historical downloads between passes. Incremental
    /// synchronization keeps running and resuming uses the same checkpoints.
    pub async fn set_backfill_paused(&self, account: AccountId, paused: bool) {
        if let Some(worker) = self.workers.lock().await.get(&account) {
            worker.backfill_paused.send_if_modified(|current| {
                if *current == paused {
                    return false;
                }
                *current = paused;
                true
            });
            worker.sync_now();
        }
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
            .is_some_and(|worker| worker.can_push && !worker.task.is_finished())
    }

    pub(crate) async fn wake_outbox(&self, account: AccountId) {
        if let Some(worker) = self.workers.lock().await.get(&account)
            && worker.can_push
        {
            worker.sync_now();
        }
    }

    /// Asks the account's worker to run a pass now instead of waiting.
    pub async fn sync_now(&self, account: AccountId) {
        if let Some(worker) = self.workers.lock().await.get(&account) {
            worker.sync_now();
        }
    }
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
