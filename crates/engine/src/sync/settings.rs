//! How much a synchronization worker fetches and how often it checks.
use std::time::Duration;

/// How much to fetch and how often. Every value is a setting, not a constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncSettings {
    /// Priority conversations imported per scope before the first pass ends.
    /// Providers without a priority view count individual messages instead.
    pub recent_messages: u32,
    /// Maximum newest Inbox messages listed with headers before body backfill.
    pub first_batch_messages: u32,
    /// How many of the newest messages download their bodies before older history.
    pub prioritized_bodies: u32,
    /// The recent cross-mailbox window for providers that cannot list the Inbox
    /// alone, fixed when the initial scan starts.
    pub recent_window: Duration,
    /// Messages per provider request.
    pub page_size: u32,
    /// Steps of backfill an explicit pass runs. Zero pauses downloads.
    pub backfill_pages_per_pass: u32,
    /// Downloads in flight at once for one account. Providers that meter requests
    /// keep a place free for the person's own requests, so this is best no more
    /// than one below their per-account limit.
    pub fetch_concurrency: u32,
    /// The share of the provider's request allowance used in steady state, 1 to 100.
    pub budget_percent: u8,
    /// The share used while the first mail downloads, when the person is waiting.
    pub first_run_budget_percent: u8,
    /// The wait between passes.
    pub poll_interval: Duration,
    /// The wait between passes while a healthy notification channel delivers hints.
    /// Providers may drop hints, so this safety poll never stops.
    pub safety_poll_interval: Duration,
    /// The longest wait after repeated temporary failures.
    pub max_backoff: Duration,
    /// How often a message with an unknown send outcome is looked for again in
    /// sent mail. A provider's search can lag a message it has just accepted.
    pub uncertain_recheck_interval: Duration,
    /// How long a draft is left alone before its edits are pushed to the provider.
    pub draft_push_delay: Duration,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            recent_messages: 20,
            first_batch_messages: 1_000,
            prioritized_bodies: 500,
            recent_window: Duration::from_secs(30 * 24 * 60 * 60),
            page_size: 100,
            backfill_pages_per_pass: 1,
            fetch_concurrency: 3,
            budget_percent: 80,
            first_run_budget_percent: 90,
            poll_interval: Duration::from_secs(60),
            safety_poll_interval: Duration::from_secs(10 * 60),
            max_backoff: Duration::from_secs(5 * 60),
            uncertain_recheck_interval: Duration::from_secs(60),
            draft_push_delay: Duration::from_secs(5),
        }
    }
}
