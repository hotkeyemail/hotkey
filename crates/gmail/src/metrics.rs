//! Bounded per-account counters. No identifiers, URLs, bodies or token text.
use hotkey_engine::budget::Lane;
use hotkey_engine::provider::RequestMetrics;
use std::sync::Mutex;
use std::time::Duration;

// The last bin includes the global 30s request timeout and decoding overhead.
const BOUNDS: [u32; 10] = [10, 25, 50, 100, 250, 500, 1000, 2500, 10000, u32::MAX];
#[derive(Default)]
struct Counters {
    snapshot: RequestMetrics,
    latency: [u32; 10],
}
#[derive(Default)]
pub(crate) struct Metrics(Mutex<Counters>);
impl Metrics {
    pub(crate) fn measure(&self, lane: Lane, units: u32) -> Measurement<'_> {
        Measurement {
            metrics: self,
            lane,
            units,
            started: std::time::Instant::now(),
            throttled: false,
        }
    }

    pub(crate) fn request(&self, lane: Lane, units: u32, elapsed: Duration, throttled: bool) {
        let mut counters = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let by_lane = &mut counters.snapshot.lanes[lane.index()];
        by_lane.requests = by_lane.requests.saturating_add(1);
        by_lane.quota_units = by_lane.quota_units.saturating_add(units);
        counters.snapshot.requests = counters.snapshot.requests.saturating_add(1);
        counters.snapshot.quota_units = counters.snapshot.quota_units.saturating_add(units);
        counters.snapshot.throttled = counters
            .snapshot
            .throttled
            .saturating_add(u32::from(throttled));
        let ms = millis(elapsed);
        let bin = BOUNDS
            .iter()
            .position(|bound| ms <= *bound)
            .unwrap_or(BOUNDS.len() - 1);
        counters.latency[bin] = counters.latency[bin].saturating_add(1);
    }
    pub(crate) fn backoff(&self, elapsed: Duration) {
        let mut counters = self.0.lock().unwrap_or_else(|error| error.into_inner());
        counters.snapshot.backoff_ms = counters.snapshot.backoff_ms.saturating_add(millis(elapsed));
    }
    pub(crate) fn snapshot(&self) -> RequestMetrics {
        let counters = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let mut snapshot = counters.snapshot;
        snapshot.latency_p50_ms = percentile(&counters.latency, 50);
        snapshot.latency_p95_ms = percentile(&counters.latency, 95);
        snapshot
    }
}
fn millis(elapsed: Duration) -> u32 {
    u32::try_from(elapsed.as_millis()).unwrap_or(u32::MAX)
}
fn percentile(bins: &[u32; 10], percent: u64) -> u32 {
    let count: u64 = bins.iter().map(|count| u64::from(*count)).sum();
    if count == 0 {
        return 0;
    }
    let target = (count * percent).div_ceil(100);
    let mut seen = 0_u64;
    for (count, bound) in bins.iter().zip(BOUNDS) {
        seen += u64::from(*count);
        if seen >= target {
            return bound;
        }
    }
    0
}

/// Estimates from Google's quota table (checked 2026-11-19):
/// https://developers.google.com/workspace/gmail/api/reference/quota
/// Metadata uses the base read cost. Never store the path.
pub(crate) fn quota_cost(path: &str, format: Option<&str>, verb: &str) -> u32 {
    if path.ends_with("/send") || path == "/watch" {
        100
    } else if path == "/stop" || path.ends_with("/batchModify") {
        50
    } else if path.ends_with("/trash") {
        20
    } else if path.ends_with("/modify") || path.ends_with("/untrash") {
        5
    } else if path == "/history" {
        2
    } else if path.starts_with("/labels") {
        if verb == "get" { 1 } else { 5 }
    } else if path.starts_with("/drafts") {
        match verb {
            "put" => 15,
            "post" | "delete" => 10,
            "get" if path == "/drafts" => 5,
            _ => {
                if matches!(format, Some("raw" | "full" | "html")) {
                    60
                } else {
                    20
                }
            }
        }
    } else if path == "/threads" {
        10
    } else if path.starts_with("/threads/") {
        if format == Some("full") { 120 } else { 40 }
    } else if path == "/messages" || path.contains("/attachments/") {
        // Listing, and `messages.attachments.get`, cost 5 units each.
        5
    } else if path.starts_with("/messages/") {
        if matches!(format, Some("raw" | "full" | "html")) {
            60
        } else {
            20
        }
    } else {
        1
    }
}
/// The blocking call owns this guard, so cancellation still accounts for the
/// completed request, including response download and JSON decoding.
pub(crate) struct Measurement<'a> {
    metrics: &'a Metrics,
    lane: Lane,
    units: u32,
    started: std::time::Instant,
    pub(crate) throttled: bool,
}
impl Drop for Measurement<'_> {
    fn drop(&mut self) {
        self.metrics.request(
            self.lane,
            self.units,
            self.started.elapsed(),
            self.throttled,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quota_estimates_distinguish_draft_reads_and_trash_from_cheaper_methods() {
        for (path, format, verb, expected) in [
            ("/drafts", None, "get", 5),
            ("/drafts/aa", Some("raw"), "get", 60),
            ("/drafts/aa", Some("metadata"), "get", 20),
            ("/messages/aa/trash", None, "post", 20),
            ("/messages/aa/untrash", None, "post", 5),
            ("/messages/aa", Some("metadata"), "get", 20),
            ("/labels/INBOX", None, "get", 1),
            ("/watch", None, "post", 100),
            ("/stop", None, "post", 50),
            ("/messages/aa/attachments/x", None, "get", 5),
        ] {
            assert_eq!(quota_cost(path, format, verb), expected);
        }
    }
    #[test]
    fn histogram_is_bounded_and_accounts_are_independent() {
        let first = Metrics::default();
        let second = Metrics::default();
        first.request(Lane::Backfill, 60, Duration::from_millis(80), true);
        first.backoff(Duration::from_millis(7));
        let snapshot = first.snapshot();
        assert_eq!(
            (
                snapshot.requests,
                snapshot.quota_units,
                snapshot.throttled,
                snapshot.backoff_ms
            ),
            (1, 60, 1, 7)
        );
        assert_eq!(snapshot.latency_p95_ms, 100);
        assert_eq!(snapshot.lanes[Lane::Backfill.index()].requests, 1);
        assert_eq!(snapshot.lanes[Lane::Backfill.index()].quota_units, 60);
        assert_eq!(snapshot.lanes[Lane::Foreground.index()].requests, 0);
        assert_eq!(second.snapshot().requests, 0);
    }
}
