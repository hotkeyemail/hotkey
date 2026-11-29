//! Anonymous aggregate metrics.
//!
//! Every dimension is a closed enum or a fixed bucket, so a domain, address or
//! header value cannot be recorded even by mistake. There are no per-domain or
//! per-client series and no per-request timestamps. History is a ring of 5-minute
//! buckets held in memory and reset on restart.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use serde::Serialize;

use crate::build_info::{BUILD, BuildInfo};

/// Seconds covered by one history bucket.
pub const BUCKET_SECONDS: u64 = 300;
/// Buckets kept: seven days.
pub const BUCKETS: usize = 7 * 24 * 3600 / 300;

macro_rules! closed_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $label:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub enum $name { $(#[doc = $label] $variant),+ }

        impl $name {
            /// Every variant, in index order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            /// The stable label used in the metrics output.
            #[must_use]
            pub const fn label(self) -> &'static str {
                match self { $(Self::$variant => $label),+ }
            }
            const fn index(self) -> usize { self as usize }
        }
    };
}

closed_enum! {
    /// How a request ended.
    Outcome {
        Hit => "hit",
        Miss => "miss",
        Invalid => "invalid",
        BlockedClient => "blocked_client",
        RateLimited => "rate_limited",
        UpstreamFailure => "upstream_failure",
    }
}

closed_enum! {
    /// Where an icon came from.
    Source {
        Bimi => "bimi",
        Site => "site",
        None => "none",
    }
}

closed_enum! {
    /// Why a lookup produced no icon.
    Failure {
        Dns => "dns",
        Upstream => "upstream",
        Blocked => "blocked_address",
        Decode => "decode",
        BelowFloor => "below_floor",
        Overload => "overload",
        Deadline => "deadline",
    }
}

