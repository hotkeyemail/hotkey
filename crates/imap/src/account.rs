use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    num::NonZeroU32,
    sync::{Arc, Mutex, Weak},
    time::Duration,
};

use hotkey_engine::{
    Capabilities, MailboxKind, RemoteLocation, Role,
    budget::{BudgetConfig, Lane, RequestBudget},
    notification::{ChannelSignal, NotificationChannel},
    provider::{
        ApplyResult, Changes, ChangesPage, DraftSave, DraftSaveOutcome, FolderDeletion,
        ListedPage, MailProvider, Outgoing, PriorityPage, ProviderError, ProviderFuture,
        RemoteDraft, RemoteDraftContent, RemoteFull, RemoteHead, RemoteMailbox,
        RemoteMailboxCounts, RemoteOperation, RemoteState, RequestMetrics, SendOutcome,
    },
};
use hotkey_smtp::{Credentials as SmtpCredentials, Security as SmtpSecurity, ServerSettings as SmtpServerSettings, SmtpConnection};
use tokio::sync::Semaphore;
use tokio::time::Instant;

use crate::{Connection, Credentials, ImapError, ServerSettings, Summary, mailbox_name};
use tokio::io::AsyncWriteExt;

const PAGE_PREFIX: &str = "before:";
const RECORDS_PER_SCOPE: usize = 2;

/// IMAP request costs in abstract units. These are estimates based on the number
/// of IMAP commands and expected server processing. A typical server allows
/// roughly 1000-3000 commands per minute per connection before throttling.
const UNITS_PER_MINUTE: u32 = 2_000;
const BURST_UNITS: u32 = 200;
const DEFAULT_SHARE_PERCENT: u8 = 80;

/// Maximum concurrent requests per account.
const ACCOUNT_REQUESTS: usize = 3;
const BACKGROUND_REQUESTS: usize = 2;
// Process-wide limit reserved for future use.
const _PROCESS_REQUESTS: usize = 16;

/// Cost of each IMAP operation in budget units.
/// These are tuned from measurements against common IMAP servers.
mod imap_cost {
    pub const SELECT: u32 = 5;
    pub const SEARCH: u32 = 10;
    pub const FETCH_SUMMARY: u32 = 15;
    pub const FETCH_HEADERS: u32 = 20;
    pub const FETCH_MESSAGE: u32 = 40;
    pub const FETCH_RAW: u32 = 40;
    pub const STORE_FLAGS: u32 = 10;
    pub const COPY: u32 = 15;
    pub const APPEND: u32 = 30;
    pub const EXPUNGE: u32 = 10;
    pub const LIST: u32 = 10;
    pub const STATUS: u32 = 5;
    pub const IDLE: u32 = 1;
    pub const CREATE: u32 = 10;
    pub const RENAME: u32 = 10;
    pub const DELETE: u32 = 10;
    pub const SUBSCRIBE: u32 = 5;
    // Reserved for future use:
    const _CONNECT: u32 = 50;
    const _NOOP: u32 = 1;
    const _CAPABILITY: u32 = 2;
}

/// Per-lane latency histogram bounds (milliseconds).
const LATENCY_BOUNDS: [u32; 10] = [10, 25, 50, 100, 250, 500, 1000, 2500, 10000, u32::MAX];

/// Bounded per-account counters for request metrics.
#[derive(Default)]
struct Metrics {
    inner: Mutex<MetricsInner>,
}

#[derive(Default)]
struct MetricsInner {
    snapshot: RequestMetrics,
    latency: [u32; 10],
}

impl Metrics {
    fn measure(metrics: Arc<Metrics>, lane: Lane, units: u32) -> Measurement {
        Measurement {
            metrics,
            lane,
            units,
            started: Instant::now(),
            throttled: false,
        }
    }

    fn record(&self, lane: Lane, units: u32, elapsed: Duration, throttled: bool) {
        let mut counters = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let by_lane = &mut counters.snapshot.lanes[lane.index()];
        by_lane.requests = by_lane.requests.saturating_add(1);
        by_lane.quota_units = by_lane.quota_units.saturating_add(units);
        counters.snapshot.requests = counters.snapshot.requests.saturating_add(1);
        counters.snapshot.quota_units = counters.snapshot.quota_units.saturating_add(units);
        counters.snapshot.throttled = counters.snapshot.throttled.saturating_add(u32::from(throttled));
        let ms = elapsed.as_millis().min(u32::MAX as u128) as u32;
        let bin = LATENCY_BOUNDS.iter().position(|b| ms <= *b).unwrap_or(LATENCY_BOUNDS.len() - 1);
        counters.latency[bin] = counters.latency[bin].saturating_add(1);
    }

    fn record_backoff(&self, elapsed: Duration) {
        let mut counters = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        counters.snapshot.backoff_ms = counters.snapshot.backoff_ms.saturating_add(elapsed.as_millis().min(u32::MAX as u128) as u32);
    }

    fn snapshot(&self) -> RequestMetrics {
        let counters = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut snapshot = counters.snapshot;
        snapshot.latency_p50_ms = percentile(&counters.latency, 50);
        snapshot.latency_p95_ms = percentile(&counters.latency, 95);
        snapshot
    }
}

fn percentile(bins: &[u32; 10], percent: u64) -> u32 {
    let count: u64 = bins.iter().map(|c| u64::from(*c)).sum();
    if count == 0 { return 0; }
    let target = (count * percent).div_ceil(100);
    let mut seen = 0_u64;
    for (c, bound) in bins.iter().zip(LATENCY_BOUNDS) {
        seen += u64::from(*c);
        if seen >= target { return bound; }
    }
    0
}

/// RAII guard that records the request when dropped.
struct Measurement {
    metrics: Arc<Metrics>,
    lane: Lane,
    units: u32,
    started: Instant,
    throttled: bool,
}

impl Drop for Measurement {
    fn drop(&mut self) {
        self.metrics.record(self.lane, self.units, self.started.elapsed(), self.throttled);
    }
}

/// One account's budget, in-flight limits, and metrics, shared by all lane handles.
struct Limits {
    budget: RequestBudget,
    metrics: Arc<Metrics>,
    account: Arc<Semaphore>,
    background: Arc<Semaphore>,
}

impl Limits {
    fn new() -> Self {
        Self::with_budget(
            RequestBudget::new(BudgetConfig::new(UNITS_PER_MINUTE, BURST_UNITS), DEFAULT_SHARE_PERCENT),
            ACCOUNT_REQUESTS,
            BACKGROUND_REQUESTS,
        )
    }

    fn with_budget(budget: RequestBudget, account: usize, background: usize) -> Self {
        Self {
            budget,
            metrics: Arc::new(Metrics::default()),
            account: Arc::new(Semaphore::new(account)),
            background: Arc::new(Semaphore::new(background)),
        }
    }

    async fn slots(&self, lane: Lane) -> Option<Slots> {
        let background = if lane == Lane::Foreground {
            None
        } else {
            Some(Arc::clone(&self.background).acquire_owned().await.ok()?)
        };
        let account = Arc::clone(&self.account).acquire_owned().await.ok()?;
        Some(Slots { _background: background, _account: account })
    }
}

struct Slots {
    _background: Option<tokio::sync::OwnedSemaphorePermit>,
    _account: tokio::sync::OwnedSemaphorePermit,
}

/// RAII guard that holds budget slots and records metrics on drop.
struct BudgetGuard {
    _limits: Arc<Limits>,
    _slots: Slots,
    _measurement: Measurement,
}

/// A lane-specific handle to an ImapAccount that charges the correct lane.
struct ImapAccountLane {
    account: Arc<ImapAccount>,
    lane: Lane,
}

impl MailProvider for ImapAccountLane {
    fn capabilities(&self) -> Capabilities {
        self.account.capabilities()
    }

    fn request_metrics(&self) -> RequestMetrics {
        self.account.request_metrics()
    }

    fn with_lane(&self, _lane: Lane) -> Option<Arc<dyn MailProvider>> {
        None // Lane handles don't support further lane splitting
    }

    fn set_request_budget(&self, percent: u8) {
        self.account.set_request_budget(percent);
    }

    fn record_backoff(&self, elapsed: Duration) {
        self.account.record_backoff(elapsed);
    }

    fn supports_organizing_push(&self) -> bool {
        self.account.supports_organizing_push()
    }

