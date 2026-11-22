//! Bounds the alerts whose clicks the OS is waiting on. On macOS and Windows the plugin
//! keeps one blocked thread for each shown alert until it is acted on, dismissed or
//! removed, and none of those but a click is visible to Hotkey. An alert that is never
//! handled therefore keeps its thread, so a launch may track only a fixed number.
use std::sync::atomic::{AtomicU32, Ordering};

/// Alerts one launch may have waiting. At the one-a-minute limit this is over an hour of
/// mail nobody clicks, and a click gives its slot back.
const MAX_TRACKED_ALERTS: u32 = 64;

pub struct WaiterBudget {
    /// `None` where alerts do not cost a thread each (the Linux session bus is shared).
    limit: Option<u32>,
    outstanding: AtomicU32,
}

impl WaiterBudget {
    pub fn native() -> Self {
        Self::new(cfg!(any(target_os = "macos", windows)).then_some(MAX_TRACKED_ALERTS))
    }

    fn new(limit: Option<u32>) -> Self {
        Self {
            limit,
            outstanding: AtomicU32::new(0),
        }
    }

    /// Claims a slot for an alert about to be shown. False when none is left.
    pub fn try_reserve(&self) -> bool {
        let Some(limit) = self.limit else {
            return true;
        };
        self.outstanding
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |held| {
                (held < limit).then_some(held + 1)
            })
            .is_ok()
    }

    /// Gives a slot back: the alert was clicked or could not be shown.
    pub fn release(&self) {
        if self.limit.is_some() {
            let _ = self
                .outstanding
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |held| {
                    held.checked_sub(1)
                });
        }
    }

    pub fn exhausted(&self) -> bool {
        self.limit
            .is_some_and(|limit| self.outstanding.load(Ordering::Relaxed) >= limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_tracks_only_the_limit_and_a_release_frees_one_slot() {
        let budget = WaiterBudget::new(Some(2));
        assert!(budget.try_reserve());
        assert!(budget.try_reserve());
        assert!(budget.exhausted());
        assert!(!budget.try_reserve());
        budget.release();
        assert!(!budget.exhausted());
        assert!(budget.try_reserve());
    }

    #[test]
    fn releasing_more_than_was_reserved_never_goes_below_empty() {
        let budget = WaiterBudget::new(Some(1));
        budget.release();
        assert!(budget.try_reserve());
        assert!(!budget.try_reserve());
    }

    #[test]
    fn platforms_without_a_thread_per_alert_are_not_limited() {
        let budget = WaiterBudget::new(None);
        for _ in 0..1000 {
            assert!(budget.try_reserve());
        }
        assert!(!budget.exhausted());
    }
}