closed_enum! {
    /// What the answer cache did for a request.
    CacheResult {
        Hit => "hit",
        Stale => "stale",
        Miss => "miss",
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Counter {
    Requests,
    Sources,
    CacheLookups,
    Failures,
    ClientRequests,
}

#[must_use]
pub fn latency_bounds_seconds() -> Vec<f64> {
    LATENCY_BOUNDS_MS
        .iter()
        .map(|bound| Duration::from_millis(*bound).as_secs_f64())
        .collect()
}

fn labelled(
    labels: impl IntoIterator<Item = &'static str>,
    counts: &[u64],
) -> Vec<(&'static str, u64)> {
    labels.into_iter().zip(counts.iter().copied()).collect()
}

type LatencyObserver = Box<dyn Fn(Duration) + Send + Sync>;

/// Columns in a history row: outcomes, cache results, sources, failures, latency, clients.
const FIELD_COUNT: usize = 6 + 3 + 3 + 7 + 9 + 17;

/// Upper bounds of the latency histogram, in milliseconds; the last bucket is open.
const LATENCY_BOUNDS_MS: [u64; 8] = [10, 50, 100, 250, 500, 1_000, 2_500, 5_000];
const LATENCY_LABELS: [&str; 9] = [
    "<=10ms", "<=50ms", "<=100ms", "<=250ms", "<=500ms", "<=1s", "<=2.5s", "<=5s", ">5s",
];
/// Client major versions 0..=15 get their own count; higher ones share "other".
const CLIENT_LABELS: [&str; 17] = [
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "other",
];

#[derive(Clone, Copy)]
struct Counters {
    outcomes: [u64; 6],
    sources: [u64; 3],
    failures: [u64; 7],
    cache: [u64; 3],
    latency: [u64; 9],
    clients: [u64; 17],
}

impl Counters {
    const ZERO: Self = Self {
        outcomes: [0; 6],
        sources: [0; 3],
        failures: [0; 7],
        cache: [0; 3],
        latency: [0; 9],
        clients: [0; 17],
    };
}

/// What to count for one finished request.
#[derive(Clone, Copy, Debug)]
pub struct RequestRecord {
    /// How the request ended.
    pub outcome: Outcome,
    /// The icon's source, or [`Source::None`].
    pub source: Source,
    /// The cache result, when the cache was consulted.
    pub cache: Option<CacheResult>,
    /// Time from receipt to response.
    pub latency: Duration,
    /// The client's major version, when it identified itself.
    pub client_major: Option<u32>,
}

struct State {
    totals: Counters,
    ring: Vec<Counters>,
    newest: Option<u64>,
}

/// Thread-safe aggregate counters. Locks are short and never held across an await.
pub struct Metrics {
    state: Mutex<State>,
    latency_observer: OnceLock<LatencyObserver>,
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new()
    }
}

fn latency_index(latency: Duration) -> usize {
    let millis = u64::try_from(latency.as_millis()).unwrap_or(u64::MAX);
    LATENCY_BOUNDS_MS
        .iter()
        .position(|bound| millis <= *bound)
        .unwrap_or(LATENCY_BOUNDS_MS.len())
}

fn client_index(major: Option<u32>) -> Option<usize> {
    major.map(|value| usize::try_from(value).map_or(16, |index| index.min(16)))
}

impl Metrics {
    /// Empty counters.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                totals: Counters::ZERO,
                ring: vec![Counters::ZERO; BUCKETS],
                newest: None,
            }),
            latency_observer: OnceLock::new(),
        }
    }

    pub fn observe_latency(&self, observer: impl Fn(Duration) + Send + Sync + 'static) {
        let _ = self.latency_observer.set(Box::new(observer));
    }

    #[must_use]
    pub fn counter_totals(&self, counter: Counter) -> Vec<(&'static str, u64)> {
        let totals = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .totals;
        match counter {
            Counter::Requests => labelled(Outcome::ALL.iter().map(|v| v.label()), &totals.outcomes),
            Counter::Sources => labelled(Source::ALL.iter().map(|v| v.label()), &totals.sources),
            Counter::CacheLookups => {
                labelled(CacheResult::ALL.iter().map(|v| v.label()), &totals.cache)
            }
            Counter::Failures => labelled(Failure::ALL.iter().map(|v| v.label()), &totals.failures),
            Counter::ClientRequests => labelled(CLIENT_LABELS, &totals.clients),
        }
    }

    fn with_bucket(&self, now: Duration, update: impl Fn(&mut Counters)) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let index = now.as_secs() / BUCKET_SECONDS;
        let bucket_count = BUCKETS as u64;
        match state.newest {
            Some(newest) if index > newest => {
                let first_new = newest + 1;
                let clear_from = first_new.max(index.saturating_sub(bucket_count - 1));
                for stale in clear_from..=index {
                    let slot = usize::try_from(stale % bucket_count).unwrap_or(0);
                    state.ring[slot] = Counters::ZERO;
                }
                state.newest = Some(index);
            }
            None => {
                state.newest = Some(index);
            }
            Some(_) => {}
        }
        let slot = usize::try_from(index % bucket_count).unwrap_or(0);
        update(&mut state.ring[slot]);
        update(&mut state.totals);
    }

    /// Counts a finished request.
    pub fn record_request(&self, now: Duration, record: RequestRecord) {
        if let Some(observer) = self.latency_observer.get() {
            observer(record.latency);
        }
        self.with_bucket(now, |counters| {
            counters.outcomes[record.outcome.index()] += 1;
            counters.sources[record.source.index()] += 1;
            if let Some(cache) = record.cache {
                counters.cache[cache.index()] += 1;
            }
            counters.latency[latency_index(record.latency)] += 1;
            if let Some(index) = client_index(record.client_major) {
                counters.clients[index] += 1;
            }
        });
    }

    /// Counts a lookup that ended without an icon, by category.
    pub fn record_failure(&self, now: Duration, failure: Failure) {
        self.with_bucket(now, |counters| counters.failures[failure.index()] += 1);
    }

    /// A serializable view of the totals and the most recent `max_buckets` buckets
    /// of history (at most [`BUCKETS`]).
    pub fn snapshot(&self, now: Duration, gauges: Gauges, max_buckets: usize) -> Snapshot {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted = max_buckets.clamp(1, BUCKETS) as u64;
        let rows = match state.newest {
            None => Vec::new(),
            Some(recorded) => {
                let newest = now.as_secs() / BUCKET_SECONDS;
                let bucket_count = BUCKETS as u64;
                let oldest = newest.saturating_sub(wanted - 1);
                (oldest..=newest)
                    .map(|index| {
                        let counters = if index <= recorded && recorded - index < bucket_count {
                            &state.ring[usize::try_from(index % bucket_count).unwrap_or(0)]
                        } else {
                            &Counters::ZERO
                        };
                        let mut row = Vec::with_capacity(FIELD_COUNT);
                        row.extend_from_slice(&counters.outcomes);
                        row.extend_from_slice(&counters.cache);
                        row.extend_from_slice(&counters.sources);
                        row.extend_from_slice(&counters.failures);
                        row.extend_from_slice(&counters.latency);
                        row.extend_from_slice(&counters.clients);
                        row
                    })
                    .collect()
            }
        };
        let fields = Outcome::ALL
            .iter()
            .map(|value| format!("outcome:{}", value.label()))
            .chain(
                CacheResult::ALL
                    .iter()
                    .map(|value| format!("cache:{}", value.label())),
            )
            .chain(
                Source::ALL
                    .iter()
                    .map(|value| format!("source:{}", value.label())),
            )
            .chain(
                Failure::ALL
                    .iter()
                    .map(|value| format!("failure:{}", value.label())),
            )
            .chain(
                LATENCY_LABELS
                    .iter()
                    .map(|label| format!("latency:{label}")),
            )
            .chain(CLIENT_LABELS.iter().map(|label| format!("client:{label}")))
            .collect();
        Snapshot {
            schema: 2,
            build: BUILD,
            bucket_seconds: BUCKET_SECONDS,
            uptime_seconds: now.as_secs(),
            seconds_into_newest_bucket: now.as_secs() % BUCKET_SECONDS,
            gauges,
            totals: Totals::from(&state.totals),
            series: Series { fields, rows },
        }
    }
}