    fn apply<'a>(&'a self, operation: &'a RemoteOperation) -> ProviderFuture<'a, ApplyResult> {
        let lane = self.lane;
        let cost = imap_cost::COPY + imap_cost::STORE_FLAGS + imap_cost::EXPUNGE;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, cost, || account.apply(operation)).await
        })
    }

    fn supports_sending(&self) -> bool {
        self.account.supports_sending()
    }

    fn send<'a>(&'a self, message: Outgoing<'a>) -> ProviderFuture<'a, SendOutcome> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            // SMTP send + optional APPEND to Sent
            account.with_budget(lane, imap_cost::APPEND, || account.send(message)).await
        })
    }

    fn find_sent<'a>(&'a self, rfc_message_id: &'a str) -> ProviderFuture<'a, bool> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::SEARCH, || account.find_sent(rfc_message_id)).await
        })
    }

    fn supports_drafts(&self) -> bool {
        self.account.supports_drafts()
    }

    fn save_draft<'a>(&'a self, draft: DraftSave<'a>) -> ProviderFuture<'a, DraftSaveOutcome> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::APPEND, || account.save_draft(draft)).await
        })
    }

    fn delete_draft<'a>(&'a self, reference: &'a str) -> ProviderFuture<'a, ()> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::EXPUNGE, || account.delete_draft(reference)).await
        })
    }

    fn list_drafts(&self) -> ProviderFuture<'_, Vec<RemoteDraft>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::LIST, || account.list_drafts()).await
        })
    }

    fn read_draft<'a>(
        &'a self,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<RemoteDraftContent>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::FETCH_MESSAGE, || account.read_draft(reference)).await
        })
    }

    fn supports_folder_management(&self) -> bool {
        self.account.supports_folder_management()
    }

    fn create_folder<'a>(&'a self, name: &'a str) -> ProviderFuture<'a, RemoteMailbox> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::CREATE + imap_cost::SUBSCRIBE, || account.create_folder(name)).await
        })
    }

    fn rename_folder<'a>(
        &'a self,
        reference: &'a str,
        name: &'a str,
    ) -> ProviderFuture<'a, RemoteMailbox> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::RENAME, || account.rename_folder(reference, name)).await
        })
    }

    fn drain_folder<'a>(
        &'a self,
        reference: &'a str,
    ) -> ProviderFuture<'a, Vec<hotkey_engine::provider::FolderRelocation>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::COPY + imap_cost::EXPUNGE, || account.drain_folder(reference)).await
        })
    }

    fn delete_folder<'a>(&'a self, reference: &'a str) -> ProviderFuture<'a, FolderDeletion> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::DELETE, || account.delete_folder(reference)).await
        })
    }

    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::LIST, || account.mailboxes()).await
        })
    }

    fn mailbox_counts<'a>(
        &'a self,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<RemoteMailboxCounts>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::STATUS, || account.mailbox_counts(reference)).await
        })
    }

    fn scopes(&self) -> ProviderFuture<'_, Vec<String>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::LIST, || account.scopes()).await
        })
    }

    fn current_cursor<'a>(&'a self, scope: &'a str) -> ProviderFuture<'a, String> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::SELECT + imap_cost::SEARCH, || account.current_cursor(scope)).await
        })
    }

    fn changes_since<'a>(&'a self, scope: &'a str, cursor: &'a str) -> ProviderFuture<'a, Changes> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::SELECT + imap_cost::SEARCH, || account.changes_since(scope, cursor)).await
        })
    }

    fn changes_page<'a>(
        &'a self,
        scope: &'a str,
        cursor: &'a str,
        page: Option<&'a str>,
    ) -> ProviderFuture<'a, ChangesPage> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::SELECT + imap_cost::SEARCH, || account.changes_page(scope, cursor, page)).await
        })
    }

    fn list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, ListedPage> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::SELECT + imap_cost::SEARCH, || account.list(scope, page, limit)).await
        })
    }

    fn priority_list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, Option<PriorityPage>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::SELECT + imap_cost::SEARCH, || account.priority_list(scope, page, limit)).await
        })
    }

    fn inbox_list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, Option<ListedPage>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::SELECT + imap_cost::SEARCH, || account.inbox_list(scope, page, limit)).await
        })
    }

    fn recent_list<'a>(
        &'a self,
        scope: &'a str,
        since: i64,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, Option<ListedPage>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::SELECT + imap_cost::SEARCH, || account.recent_list(scope, since, page, limit)).await
        })
    }

    fn headers<'a>(
        &'a self,
        scope: &'a str,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<Vec<u8>>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::FETCH_HEADERS, || account.headers(scope, reference)).await
        })
    }

    fn heads<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteHead>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::FETCH_HEADERS, || account.heads(scope, references)).await
        })
    }

    fn full<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, RemoteFull> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::FETCH_MESSAGE, || account.full(scope, reference)).await
        })
    }

    fn attachment<'a>(
        &'a self,
        scope: &'a str,
        reference: &'a str,
        request: hotkey_engine::provider::AttachmentRequest<'a>,
    ) -> ProviderFuture<'a, Vec<u8>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::FETCH_RAW, || account.attachment(scope, reference, request)).await
        })
    }

    fn states<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteState>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::FETCH_SUMMARY, || account.states(scope, references)).await
        })
    }

    fn raw<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, Vec<u8>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::FETCH_RAW, || account.raw(scope, reference)).await
        })
    }

    fn open_notification_channel(
        &self,
    ) -> ProviderFuture<'_, Option<Box<dyn hotkey_engine::notification::NotificationChannel>>> {
        let lane = self.lane;
        let account = Arc::clone(&self.account);
        Box::pin(async move {
            account.with_budget(lane, imap_cost::IDLE, || account.open_notification_channel()).await
        })
    }
}

pub struct ImapAccount {
    server: ServerSettings,
    credentials: Credentials,
    cursors: Mutex<CursorRecords>,
    pending_creations: Mutex<BTreeSet<String>>,
    limits: Arc<Limits>,
    connection_pool: Mutex<Vec<Connection>>,
    self_ref: Weak<ImapAccount>,
}

#[derive(Default)]
struct CursorRecords {
    next_sequence: u64,
    records: HashMap<String, RecordedCursor>,
    order: VecDeque<String>,
}

#[derive(Clone)]
struct RecordedCursor {
    scope: String,
    uid_validity: NonZeroU32,
    uids: BTreeSet<NonZeroU32>,
    unread: HashMap<NonZeroU32, bool>,
}

impl CursorRecords {
    fn new() -> Self {
        let start = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos() as u64)
            .unwrap_or(1)
            .max(1);
        Self {
            next_sequence: start,
            ..Self::default()
        }
    }

    fn get(&self, scope: &str, cursor: &str) -> Option<RecordedCursor> {
        self.records
            .get(cursor)
            .filter(|record| record.scope == scope)
            .cloned()
    }

    fn remember(
        &mut self,
        scope: &str,
        uid_validity: NonZeroU32,
        uids: BTreeSet<NonZeroU32>,
        unread: HashMap<NonZeroU32, bool>,
    ) -> String {
        self.next_sequence += 1;
        let cursor = encode_cursor(uid_validity, uids.last().copied(), self.next_sequence);
        self.records.insert(
            cursor.clone(),
            RecordedCursor {
                scope: scope.to_owned(),
                uid_validity,
                uids,
                unread,
            },
        );
        self.order.push_back(cursor.clone());
        self.evict(scope);
        cursor
    }

    fn evict(&mut self, scope: &str) {
        let scoped: Vec<String> = self
            .order
            .iter()
            .filter(|cursor| {
                self.records
                    .get(*cursor)
                    .is_some_and(|record| record.scope == scope)
            })
            .cloned()
            .collect();
        let excess = scoped.len().saturating_sub(RECORDS_PER_SCOPE);
        for cursor in scoped.into_iter().take(excess) {
            self.records.remove(&cursor);
            self.order.retain(|existing| existing != &cursor);
        }
    }
}

impl ImapAccount {
    /// Creates a new IMAP account wrapped in an Arc with a self-reference for lane handling.
    pub fn new(server: ServerSettings, credentials: Credentials) -> Arc<Self> {
        Arc::new_cyclic(|weak| Self {
            server,
            credentials,
            cursors: Mutex::new(CursorRecords::new()),
            pending_creations: Mutex::new(BTreeSet::new()),
            limits: Arc::new(Limits::new()),
            connection_pool: Mutex::new(Vec::new()),
            self_ref: weak.clone(),
        })
    }

