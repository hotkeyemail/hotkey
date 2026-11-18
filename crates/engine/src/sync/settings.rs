//! How much a synchronization worker fetches and how often it checks.
use std::time::Duration;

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