/// Point-in-time sizes read from the cache and limiters.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct Gauges {
    /// Entries in the answer cache.
    pub cache_entries: usize,
    /// Bytes of icons in the answer cache.
    pub cache_bytes: usize,
    /// Lookups running upstream right now.
    pub lookups_in_flight: usize,
    /// Clients the rate limiter is tracking.
    pub clients_tracked: usize,
}

/// The JSON the ops listener serves.
#[derive(Debug, Serialize)]
pub struct Snapshot {
    schema: u32,
    build: BuildInfo,
    bucket_seconds: u64,
    uptime_seconds: u64,
    seconds_into_newest_bucket: u64,
    gauges: Gauges,
    totals: Totals,
    series: Series,
}

#[derive(Debug, Serialize)]
struct Series {
    /// Column names of each row, oldest bucket first.
    fields: Vec<String>,
    rows: Vec<Vec<u64>>,
}

#[derive(Debug, Serialize)]
struct Totals {
    outcomes: BTreeMap<&'static str, u64>,
    sources: BTreeMap<&'static str, u64>,
    failures: BTreeMap<&'static str, u64>,
    cache: BTreeMap<&'static str, u64>,
    latency: Vec<(&'static str, u64)>,
    clients: BTreeMap<&'static str, u64>,
}

fn named<T: Copy>(
    labels: impl Iterator<Item = (T, &'static str)>,
    counts: &[u64],
    index: impl Fn(T) -> usize,
) -> BTreeMap<&'static str, u64> {
    labels
        .map(|(value, label)| (label, counts[index(value)]))
        .collect()
}

impl From<&Counters> for Totals {
    fn from(counters: &Counters) -> Self {
        Self {
            outcomes: named(
                Outcome::ALL.iter().map(|v| (*v, v.label())),
                &counters.outcomes,
                Outcome::index,
            ),
            sources: named(
                Source::ALL.iter().map(|v| (*v, v.label())),
                &counters.sources,
                Source::index,
            ),
            failures: named(
                Failure::ALL.iter().map(|v| (*v, v.label())),
                &counters.failures,
                Failure::index,
            ),
            cache: named(
                CacheResult::ALL.iter().map(|v| (*v, v.label())),
                &counters.cache,
                CacheResult::index,
            ),
            latency: LATENCY_LABELS
                .iter()
                .copied()
                .zip(counters.latency)
                .collect(),
            clients: CLIENT_LABELS
                .iter()
                .copied()
                .zip(counters.clients)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        BUCKETS, CacheResult, Failure, Gauges, Metrics, Outcome, RequestRecord, Source,
        latency_index,
    };

    fn record(outcome: Outcome) -> RequestRecord {
        RequestRecord {
            outcome,
            source: Source::None,
            cache: Some(CacheResult::Miss),
            latency: Duration::from_millis(30),
            client_major: Some(1),
        }
    }

    fn json(metrics: &Metrics, now: Duration) -> serde_json::Value {
        serde_json::to_value(metrics.snapshot(now, Gauges::default(), BUCKETS))
            .expect("snapshot serializes")
    }

    #[test]
    fn counts_requests_in_totals_and_the_current_bucket() {
        let metrics = Metrics::new();
        let now = Duration::from_secs(10);
        metrics.record_request(now, record(Outcome::Hit));
        metrics.record_request(now, record(Outcome::Hit));
        metrics.record_request(now, record(Outcome::Miss));
        metrics.record_failure(now, Failure::Decode);
        let view = json(&metrics, now);
        assert_eq!(view["totals"]["outcomes"]["hit"], 2);
        assert_eq!(view["totals"]["outcomes"]["miss"], 1);
        assert_eq!(view["totals"]["failures"]["decode"], 1);
        assert_eq!(view["totals"]["clients"]["1"], 3);
        assert_eq!(view["totals"]["latency"][2][1], 0);
        assert_eq!(view["totals"]["latency"][1][1], 3);
        let rows = view["series"]["rows"].as_array().expect("rows");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0], 2, "first column is outcome:hit");
    }