    /// Returns an Arc to this account, for use with lane handles.
    fn as_arc(&self) -> Arc<Self> {
        // This is a programming invariant: Arc::new_cyclic guarantees the weak ref is valid
        // as long as the account exists. Failure indicates a bug in account lifecycle management.
        self.self_ref.upgrade().expect("ImapAccount weak ref unexpectedly expired; this is a bug")
    }

    fn creation_pending(&self, wire: &str) -> bool {
        self.pending_creations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains(wire)
    }

    fn remember_creation(&self, wire: &str) {
        self.pending_creations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(wire.to_owned());
    }

    fn forget_creation(&self, wire: &str) {
        self.pending_creations
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(wire);
    }

    /// Gets a connection from the pool, or creates a new one if the pool is empty.
    async fn get_connection(&self) -> Result<Connection, ProviderError> {
        let conn = {
            let mut pool = self.connection_pool.lock().unwrap_or_else(|e| e.into_inner());
            pool.pop()
        };
        match conn {
            Some(mut conn) => {
                // Verify the connection is still alive with a NOOP
                if conn.session.noop().await.is_err() {
                    // Connection is dead, create a new one
                    Connection::open(&self.server, &self.credentials)
                        .await
                        .map_err(provider_error)
                } else {
                    Ok(conn)
                }
            }
            None => {
                // Pool empty, create new connection
                Connection::open(&self.server, &self.credentials)
                    .await
                    .map_err(provider_error)
            }
        }
    }

    /// Returns a connection to the pool if there's space, otherwise closes it.
    async fn return_connection(&self, conn: Connection) {
        let should_close = {
            let pool = self.connection_pool.lock().unwrap_or_else(|e| e.into_inner());
            pool.len() >= ACCOUNT_REQUESTS
        };
        if should_close {
            let _ = conn.close().await;
        } else {
            let mut pool = self.connection_pool.lock().unwrap_or_else(|e| e.into_inner());
            pool.push(conn);
        }
    }

    /// Acquires budget and concurrency slots for an IMAP operation.
    /// Returns a guard that releases slots when dropped and records metrics.
    async fn acquire_budget(&self, lane: Lane, cost: u32) -> Result<BudgetGuard, ProviderError> {
        let limits = Arc::clone(&self.limits);
        limits.budget.acquire(lane, cost).await;
        let slots = limits.slots(lane).await.ok_or(ProviderError::Temporary)?;
        let measurement = Metrics::measure(Arc::clone(&limits.metrics), lane, cost);
        Ok(BudgetGuard { _limits: limits, _slots: slots, _measurement: measurement })
    }

    /// Runs a closure with budget acquired for the given lane and cost.
    async fn with_budget<F, Fut, T>(&self, lane: Lane, cost: u32, f: F) -> Result<T, ProviderError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, ProviderError>>,
    {
        let _guard = self.acquire_budget(lane, cost).await?;
        f().await
    }

    fn recorded(&self, scope: &str, cursor: &str) -> Option<RecordedCursor> {
        self.cursors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(scope, cursor)
    }

    fn remember(
        &self,
        scope: &str,
        uid_validity: NonZeroU32,
        uids: BTreeSet<NonZeroU32>,
        unread: HashMap<NonZeroU32, bool>,
    ) -> String {
        self.cursors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remember(scope, uid_validity, uids, unread)
    }

    async fn unread_flags(
        &self,
        connection: &mut Connection,
        scope: &str,
        uid_validity: NonZeroU32,
        uids: &[NonZeroU32],
    ) -> Result<HashMap<NonZeroU32, bool>, ImapError> {
        if uids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(connection
            .flags(scope, uid_validity, uids)
            .await?
            .into_iter()
            .collect())
    }

    async fn find_sent_folder(&self) -> Result<Option<String>, ProviderError> {
        let mut connection = self.get_connection().await?;
        let mailboxes = connection.mailboxes().await.map_err(provider_error)?;
        let sent = mailboxes
            .into_iter()
            .find(|mailbox| mailbox.role == Some(Role::Sent))
            .map(|mailbox| mailbox.reference);
        self.return_connection(connection).await;
        Ok(sent)
    }

    async fn find_drafts_folder(&self) -> Result<Option<String>, ProviderError> {
        let mut connection = self.get_connection().await?;
        let mailboxes = connection.mailboxes().await.map_err(provider_error)?;
        let drafts = mailboxes
            .into_iter()
            .find(|mailbox| mailbox.role == Some(Role::Drafts))
            .map(|mailbox| mailbox.reference);
        self.return_connection(connection).await;
        Ok(drafts)
    }

    async fn append_message(
        &self,
        folder: &str,
        message: &[u8],
    ) -> Result<Option<RemoteLocation>, ProviderError> {
        let mut connection = self.get_connection().await?;
        let result = Self::append_internal(&mut connection, folder, message).await;
        self.return_connection(connection).await;
        result
    }

