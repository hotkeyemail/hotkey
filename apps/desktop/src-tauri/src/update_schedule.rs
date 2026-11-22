//! Wall-clock scheduling keeps overdue checks eligible after system sleep.
use std::time::{Duration, SystemTime};
const DAY: Duration = Duration::from_secs(86_400);
pub struct Schedule {
    next: SystemTime,
    launched: bool,
    failures: u32,
}
impl Schedule {
    pub fn new(now: SystemTime) -> Self {
        Self {
            next: now + Duration::from_secs(10),
            launched: false,
            failures: 0,
        }
    }
    pub fn due(&self, now: SystemTime, automatic: bool) -> bool {
        (!self.launched || automatic) && now >= self.next
    }
    pub fn completed(&mut self, now: SystemTime, success: bool) {
        self.launched = true;
        self.failures = if success {
            0
        } else {
            self.failures.saturating_add(1)
        };
        self.next = now
            + if success {
                DAY
            } else {
                retry_delay(self.failures)
            };
    }
}
fn retry_delay(failures: u32) -> Duration {
    Duration::from_secs((60u64.saturating_mul(1u64 << failures.min(6))).min(3600))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launch_is_delayed_even_with_downloads_off_then_only_explicit_checks_run() {
        let now = SystemTime::UNIX_EPOCH;
        let mut schedule = Schedule::new(now);
        assert!(!schedule.due(now, false));
        assert!(schedule.due(now + Duration::from_secs(10), false));
        schedule.completed(now + Duration::from_secs(10), true);
        assert!(!schedule.due(now + DAY * 5, false));
        assert!(schedule.due(now + DAY * 5, true), "overdue on wake");
    }
    #[test]
    fn transient_failure_retries_then_recovery_restores_daily_interval() {
        let now = SystemTime::UNIX_EPOCH;
        let mut schedule = Schedule::new(now);
        schedule.completed(now, false);
        assert!(!schedule.due(now + Duration::from_secs(119), true));
        assert!(schedule.due(now + Duration::from_secs(120), true));
        schedule.completed(now + Duration::from_secs(120), true);
        assert!(!schedule.due(now + DAY, true));
        assert!(schedule.due(now + DAY + Duration::from_secs(120), true));
        assert_eq!(retry_delay(u32::MAX), Duration::from_secs(3600));
    }
}