    #[test]
    fn new_buckets_start_empty_and_gaps_are_zero_filled() {
        let metrics = Metrics::new();
        metrics.record_request(Duration::from_secs(10), record(Outcome::Hit));
        metrics.record_request(Duration::from_secs(10 + 3 * 300), record(Outcome::Hit));
        let view = json(&metrics, Duration::from_secs(10 + 3 * 300));
        let rows: Vec<u64> = view["series"]["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .map(|row| row[0].as_u64().expect("count"))
            .collect();
        assert_eq!(rows, vec![1, 0, 0, 1]);
    }

    #[test]
    fn history_wraps_after_seven_days_but_totals_keep_counting() {
        let metrics = Metrics::new();
        metrics.record_request(Duration::from_secs(0), record(Outcome::Hit));
        let later = Duration::from_secs(300 * (BUCKETS as u64 + 5));
        metrics.record_request(later, record(Outcome::Miss));
        let view = json(&metrics, later);
        assert_eq!(
            view["series"]["rows"].as_array().expect("rows").len(),
            BUCKETS
        );
        let hits: u64 = view["series"]["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .map(|row| row[0].as_u64().expect("count"))
            .sum();
        assert_eq!(hits, 0, "the old bucket fell out of the window");
        assert_eq!(view["totals"]["outcomes"]["hit"], 1);
        assert_eq!(view["totals"]["outcomes"]["miss"], 1);
    }

    #[test]
    fn client_versions_above_the_tracked_range_share_other() {
        let metrics = Metrics::new();
        let mut high = record(Outcome::Hit);
        high.client_major = Some(4_000_000_000);
        metrics.record_request(Duration::ZERO, high);
        let mut unknown = record(Outcome::Hit);
        unknown.client_major = None;
        metrics.record_request(Duration::ZERO, unknown);
        let view = json(&metrics, Duration::ZERO);
        assert_eq!(view["totals"]["clients"]["other"], 1);
        let total: u64 = view["totals"]["clients"]
            .as_object()
            .expect("clients")
            .values()
            .map(|v| v.as_u64().expect("n"))
            .sum();
        assert_eq!(
            total, 1,
            "a request without a version is not attributed to any"
        );
    }

    #[test]
    fn a_window_returns_only_the_newest_buckets_with_every_column() {
        let metrics = Metrics::new();
        for step in 0..10_u64 {
            metrics.record_request(Duration::from_secs(step * 300), record(Outcome::Hit));
        }
        metrics.record_failure(Duration::from_secs(9 * 300), Failure::Dns);
        let now = Duration::from_secs(9 * 300);
        let view = serde_json::to_value(metrics.snapshot(now, Gauges::default(), 3)).expect("json");
        let rows = view["series"]["rows"].as_array().expect("rows");
        assert_eq!(rows.len(), 3);
        let fields = view["series"]["fields"].as_array().expect("fields");
        assert!(
            rows.iter()
                .all(|row| row.as_array().map(Vec::len) == Some(fields.len()))
        );
        let column = |name: &str| {
            fields
                .iter()
                .position(|field| field == name)
                .expect("known column")
        };
        assert_eq!(rows[2][column("failure:dns")], 1);
        assert_eq!(rows[2][column("client:1")], 1);
        assert_eq!(rows[2][column("latency:<=50ms")], 1);
        let zero = serde_json::to_value(metrics.snapshot(now, Gauges::default(), 0)).expect("json");
        assert_eq!(
            zero["series"]["rows"].as_array().map(Vec::len),
            Some(1),
            "a window is at least one bucket"
        );
    }

    #[test]
    fn latency_falls_into_fixed_buckets() {
        assert_eq!(latency_index(Duration::from_millis(0)), 0);
        assert_eq!(latency_index(Duration::from_millis(10)), 0);
        assert_eq!(latency_index(Duration::from_millis(11)), 1);
        assert_eq!(latency_index(Duration::from_millis(5_000)), 7);
        assert_eq!(latency_index(Duration::from_millis(5_001)), 8);
    }

    #[test]
    fn the_output_only_uses_the_closed_label_set() {
        let metrics = Metrics::new();
        metrics.record_request(Duration::ZERO, record(Outcome::Hit));
        let view = json(&metrics, Duration::ZERO).to_string();
        for forbidden in ["example", "http", "@", ".com"] {
            assert!(
                !view.contains(forbidden),
                "unexpected text {forbidden:?} in {view}"
            );
        }
    }
    #[test]
    fn idle_snapshots_end_at_now_without_reusing_expired_slots() {
        let metrics = Metrics::new();
        metrics.record_request(Duration::from_secs(10), record(Outcome::Hit));
        for seconds in [901, (BUCKETS as u64 + 1) * super::BUCKET_SECONDS] {
            let snapshot = metrics.snapshot(Duration::from_secs(seconds), Gauges::default(), 1);
            assert!(
                snapshot
                    .series
                    .rows
                    .iter()
                    .flatten()
                    .all(|count| *count == 0)
            );
            let view = serde_json::to_value(snapshot).expect("json");
            assert_eq!(view["totals"]["outcomes"]["hit"], 1);
        }
    }
}