    async fn append_internal(
        connection: &mut Connection,
        folder: &str,
        message: &[u8],
    ) -> Result<Option<RemoteLocation>, ProviderError> {
        let literal = format!("{{{}}}\r\n", message.len());
        let command = format!("APPEND \"{}\" {}", folder, literal);
        connection
            .session
            .run_command(command)
            .await
            .map_err(|e| provider_error(ImapError::from_session(&e)))?;
        connection
            .session
            .get_mut()
            .write_all(message)
            .await
            .map_err(|_| provider_error(ImapError::ConnectionLost))?;
        connection
            .session
            .get_mut()
            .flush()
            .await
            .map_err(|_| provider_error(ImapError::ConnectionLost))?;

        let mut append_uid = None;
        loop {
            let data = connection
                .session
                .read_response()
                .await
                .map_err(|_| provider_error(ImapError::ConnectionLost))?
                .ok_or(provider_error(ImapError::ConnectionLost))?;
            match data.parsed() {
                async_imap::imap_proto::Response::Done { status, .. } => {
                    match status {
                        async_imap::imap_proto::Status::Ok => {
                            if let Some(append_uid) = append_uid {
                                return Ok(Some(append_uid));
                            }
                            return Ok(None);
                        }
                        _ => return Err(provider_error(ImapError::WriteRefused)),
                    }
                }
                async_imap::imap_proto::Response::Data {
                    status: async_imap::imap_proto::Status::Ok,
                    outcome,
                    ..
                } => {
                    if let Some(async_imap::imap_proto::ResponseCode::AppendUid(validity, uids)) = outcome.code.as_ref()
                        && let Some(validity) = std::num::NonZeroU32::new(*validity)
                        && let Some(uid) = uids.first().and_then(|u| match u {
                            async_imap::imap_proto::rfc4315::UidSetMember::Uid(uid) => std::num::NonZeroU32::new(*uid),
                            _ => None,
                        })
                    {
                        append_uid = Some(RemoteLocation {
                            scope: folder.to_owned(),
                            reference: format!("{}:{}", validity.get(), uid.get()),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    async fn search_by_message_id(
        &self,
        folder: &str,
        message_id: &str,
    ) -> Result<bool, ProviderError> {
        let mut connection = self.get_connection().await?;
        let result = Self::search_by_message_id_internal(&mut connection, folder, message_id).await;
        self.return_connection(connection).await;
        result
    }

    async fn search_by_message_id_internal(
        connection: &mut Connection,
        _folder: &str,
        message_id: &str,
    ) -> Result<bool, ProviderError> {
        let query = format!("HEADER Message-ID \"{}\"", message_id);
        let request = connection
            .session
            .run_command(&format!("SEARCH {}", query))
            .await
            .map_err(|e| provider_error(ImapError::from_session(&e)))?;
        loop {
            let response = connection
                .session
                .read_response()
                .await
                .map_err(|_| provider_error(ImapError::ConnectionLost))?
                .ok_or(provider_error(ImapError::ConnectionLost))?;
            match response.parsed() {
                async_imap::imap_proto::Response::MailboxData(
                    async_imap::imap_proto::MailboxDatum::Search(found),
                ) if !found.is_empty() => {
                    return Ok(true);
                }
                async_imap::imap_proto::Response::Done { tag, status, .. } if *tag == request => {
                    return match status {
                        async_imap::imap_proto::Status::Ok => Ok(false),
                        _ => Err(provider_error(ImapError::Protocol)),
                    };
                }
                async_imap::imap_proto::Response::Data {
                    status: async_imap::imap_proto::Status::Bye,
                    ..
                } => return Err(provider_error(ImapError::ConnectionLost)),
                _ => {}
            }
        }
    }
    async fn drafts_folder(&self) -> Result<Option<String>, ProviderError> {
        self.find_drafts_folder().await
    }

    async fn list_drafts_internal(
        connection: &mut Connection,
        folder: &str,
    ) -> Result<Vec<RemoteDraft>, ProviderError> {
        let snapshot = connection
            .session
            .examine(folder)
            .await
            .map_err(|e| provider_error(ImapError::from_session(&e)))?;
        let uid_validity = snapshot
            .uid_validity
            .and_then(NonZeroU32::new)
            .ok_or(provider_error(ImapError::Protocol))?;
        let uids = Self::search_uids(connection, "UID SEARCH ALL").await?;
        Ok(uids
            .into_iter()
            .map(|uid| RemoteDraft {
                reference: format!("{}:{}", uid_validity.get(), uid.get()),
                revision: format!("{}:{}", uid_validity.get(), uid.get()),
            })
            .collect())
    }

    async fn search_uids(
        connection: &mut Connection,
        query: &str,
    ) -> Result<Vec<NonZeroU32>, ProviderError> {
        let request = connection
            .session
            .run_command(query)
            .await
            .map_err(|e| provider_error(ImapError::from_session(&e)))?;
        let mut uids = None;
        loop {
            let response = connection
                .session
                .read_response()
                .await
                .map_err(|_| provider_error(ImapError::ConnectionLost))?
                .ok_or(provider_error(ImapError::ConnectionLost))?;
            match response.parsed() {
                async_imap::imap_proto::Response::MailboxData(
                    async_imap::imap_proto::MailboxDatum::Search(found),
                ) if uids.is_none() => {
                    uids = Some(
                        found
                            .iter()
                            .copied()
                            .map(NonZeroU32::new)
                            .collect::<Option<Vec<_>>>()
                            .ok_or(provider_error(ImapError::Protocol))?,
                    );
                }
                async_imap::imap_proto::Response::Done { tag, status, .. } if *tag == request => {
                    return match status {
                        async_imap::imap_proto::Status::Ok => {
                            let mut uids = uids.ok_or(provider_error(ImapError::Protocol))?;
                            uids.sort_unstable_by(|a, b| b.cmp(a));
                            uids.dedup();
                            Ok(uids)
                        }
                        _ => Err(provider_error(ImapError::Protocol)),
                    };
                }
                async_imap::imap_proto::Response::Data {
                    status: async_imap::imap_proto::Status::Bye,
                    ..
                } => return Err(provider_error(ImapError::ConnectionLost)),
                _ => {}
            }
        }
    }

    async fn save_draft_internal(
        connection: &mut Connection,
        folder: &str,
        message: &[u8],
    ) -> Result<Option<RemoteDraft>, ProviderError> {
        let location = Self::append_internal(connection, folder, message).await?;
        Ok(location.map(|loc| RemoteDraft {
            reference: loc.reference.clone(),
            revision: loc.reference,
        }))
    }

    async fn delete_draft_internal(
        connection: &mut Connection,
        folder: &str,
        reference: &str,
    ) -> Result<(), ProviderError> {
        let (uid_validity, uid) = decode_reference(reference).ok_or(provider_error(ImapError::Protocol))?;
        let snapshot = connection
            .session
            .examine(folder)
            .await
            .map_err(|e| provider_error(ImapError::from_session(&e)))?;
        let current_validity = snapshot
            .uid_validity
            .and_then(NonZeroU32::new)
            .ok_or(provider_error(ImapError::Protocol))?;
        if current_validity != uid_validity {
            return Err(provider_error(ImapError::StaleGeneration));
        }
        let uid_str = uid.get().to_string();
        connection
            .session
            .run_command(&format!("UID STORE {uid_str} +FLAGS.SILENT (\\Deleted)"))
            .await
            .map_err(|e| provider_error(ImapError::from_session(&e)))?;
        connection
            .session
            .run_command(&format!("UID EXPUNGE {uid_str}"))
            .await
            .map_err(|e| provider_error(ImapError::from_session(&e)))?;
        Ok(())
    }

    async fn read_draft_internal(
        connection: &mut Connection,
        folder: &str,
        reference: &str,
    ) -> Result<Option<RemoteDraftContent>, ProviderError> {
        let (uid_validity, uid) = decode_reference(reference).ok_or(provider_error(ImapError::Protocol))?;
        let snapshot = connection
            .session
            .examine(folder)
            .await
            .map_err(|e| provider_error(ImapError::from_session(&e)))?;
        let current_validity = snapshot
            .uid_validity
            .and_then(NonZeroU32::new)
            .ok_or(provider_error(ImapError::Protocol))?;
        if current_validity != uid_validity {
            return Err(provider_error(ImapError::StaleGeneration));
        }
        let fetch_cmd = format!("UID FETCH {} (UID FLAGS INTERNALDATE BODY.PEEK[])", uid.get());
        let request = connection
            .session
            .run_command(&fetch_cmd)
            .await
            .map_err(|e| provider_error(ImapError::from_session(&e)))?;
        let mut raw = None;
        let mut _unread = false;
        let mut _received_at = 0;
        loop {
            let response = connection
                .session
                .read_response()
                .await
                .map_err(|_| provider_error(ImapError::ConnectionLost))?
                .ok_or(provider_error(ImapError::ConnectionLost))?;
            match response.parsed() {
                async_imap::imap_proto::Response::Fetch(_, attributes) => {
                    for attr in attributes {
                        match attr {
                            async_imap::imap_proto::AttributeValue::Flags(flags) => {
                                _unread = !flags.iter().any(|f| f.as_ref().eq_ignore_ascii_case("\\Seen"));
                            }
                            async_imap::imap_proto::AttributeValue::InternalDate(date) => {
                                if let Some(ms) = crate::internal_date::to_unix_millis(date) {
                                    _received_at = ms;
                                }
                            }
                            async_imap::imap_proto::AttributeValue::BodySection {
                                section: None,
                                data: Some(data),
                                ..
                            } => {
                                raw = Some(data.to_vec());
                            }
                            _ => {}
                        }
                    }
                }
                async_imap::imap_proto::Response::Done { tag, status, .. } if *tag == request => {
                    if *status != async_imap::imap_proto::Status::Ok {
                        return Err(provider_error(ImapError::Protocol));
                    }
                    break;
                }
                async_imap::imap_proto::Response::Data {
                    status: async_imap::imap_proto::Status::Bye,
                    ..
                } => return Err(provider_error(ImapError::ConnectionLost)),
                _ => {}
            }
        }
        let raw = raw.ok_or(provider_error(ImapError::Protocol))?;
        let draft = RemoteDraft {
            reference: reference.to_owned(),
            revision: reference.to_owned(),
        };
        let thread = Self::extract_thread(&raw);
        Ok(Some(RemoteDraftContent { draft, raw, thread }))
    }

    fn extract_thread(raw: &[u8]) -> Option<String> {
        let msg_str = std::str::from_utf8(raw).ok()?;
        for line in msg_str.lines() {
            if let Some(in_reply_to) = line.strip_prefix("In-Reply-To:") {
                return Some(in_reply_to.trim().to_owned());
            }
            if let Some(references) = line.strip_prefix("References:") {
                return Some(references.trim().to_owned());
            }
            if line.is_empty() {
                break;
            }
        }
        None
    }

    fn open_notification_channel(
        &self,
    ) -> ProviderFuture<'_, Option<Box<dyn NotificationChannel>>> {
        Box::pin(async move {
            let mut connection = self.get_connection().await?;
            let capabilities = connection
                .session
                .capabilities()
                .await
                .map_err(|e| provider_error(ImapError::from_session(&e)))?;
            let has_idle = capabilities.iter().any(|cap| {
                matches!(cap, async_imap::types::Capability::Atom(name) if name.eq_ignore_ascii_case("IDLE"))
            });
            self.return_connection(connection).await;
            if !has_idle {
                return Ok(None);
            }
            Ok(Some(Box::new(ImapNotificationChannel::new(
                self.server.clone(),
                self.credentials.clone(),
            )) as Box<dyn NotificationChannel>))
        })
    }
}

struct ImapNotificationChannel {
    server: ServerSettings,
    credentials: Credentials,
    session: Mutex<Option<async_imap::Session<tokio_native_tls::TlsStream<tokio::net::TcpStream>>>>,
    cancelled: Mutex<bool>,
}

impl ImapNotificationChannel {
    fn new(server: ServerSettings, credentials: Credentials) -> Self {
        Self {
            server,
            credentials,
            session: Mutex::new(None),
            cancelled: Mutex::new(false),
        }
    }

    fn is_cancelled(&self) -> bool {
        *self.cancelled.lock().unwrap_or_else(|e| e.into_inner())
    }

    async fn ensure_session(&self) -> Result<(), ProviderError> {
        if self.is_cancelled() {
            return Err(provider_error(ImapError::ConnectionLost));
        }
        let needs_init = {
            let session_guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
            session_guard.is_none()
        };
        if needs_init {
            let connection = Connection::open(&self.server, &self.credentials).await
                .map_err(provider_error)?;
            let mut session = connection.session;
            session
                .select("INBOX")
                .await
                .map_err(|e| provider_error(ImapError::from_session(&e)))?;
            *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(session);
        }
        Ok(())
    }

    async fn run_idle_once(&self) -> Result<ChannelSignal, ProviderError> {
        self.ensure_session().await?;

        // Get session and release lock before awaiting
        let session = {
            let mut session_guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
            session_guard.take()
        };
        let Some(mut session) = session else {
            return Err(provider_error(ImapError::Protocol));
        };

        // Start IDLE
        let request = session
            .run_command("IDLE")
            .await
            .map_err(|e| provider_error(ImapError::from_session(&e)))?;
        // Wait for continuation response
        loop {
            if self.is_cancelled() {
                *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(session);
                return Err(provider_error(ImapError::ConnectionLost));
            }
            let response = session
                .read_response()
                .await
                .map_err(|_| provider_error(ImapError::ConnectionLost))?
                .ok_or(provider_error(ImapError::ConnectionLost))?;
            match response.parsed() {
                async_imap::imap_proto::Response::Continue { .. } => break,
                async_imap::imap_proto::Response::Done { tag, status, .. } if *tag == request => {
                    if *status == async_imap::imap_proto::Status::Bad {
                        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(session);
                        return Err(provider_error(ImapError::Protocol));
                    }
                    *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(session);
                    return Err(provider_error(ImapError::Protocol));
                }
                _ => {}
            }
        }

        // Wait for unsolicited responses (EXISTS, EXPUNGE, etc.) or timeout
        let deadline = tokio::time::Instant::now() + Duration::from_secs(29 * 60);
        let result;

        loop {
            if self.is_cancelled() {
                *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(session);
                return Err(provider_error(ImapError::ConnectionLost));
            }
            let timeout = deadline.saturating_duration_since(tokio::time::Instant::now());
            if timeout.is_zero() {
                result = ChannelSignal::Heartbeat;
                break;
            }

            match tokio::time::timeout(timeout, session.read_response()).await {
                Ok(Ok(Some(response))) => {
                    match response.parsed() {
                        async_imap::imap_proto::Response::Data {
                            status: async_imap::imap_proto::Status::Ok,
                            ..
                        } => {
                            // OK response (keepalive), continue waiting
                            continue;
                        }
                        async_imap::imap_proto::Response::Continue { .. } => {
                            continue;
                        }
                        async_imap::imap_proto::Response::Done { .. } => {
                            // IDLE ended unexpectedly
                            result = ChannelSignal::Closed;
                            break;
                        }
                        _ => {
                            // Any other response is a hint (EXISTS, EXPUNGE, RECENT, etc.)
                            result = ChannelSignal::Hint;
                            break;
                        }
                    }
                }
                Ok(Ok(None)) => {
                    // Connection closed
                    result = ChannelSignal::Closed;
                    break;
                }
                Ok(Err(_)) | Err(_) => {
                    // Timeout or error
                    result = ChannelSignal::Heartbeat;
                    break;
                }
            }
        }

        // End IDLE
        let _ = session.run_command_untagged("DONE").await;
        // Read the DONE response
        loop {
            let response = session
                .read_response()
                .await
                .map_err(|_| provider_error(ImapError::ConnectionLost))?;
            let Some(response) = response else {
                break;
            };
            if let async_imap::imap_proto::Response::Done { .. } = response.parsed() {
                // Check if this is the response to our DONE
                break;
            }
        }

        // Return session to pool
        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(session);
        Ok(result)
    }
}

impl NotificationChannel for ImapNotificationChannel {
    fn heartbeat_interval(&self) -> Duration {
        Duration::from_secs(30 * 60)
    }

    fn next_signal(&mut self) -> hotkey_engine::notification::ChannelFuture<'_, ChannelSignal> {
        Box::pin(async move {
            loop {
                if self.is_cancelled() {
                    return ChannelSignal::Closed;
                }
                match self.run_idle_once().await {
                    Ok(ChannelSignal::Hint) => return ChannelSignal::Hint,
                    Ok(ChannelSignal::Heartbeat) => continue,
                    Ok(ChannelSignal::Closed) | Err(_) => return ChannelSignal::Closed,
                }
            }
        })
    }
}

impl Drop for ImapNotificationChannel {
    fn drop(&mut self) {
        *self.cancelled.lock().unwrap_or_else(|e| e.into_inner()) = true;
    }
}

impl MailProvider for ImapAccount {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            read_inbox: true,
            organize: true,
            multi_membership: false,
        }
    }

    fn request_metrics(&self) -> RequestMetrics {
        self.limits.metrics.snapshot()
    }

    fn with_lane(&self, lane: Lane) -> Option<Arc<dyn MailProvider>> {
        Some(Arc::new(ImapAccountLane {
            account: self.as_arc(),
            lane,
        }))
    }

    fn set_request_budget(&self, percent: u8) {
        self.limits.budget.set_share(percent);
    }

    fn record_backoff(&self, elapsed: Duration) {
        self.limits.metrics.record_backoff(elapsed);
    }

    fn supports_organizing_push(&self) -> bool {
        true
    }

    fn supports_sending(&self) -> bool {
        true
    }

    fn send<'a>(&'a self, outgoing: Outgoing<'a>) -> ProviderFuture<'a, SendOutcome> {
        Box::pin(async move {
            let message = outgoing.raw;

            let smtp_server = SmtpServerSettings {
                host: self.server.host.clone(),
                // Port 0 is reserved and invalid; ServerSettings construction should ensure port > 0.
                // This is a programming invariant; failure indicates a bug in server configuration.
                port: std::num::NonZeroU16::new(self.server.port)
                    .expect("SMTP port must be non-zero; this is a bug in server configuration"),
                security: match self.server.security {
                    crate::Security::ImplicitTls => SmtpSecurity::ImplicitTls,
                    crate::Security::StartTls => SmtpSecurity::StartTls,
                },
                extra_root_certificate: self.server.extra_root_certificate.clone(),
            };
            let smtp_credentials = SmtpCredentials {
                username: self.credentials.username.clone(),
                password: self.credentials.password.clone(),
            };

            let mut smtp = SmtpConnection::connect(&smtp_server, &smtp_credentials)
                .await
                .map_err(ProviderError::from)?;

            let outcome = smtp.send_message(message).await.map_err(ProviderError::from)?;

            let _ = smtp.quit().await;

            if let SendOutcome::Accepted { .. } = outcome
                && let Some(sent_folder) = self.find_sent_folder().await?
            {
                let location = self.append_message(&sent_folder, message).await?;
                return Ok(SendOutcome::Accepted { location });
            }

            Ok(outcome)
        })
    }

    fn find_sent<'a>(&'a self, rfc_message_id: &'a str) -> ProviderFuture<'a, bool> {
        Box::pin(async move {
            if let Some(sent_folder) = self.find_sent_folder().await? {
                self.search_by_message_id(&sent_folder, rfc_message_id)
                    .await
            } else {
                Ok(false)
            }
        })
    }

    fn supports_drafts(&self) -> bool {
        true
    }

    fn save_draft<'a>(&'a self, draft: DraftSave<'a>) -> ProviderFuture<'a, DraftSaveOutcome> {
        Box::pin(async move {
            let Some(drafts_folder) = self.drafts_folder().await? else {
                return Err(ProviderError::Failed);
            };
            let mut connection = self.get_connection().await?;

            // If replacing an existing draft, delete it first
            if let Some(replaces) = draft.replaces {
                let _ = Self::delete_draft_internal(&mut connection, &drafts_folder, replaces).await;
            }

            let result = Self::save_draft_internal(&mut connection, &drafts_folder, draft.raw).await;
            self.return_connection(connection).await;
            match result {
                Ok(Some(remote_draft)) => Ok(DraftSaveOutcome::Saved(remote_draft)),
                Ok(None) => Err(ProviderError::Failed),
                Err(e) => Err(e),
            }
        })
    }

    fn delete_draft<'a>(&'a self, reference: &'a str) -> ProviderFuture<'a, ()> {
        Box::pin(async move {
            let Some(drafts_folder) = self.drafts_folder().await? else {
                return Ok(());
            };
            let mut connection = self.get_connection().await?;
            let result = Self::delete_draft_internal(&mut connection, &drafts_folder, reference).await;
            self.return_connection(connection).await;
            result
        })
    }

    fn list_drafts(&self) -> ProviderFuture<'_, Vec<RemoteDraft>> {
        Box::pin(async move {
            let Some(drafts_folder) = self.drafts_folder().await? else {
                return Ok(Vec::new());
            };
            let mut connection = self.get_connection().await?;
            let result = Self::list_drafts_internal(&mut connection, &drafts_folder).await;
            self.return_connection(connection).await;
            result
        })
    }

    fn read_draft<'a>(
        &'a self,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<RemoteDraftContent>> {
        Box::pin(async move {
            let Some(drafts_folder) = self.drafts_folder().await? else {
                return Ok(None);
            };
            let mut connection = self.get_connection().await?;
            let result = Self::read_draft_internal(&mut connection, &drafts_folder, reference).await;
            self.return_connection(connection).await;
            result
        })
    }

    fn apply<'a>(&'a self, operation: &'a RemoteOperation) -> ProviderFuture<'a, ApplyResult> {
        Box::pin(async move {
            if operation.locations.is_empty() {
                return Ok(ApplyResult::Obsolete);
            }
            let mut connection = self.get_connection().await?;
            let result = connection.apply(operation).await.map_err(retry_stale);
            self.return_connection(connection).await;
            result
        })
    }

    fn supports_folder_management(&self) -> bool {
        true
    }

    fn create_folder<'a>(&'a self, name: &'a str) -> ProviderFuture<'a, RemoteMailbox> {
        Box::pin(async move {
            let wire = mailbox_name::wire_name(name);
            let mailbox = || RemoteMailbox {
                reference: wire.clone(),
                name: name.to_owned(),
                role: None,
                kind: MailboxKind::Label,
                color: None,
            };
            let mut connection = self.get_connection().await?;
            let created = if self.creation_pending(&wire)
                && connection
                    .mailbox_exists(&wire)
                    .await
                    .map_err(provider_error)?
            {
                connection
                    .subscribe_mailbox(&wire)
                    .await
                    .map_err(provider_error)?;
                self.forget_creation(&wire);
                mailbox()
            } else {
                self.forget_creation(&wire);
                let created = connection
                    .create_folder(name)
                    .await
                    .map_err(provider_error)?;
                self.remember_creation(&wire);
                connection
                    .subscribe_mailbox(&wire)
                    .await
                    .map_err(provider_error)?;
                self.forget_creation(&wire);
                created
            };
            self.return_connection(connection).await;
            Ok(created)
        })
    }

    fn rename_folder<'a>(
        &'a self,
        reference: &'a str,
        name: &'a str,
    ) -> ProviderFuture<'a, RemoteMailbox> {
        Box::pin(async move {
            let mut connection = self.get_connection().await?;
            let renamed = connection
                .rename_folder(reference, name)
                .await
                .map_err(provider_error)?;
            self.return_connection(connection).await;
            Ok(renamed)
        })
    }

    fn drain_folder<'a>(
        &'a self,
        reference: &'a str,
    ) -> ProviderFuture<'a, Vec<hotkey_engine::provider::FolderRelocation>> {
        Box::pin(async move {
            let mut connection = self.get_connection().await?;
            let drained = async {
                if !connection
                    .mailbox_exists(reference)
                    .await
                    .map_err(provider_error)?
                {
                    return Ok(Vec::new());
                }
                let archive = archive_reference(&mut connection).await?;
                connection
                    .move_folder_contents(reference, &archive)
                    .await
                    .map_err(provider_error)
            }
            .await;
            self.return_connection(connection).await;
            drained
        })
    }

    fn delete_folder<'a>(&'a self, reference: &'a str) -> ProviderFuture<'a, FolderDeletion> {
        Box::pin(async move {
            let mut connection = self.get_connection().await?;
            let deleted = async {
                // Deleting under the live name could remove mail that arrives
                // between the last drain and DELETE, so the folder is renamed
                // away first; later deliveries to the live name do not reach
                // the mailbox being deleted.
                if !connection
                    .mailbox_exists(reference)
                    .await
                    .map_err(provider_error)?
                {
                    return Ok(FolderDeletion::default());
                }
                // The raw rename would also rename inferiors, which this
                // adapter does not track, so a parent is refused.
                if connection
                    .mailbox_has_children(reference)
                    .await
                    .map_err(provider_error)?
                {
                    return Err(provider_error(ImapError::WriteRefused));
                }
                let tombstone = format!("{reference}{DELETING_SUFFIX}");
                connection
                    .rename_mailbox_raw(reference, &tombstone)
                    .await
                    .map_err(provider_error)?;
                let archive = archive_reference(&mut connection).await?;
                let mut relocated = connection
                    .move_folder_contents(&tombstone, &archive)
                    .await
                    .map_err(provider_error)?;
                // The store records these copies under the live name; the raw
                // rename kept each UID and UIDVALIDITY.
                for moved in &mut relocated {
                    moved.previous.scope = reference.to_owned();
                }
                connection.deselect().await.map_err(provider_error)?;
                connection
                    .delete_mailbox(&tombstone)
                    .await
                    .map_err(provider_error)?;
                Ok(FolderDeletion { relocated })
            }
            .await;
            self.return_connection(connection).await;
            deleted
        })
    }

    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        Box::pin(async move {
            let mut connection = self.get_connection().await?;
            let mailboxes = connection.mailboxes().await.map_err(provider_error)?;
            self.return_connection(connection).await;
            Ok(mailboxes)
        })
    }

    fn scopes(&self) -> ProviderFuture<'_, Vec<String>> {
        Box::pin(async move {
            Ok(self
                .mailboxes()
                .await?
                .into_iter()
                .map(|mailbox| mailbox.reference)
                .collect())
        })
    }

    fn current_cursor<'a>(&'a self, scope: &'a str) -> ProviderFuture<'a, String> {
        Box::pin(async move {
            let mut connection = self.get_connection().await?;
            let snapshot = connection
                .mailbox_snapshot(scope)
                .await
                .map_err(provider_error)?;
            let unread = self
                .unread_flags(
                    &mut connection,
                    scope,
                    snapshot.uid_validity,
                    &snapshot.uids_newest_first,
                )
                .await
                .map_err(retry_stale)?;
            self.return_connection(connection).await;
            Ok(self.remember(
                scope,
                snapshot.uid_validity,
                snapshot.uids_newest_first.into_iter().collect(),
                unread,
            ))
        })
    }

    fn changes_since<'a>(&'a self, scope: &'a str, cursor: &'a str) -> ProviderFuture<'a, Changes> {
        Box::pin(async move {
            let recorded = self
                .recorded(scope, cursor)
                .ok_or(ProviderError::CursorExpired)?;
            let mut connection = self.get_connection().await?;
            let snapshot = connection
                .mailbox_snapshot(scope)
                .await
                .map_err(provider_error)?;
            if snapshot.uid_validity != recorded.uid_validity {
                self.return_connection(connection).await;
                return Err(ProviderError::CursorExpired);
            }
            let current: BTreeSet<NonZeroU32> =
                snapshot.uids_newest_first.iter().copied().collect();
            let uids: Vec<NonZeroU32> = current.iter().copied().collect();
            let unread = self
                .unread_flags(&mut connection, scope, recorded.uid_validity, &uids)
                .await
                .map_err(changes_error)?;
            self.return_connection(connection).await;

            let highest = recorded.uids.last().copied();
            let mut changed =
                changed_references(recorded.uid_validity, &snapshot.uids_newest_first, highest);
            let mut seen: BTreeSet<String> = changed.iter().cloned().collect();
            for (uid, unread) in &unread {
                if recorded
                    .unread
                    .get(uid)
                    .is_some_and(|previous| previous != unread)
                {
                    let reference = encode_reference(recorded.uid_validity, *uid);
                    if seen.insert(reference.clone()) {
                        changed.push(reference);
                    }
                }
            }
            let next = self.remember(scope, recorded.uid_validity, current.clone(), unread);
            Ok(Changes {
                changed,
                removed: removed_references(recorded.uid_validity, &recorded.uids, &current),
                cursor: next,
            })
        })
    }

    fn changes_page<'a>(
        &'a self,
        scope: &'a str,
        cursor: &'a str,
        page: Option<&'a str>,
    ) -> ProviderFuture<'a, ChangesPage> {
        Box::pin(async move {
            const PAGE_SIZE: usize = 100;
            let index = page
                .map_or(Ok(0), str::parse::<usize>)
                .map_err(|_| ProviderError::Failed)?;

            let recorded = self
                .recorded(scope, cursor)
                .ok_or(ProviderError::CursorExpired)?;
            let mut connection = self.get_connection().await?;
            let snapshot = connection
                .mailbox_snapshot(scope)
                .await
                .map_err(provider_error)?;
            if snapshot.uid_validity != recorded.uid_validity {
                self.return_connection(connection).await;
                return Err(ProviderError::CursorExpired);
            }
            let current: BTreeSet<NonZeroU32> =
                snapshot.uids_newest_first.iter().copied().collect();
            let uids: Vec<NonZeroU32> = current.iter().copied().collect();
            let unread = self
                .unread_flags(&mut connection, scope, recorded.uid_validity, &uids)
                .await
                .map_err(changes_error)?;
            self.return_connection(connection).await;

            let highest = recorded.uids.last().copied();
            let mut changed =
                changed_references(recorded.uid_validity, &snapshot.uids_newest_first, highest);
            let mut seen: BTreeSet<String> = changed.iter().cloned().collect();
            for (uid, unread) in &unread {
                if recorded
                    .unread
                    .get(uid)
                    .is_some_and(|previous| previous != unread)
                {
                    let reference = encode_reference(recorded.uid_validity, *uid);
                    if seen.insert(reference.clone()) {
                        changed.push(reference);
                    }
                }
            }
            let removed = removed_references(recorded.uid_validity, &recorded.uids, &current);

            // Compute the cursor once - it represents the state after all changes
            // have been applied, so it should be the same for all pages.
            let next = self.remember(scope, recorded.uid_validity, current.clone(), unread);

            // Page through changed references; removed are returned only on the first page.
            let changed_start = index * PAGE_SIZE;
            let changed_end = changed_start.saturating_add(PAGE_SIZE).min(changed.len());
            let paged_changed = changed
                .get(changed_start..changed_end)
                .map(|slice| slice.to_vec())
                .unwrap_or_default();

            let has_removed = !removed.is_empty();
            let paged_removed = if index == 0 { removed } else { Vec::new() };

            let next_page = (changed_end < changed.len() || (index == 0 && has_removed && changed_end >= changed.len()))
                .then(|| (index + 1).to_string());

            Ok(ChangesPage {
                changes: Changes {
                    changed: paged_changed,
                    removed: paged_removed,
                    cursor: next,
                },
                next_page,
            })
        })
    }

    fn list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, ListedPage> {
        Box::pin(async move {
            let page = page
                .map(|token| decode_page(token).ok_or(ProviderError::PageExpired))
                .transpose()?;
            let limit = usize::try_from(limit).map_err(|_| ProviderError::Failed)?;
            let bounded = limit.checked_add(1).ok_or(ProviderError::Failed)?;
            let mut connection = self.get_connection().await?;
            let snapshot = connection
                .uid_page(scope, page.map(|(_, before)| before), bounded)
                .await
                .map_err(provider_error)?;
            self.return_connection(connection).await;
            if page.is_some_and(|(uid_validity, _)| snapshot.uid_validity != uid_validity) {
                return Err(ProviderError::PageExpired);
            }
            let uid_validity = snapshot.uid_validity;
            let mut uids = snapshot.uids_newest_first;
            let has_more = uids.len() > limit;
            uids.truncate(limit);
            let next_page = has_more
                .then(|| uids.last().map(|uid| encode_page(uid_validity, *uid)))
                .flatten();
            Ok(ListedPage {
                references: uids
                    .into_iter()
                    .map(|uid| encode_reference(uid_validity, uid))
                    .collect(),
                next_page,
            })
        })
    }

    fn mailbox_counts<'a>(
        &'a self,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<RemoteMailboxCounts>> {
        Box::pin(async move {
            let mut connection = self.get_connection().await?;
            let counts = connection
                .mailbox_counts(reference)
                .await
                .map_err(provider_error)?;
            self.return_connection(connection).await;
            Ok(Some(RemoteMailboxCounts {
                messages: counts.messages,
                messages_unread: counts.unread,
                conversations: None,
                conversations_unread: None,
            }))
        })
    }

    fn states<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteState>> {
        Box::pin(async move {
            let wanted = wanted_locations(references);
            let Some((uid_validity, uids)) = fetchable(&wanted) else {
                return Ok(Vec::new());
            };
            let mut connection = self.get_connection().await?;
            let summaries = connection.summaries(scope, uid_validity, &uids).await;
            self.return_connection(connection).await;
            match summaries {
                Ok(summaries) => {
                    let by_uid: HashMap<NonZeroU32, Summary> = summaries
                        .into_iter()
                        .map(|summary| (summary.uid, summary))
                        .collect();
                    Ok(wanted
                        .into_iter()
                        .filter_map(|(reference, validity, uid)| {
                            let summary = (validity == uid_validity)
                                .then(|| by_uid.get(&uid))
                                .flatten()?;
                            Some(remote_state(reference, scope, summary))
                        })
                        .collect())
                }
                Err(ImapError::StaleGeneration) => Ok(Vec::new()),
                Err(error) => Err(provider_error(error)),
            }
        })
    }

    fn heads<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteHead>> {
        Box::pin(async move {
            let wanted = wanted_locations(references);
            let Some((uid_validity, uids)) = fetchable(&wanted) else {
                return Ok(Vec::new());
            };
            let mut connection = self.get_connection().await?;
            let heads = connection.heads(scope, uid_validity, &uids).await;
            self.return_connection(connection).await;
            match heads {
                Ok(heads) => {
                    let by_uid: HashMap<NonZeroU32, (Summary, Vec<u8>)> = heads
                        .into_iter()
                        .map(|head| (head.summary.uid, (head.summary, head.headers)))
                        .collect();
                    Ok(wanted
                        .into_iter()
                        .filter_map(|(reference, validity, uid)| {
                            let (summary, headers) = (validity == uid_validity)
                                .then(|| by_uid.get(&uid))
                                .flatten()?;
                            Some(RemoteHead {
                                state: remote_state(reference, scope, summary),
                                headers: Some(headers.clone()),
                                snippet: None,
                            })
                        })
                        .collect())
                }
                Err(ImapError::StaleGeneration) => Ok(Vec::new()),
                Err(error) => Err(provider_error(error)),
            }
        })
    }

    fn full<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, RemoteFull> {
        Box::pin(async move {
            let (uid_validity, uid) =
                decode_reference(reference).ok_or(ProviderError::MessageMissing)?;
            let mut connection = self.get_connection().await?;
            let message = connection.message(scope, uid_validity, uid).await;
            self.return_connection(connection).await;
            match message {
                Ok(Some(message)) => Ok(RemoteFull {
                    state: remote_state(reference.to_owned(), scope, &message.summary),
                    raw: message.raw,
                }),
                Ok(None) | Err(ImapError::StaleGeneration) => Err(ProviderError::MessageMissing),
                Err(error) => Err(provider_error(error)),
            }
        })
    }

    fn raw<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, Vec<u8>> {
        Box::pin(async move {
            let (uid_validity, uid) =
                decode_reference(reference).ok_or(ProviderError::MessageMissing)?;
            let mut connection = self.get_connection().await?;
            let raw = connection.raw(scope, uid_validity, uid).await;
            self.return_connection(connection).await;
            match raw {
                Ok(Some(raw)) => Ok(raw),
                Ok(None) | Err(ImapError::StaleGeneration) => Err(ProviderError::MessageMissing),
                Err(error) => Err(provider_error(error)),
            }
        })
    }
}

