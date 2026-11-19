//! How much of Gmail an account may use: its share of the per-user quota and how
//! many requests may be in flight.
//!
//! Gmail meters quota units per user per minute (6,000, checked 2026-11-19 at
//! <https://developers.google.com/workspace/gmail/api/reference/quota>) and lists
//! no concurrency or per-second limit, so the budget also slows itself down when
//! Gmail throttles (see [`hotkey_engine::budget`]).
use std::sync::Arc;

use hotkey_engine::budget::{BudgetConfig, Lane, RequestBudget};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, SemaphorePermit};

/// Gmail's documented per-user quota, in units per minute.
const UNITS_PER_MINUTE: u32 = 6_000;

/// The most one account spends at once. Over any minute it spends at most this plus
/// its share of a minute's refill, which stays under the quota even at 90%.
const BURST_UNITS: u32 = 300;

/// The share of the quota an account normally uses. The first mail downloads at a
/// higher share (see `SyncSettings`); the engine sets it through the provider.
pub(crate) const DEFAULT_SHARE_PERCENT: u8 = 80;

/// Requests in flight for one account. The background lanes use all but one, so a
/// request the person is waiting for always finds a free slot.
const ACCOUNT_REQUESTS: usize = 4;
const BACKGROUND_REQUESTS: usize = 3;

/// Requests in flight across every account in the process. Each one holds a
/// blocking thread, so this bounds the threads however many accounts are open.
const PROCESS_REQUESTS: usize = 16;
static PROCESS_IN_FLIGHT: Semaphore = Semaphore::const_new(PROCESS_REQUESTS);

/// One account's budget and in-flight limits, shared by all its lane handles.
pub(crate) struct Limits {
    pub(crate) budget: RequestBudget,
    account: Arc<Semaphore>,
    background: Arc<Semaphore>,
}

impl Limits {
    pub(crate) fn gmail() -> Self {
        Self::with_budget(
            RequestBudget::new(
                BudgetConfig::new(UNITS_PER_MINUTE, BURST_UNITS),
                DEFAULT_SHARE_PERCENT,
            ),
            ACCOUNT_REQUESTS,
            BACKGROUND_REQUESTS,
        )
    }

    /// No budget wait, for tests that are not about the budget.
    #[cfg(test)]
    pub(crate) fn unmetered() -> Self {
        Self::with_budget(
            RequestBudget::new(BudgetConfig::new(u32::MAX, u32::MAX / 4), 100),
            ACCOUNT_REQUESTS,
            BACKGROUND_REQUESTS,
        )
    }

    pub(crate) fn with_budget(budget: RequestBudget, account: usize, background: usize) -> Self {
        Self {
            budget,
            account: Arc::new(Semaphore::new(account)),
            background: Arc::new(Semaphore::new(background)),
        }
    }

    /// Waits for a place to send one request in `lane`. The background lanes take a
    /// background slot first, always in the same order, so no two requests can wait
    /// on each other's slots.
    ///
    /// The places are released when the returned value is dropped, which is when the
    /// blocking request ends even if the caller was cancelled.
    pub(crate) async fn slots(&self, lane: Lane) -> Option<Slots> {
        let background = if lane == Lane::Foreground {
            None
        } else {
            Some(Arc::clone(&self.background).acquire_owned().await.ok()?)
        };
        let account = Arc::clone(&self.account).acquire_owned().await.ok()?;
        let process = PROCESS_IN_FLIGHT.acquire().await.ok()?;
        Some(Slots {
            _background: background,
            _account: account,
            _process: process,
        })
    }
}

/// The in-flight places one request holds.
pub(crate) struct Slots {
    _background: Option<OwnedSemaphorePermit>,
    _account: OwnedSemaphorePermit,
    _process: SemaphorePermit<'static>,
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn background_work_always_leaves_a_slot_for_the_foreground() {
        let limits = Limits::unmetered();
        let mut held = Vec::new();
        for _ in 0..BACKGROUND_REQUESTS {
            held.push(limits.slots(Lane::Backfill).await.expect("slot"));
        }
        // A fourth background request waits...
        let blocked =
            tokio::time::timeout(Duration::from_millis(50), limits.slots(Lane::Incremental)).await;
        assert!(blocked.is_err(), "the background lanes are full");
        // ...but the person's request does not.
        let foreground =
            tokio::time::timeout(Duration::from_millis(50), limits.slots(Lane::Foreground)).await;
        assert!(matches!(foreground, Ok(Some(_))));
    }

    #[tokio::test]
    async fn slots_are_returned_when_the_request_ends() {
        let limits = Limits::unmetered();
        let slots = limits.slots(Lane::Backfill).await.expect("slot");
        assert_eq!(
            limits.background.available_permits(),
            BACKGROUND_REQUESTS - 1
        );
        drop(slots);
        assert_eq!(limits.background.available_permits(), BACKGROUND_REQUESTS);
        assert_eq!(limits.account.available_permits(), ACCOUNT_REQUESTS);
    }
}