fn wanted_locations(references: &[String]) -> Vec<(String, NonZeroU32, NonZeroU32)> {
    references
        .iter()
        .filter_map(|reference| {
            decode_reference(reference).map(|(validity, uid)| (reference.clone(), validity, uid))
        })
        .collect()
}

fn fetchable(wanted: &[(String, NonZeroU32, NonZeroU32)]) -> Option<(NonZeroU32, Vec<NonZeroU32>)> {
    let (_, uid_validity, _) = wanted.first()?;
    Some((
        *uid_validity,
        wanted
            .iter()
            .filter(|(_, validity, _)| validity == uid_validity)
            .map(|(_, _, uid)| *uid)
            .collect(),
    ))
}

fn remote_state(reference: String, scope: &str, summary: &Summary) -> RemoteState {
    RemoteState {
        reference,
        thread: None,
        mailboxes: vec![scope.to_owned()],
        unread: summary.unread,
        received_at: summary.received_at,
    }
}

fn encode_reference(uid_validity: NonZeroU32, uid: NonZeroU32) -> String {
    format!("{}:{}", uid_validity.get(), uid.get())
}

fn decode_reference(reference: &str) -> Option<(NonZeroU32, NonZeroU32)> {
    let (validity, uid) = reference.split_once(':')?;
    Some((
        NonZeroU32::new(validity.parse().ok()?)?,
        NonZeroU32::new(uid.parse().ok()?)?,
    ))
}

fn encode_cursor(uid_validity: NonZeroU32, highest: Option<NonZeroU32>, sequence: u64) -> String {
    format!(
        "{}:{}:{}",
        uid_validity.get(),
        highest.map_or(0, NonZeroU32::get),
        sequence
    )
}

fn encode_page(uid_validity: NonZeroU32, uid: NonZeroU32) -> String {
    format!("{PAGE_PREFIX}{}:{}", uid_validity.get(), uid.get())
}

fn decode_page(page: &str) -> Option<(NonZeroU32, NonZeroU32)> {
    let (validity, uid) = page.strip_prefix(PAGE_PREFIX)?.split_once(':')?;
    Some((
        NonZeroU32::new(validity.parse().ok()?)?,
        NonZeroU32::new(uid.parse().ok()?)?,
    ))
}

fn changed_references(
    uid_validity: NonZeroU32,
    current_newest_first: &[NonZeroU32],
    highest: Option<NonZeroU32>,
) -> Vec<String> {
    current_newest_first
        .iter()
        .filter(|uid| highest.is_none_or(|highest| **uid > highest))
        .map(|uid| encode_reference(uid_validity, *uid))
        .collect()
}

fn removed_references(
    uid_validity: NonZeroU32,
    recorded: &BTreeSet<NonZeroU32>,
    current: &BTreeSet<NonZeroU32>,
) -> Vec<String> {
    recorded
        .difference(current)
        .map(|uid| encode_reference(uid_validity, *uid))
        .collect()
}

const DELETING_SUFFIX: &str = " (deleting)";

async fn archive_reference(connection: &mut Connection) -> Result<String, ProviderError> {
    connection
        .mailboxes()
        .await
        .map_err(provider_error)?
        .into_iter()
        .find(|mailbox| mailbox.role == Some(Role::Archive))
        .map(|mailbox| mailbox.reference)
        .ok_or(ProviderError::Failed)
}

fn provider_error(error: ImapError) -> ProviderError {
    match error {
        ImapError::AuthenticationRejected | ImapError::LoginDisabled => {
            ProviderError::AuthorizationRejected
        }
        ImapError::UntrustedConnection
        | ImapError::StartTlsUnavailable
        | ImapError::StaleGeneration
        | ImapError::WriteRefused
        | ImapError::WriteUnsupported
        | ImapError::Protocol => ProviderError::Failed,
        ImapError::Unreachable
        | ImapError::TimedOut
        | ImapError::ConnectionLost
        | ImapError::ServerUnavailable => ProviderError::Temporary,
    }
}

fn retry_stale(error: ImapError) -> ProviderError {
    match error {
        ImapError::StaleGeneration => ProviderError::Temporary,
        other => provider_error(other),
    }
}

fn changes_error(error: ImapError) -> ProviderError {
    match error {
        ImapError::StaleGeneration => ProviderError::CursorExpired,
        other => provider_error(other),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn uid(value: u32) -> NonZeroU32 {
        NonZeroU32::new(value).unwrap()
    }

    #[test]
    fn references_round_trip_and_reject_junk() {
        let reference = encode_reference(uid(42), uid(9));
        assert_eq!(reference, "42:9");
        assert_eq!(decode_reference(&reference), Some((uid(42), uid(9))));
        for value in ["", "42", "0:9", "42:0", "x:9", "42:x", "-1:9"] {
            assert_eq!(decode_reference(value), None, "{value}");
        }
    }

    #[test]
    fn cursors_carry_a_sequence_so_every_response_has_its_own() {
        assert_eq!(encode_cursor(uid(42), None, 1), "42:0:1");
        assert_eq!(encode_cursor(uid(42), Some(uid(9)), 2), "42:9:2");
    }

    #[test]
    fn pages_carry_their_generation_and_reject_other_tokens() {
        assert_eq!(
            decode_page(&encode_page(uid(42), uid(9))),
            Some((uid(42), uid(9)))
        );
        for value in [
            "",
            "9",
            "before:",
            "before:9",
            "before:0:9",
            "before:42:0",
            "after:42:9",
        ] {
            assert_eq!(decode_page(value), None, "{value}");
        }
    }

    #[test]
    fn every_remembered_cursor_keeps_its_own_record_for_replay() {
        let mut records = CursorRecords::default();
        let first = records.remember(
            "Work",
            uid(42),
            [uid(9), uid(2)].into_iter().collect(),
            std::collections::HashMap::new(),
        );
        let second = records.remember(
            "Work",
            uid(42),
            [uid(9)].into_iter().collect(),
            std::collections::HashMap::new(),
        );
        assert_ne!(first, second);
        assert_eq!(records.get("Work", &first).unwrap().uids.len(), 2);
        assert_eq!(records.get("Work", &second).unwrap().uids.len(), 1);
        assert!(records.get("Archive", &first).is_none());
    }

    #[test]
    fn older_records_leave_the_replay_window() {
        let mut records = CursorRecords::default();
        let first = records.remember(
            "Work",
            uid(42),
            [uid(9)].into_iter().collect(),
            std::collections::HashMap::new(),
        );
        for _ in 0..RECORDS_PER_SCOPE {
            records.remember(
                "Work",
                uid(42),
                [uid(9)].into_iter().collect(),
                std::collections::HashMap::new(),
            );
        }
        assert!(records.get("Work", &first).is_none());
    }

    #[test]
    fn changes_hold_only_uids_newer_than_the_cursor() {
        assert_eq!(
            changed_references(uid(42), &[uid(12), uid(9), uid(2)], Some(uid(9))),
            ["42:12"]
        );
        assert_eq!(
            changed_references(uid(42), &[uid(12), uid(9), uid(2)], None),
            ["42:12", "42:9", "42:2"]
        );
        assert!(changed_references(uid(42), &[], None).is_empty());
    }

    #[test]
    fn removals_are_the_recorded_uids_missing_from_the_server() {
        let recorded: BTreeSet<_> = [uid(9), uid(2), uid(5)].into_iter().collect();
        let current: BTreeSet<_> = [uid(9), uid(7)].into_iter().collect();
        assert_eq!(
            removed_references(uid(42), &recorded, &current),
            ["42:2", "42:5"]
        );
        assert!(removed_references(uid(42), &recorded, &recorded).is_empty());
    }

    #[test]
    fn requests_only_the_generation_of_their_first_reference() {
        let wanted = wanted_locations(&[
            "42:9".to_owned(),
            "42:2".to_owned(),
            "7:1".to_owned(),
            "junk".to_owned(),
        ]);
        assert_eq!(
            wanted,
            [
                ("42:9".to_owned(), uid(42), uid(9)),
                ("42:2".to_owned(), uid(42), uid(2)),
                ("7:1".to_owned(), uid(7), uid(1)),
            ]
        );
        let (uid_validity, uids) = fetchable(&wanted).unwrap();
        assert_eq!(uid_validity, uid(42));
        assert_eq!(uids, [uid(9), uid(2)]);
        assert_eq!(fetchable(&[]), None);
    }
}
