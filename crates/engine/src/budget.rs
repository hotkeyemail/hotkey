//! How much of a provider's request allowance an account may spend, and in what
//! order its kinds of work get it.
//!
//! A provider meters requests (Gmail: quota units per user per minute). An adapter
//! owns one [`RequestBudget`] per account, charges it what each request costs in
//! the provider's own units, and the engine tags the work with a [`Lane`]. The
//! mechanism is provider-neutral; the cost table is not, so it stays in the adapter.
//!
//! The budget is a token bucket with three properties:
//!
//! - **Lanes.** Foreground work (a send, an archive being pushed, a body the person
//!   opened) never waits for tokens beyond a burst of debt. Incremental work
//!   (checking for new mail) takes tokens when it has them. Backfill takes tokens
//!   only while a reserve is left over, so queued user work always finds some.
//! - **Adaptive rate.** A throttling answer halves the refill rate (never below a
//!   tenth), pauses the non-foreground lanes for the provider's `Retry-After` or a
//!   growing default, and the rate climbs back one step per quiet interval. That
//!   covers what the provider's documentation leaves unsaid: per-second limits,
//!   concurrency and a quota shared with other installations.
//! - **No hidden state across waits.** [`RequestBudget::acquire`] holds nothing
//!   while it sleeps, so a cancelled caller leaks nothing.
use std::sync::Mutex;
use std::time::Duration;

use tokio::time::Instant;

/// What kind of work a request belongs to. It decides who waits for the budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lane {
    /// Work the person is waiting for: pushing their changes, sending, drafts and
    /// bodies they asked to read.
    Foreground,
    /// Keeping up with the provider: change checks, counts and importing what
    /// changed.
    Incremental,
    /// Downloading history. Lowest priority and always interruptible.
    Backfill,
}

impl Lane {
    /// Every lane, for per-lane bookkeeping.
    pub const ALL: [Self; 3] = [Self::Foreground, Self::Incremental, Self::Backfill];

    /// A stable position for indexing per-lane arrays.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Foreground => 0,
            Self::Incremental => 1,
            Self::Backfill => 2,
        }
    }
}

/// The provider's allowance for one account, in the provider's own units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetConfig {
    /// Units the provider grants per minute for this account.
    pub units_per_minute: u32,
    /// The most that may be spent at once. Over any minute the account can spend
    /// at most this plus one minute of refill.
    pub burst: u32,
    /// Units the backfill lane leaves for the other lanes.
    pub reserve: u32,
}

impl BudgetConfig {
    /// A budget with the reserve at a quarter of the burst.
    ///
    /// A zero rate or burst is raised to one, so the budget can always make progress.
    #[must_use]
    pub fn new(units_per_minute: u32, burst: u32) -> Self {
        let burst = burst.max(1);
        Self {
            units_per_minute: units_per_minute.max(1),
            burst,
            reserve: burst / 4,
        }
    }
}

/// A point-in-time view for diagnostics and tests. Carries no provider data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BudgetSnapshot {
    /// Units available now; negative while foreground work is borrowing.
    pub available: i64,
    /// The current refill rate, after the share and any slowdown.
    pub units_per_minute: u32,
    /// Whether the non-foreground lanes are paused after a throttling answer.
    pub paused: bool,
    /// Throttling answers seen since the budget was created.
    pub throttles: u32,
    /// Time requests spent waiting for the budget since it was created.
    pub waited: Duration,
    /// The same wait split by lane, indexed by [`Lane::index`].
    pub waited_by_lane: [Duration; 3],
}

/// The slowest the rate may fall, as a share of the normal rate.
const MIN_FACTOR: f64 = 0.1;
/// What a throttling answer does to the rate.
const THROTTLE_FACTOR: f64 = 0.5;
/// How much of the normal rate returns after each quiet interval.
const RECOVERY_STEP: f64 = 0.1;
/// How long without a throttling answer before the rate climbs a step.
const RECOVERY_INTERVAL: Duration = Duration::from_secs(20);
/// How long the lanes pause after a throttling answer that names no delay. It
/// doubles while throttling continues.
const DEFAULT_PAUSE: Duration = Duration::from_secs(5);
/// The longest pause, whatever the provider asks for.
const MAX_PAUSE: Duration = Duration::from_secs(120);
/// No wait is shorter than this, so a sleeping caller never spins.
const MIN_WAIT: Duration = Duration::from_millis(1);

struct State {
    tokens: f64,
    updated: Instant,
    /// The share of the provider's allowance in use, 1 to 100.
    share_percent: u8,
    /// The adaptive slowdown, from `MIN_FACTOR` to 1.
    factor: f64,
    paused_until: Option<Instant>,
    last_throttle: Option<Instant>,
    last_recovery: Instant,
    consecutive_throttles: u32,
    throttles: u32,
    waited: [Duration; 3],
}

/// One account's request budget. Share it behind an `Arc`.
pub struct RequestBudget {
    config: BudgetConfig,
    state: Mutex<State>,
}

impl RequestBudget {
    /// A budget that starts full and uses `share_percent` of the allowance.
    #[must_use]
    pub fn new(config: BudgetConfig, share_percent: u8) -> Self {
        let now = Instant::now();
        Self {
            config,
            state: Mutex::new(State {
                tokens: f64::from(config.burst),
                updated: now,
                share_percent: share_percent.clamp(1, 100),
                factor: 1.0,
                paused_until: None,
                last_throttle: None,
                last_recovery: now,
                consecutive_throttles: 0,
                throttles: 0,
                waited: [Duration::ZERO; 3],
            }),
        }
    }

    /// Changes the share of the allowance in use, taking effect now. Clamped to
    /// 1 to 100.
    pub fn set_share(&self, percent: u8) {
        let now = Instant::now();
        let mut state = self.lock();
        state.advance(now, self.config);
        state.share_percent = percent.clamp(1, 100);
    }

    /// Waits until `units` may be spent in `lane`, then spends them.
    ///
    /// Cancelling the returned future spends nothing.
    pub async fn acquire(&self, lane: Lane, units: u32) {
        let started = Instant::now();
        loop {
            match self.try_take(Instant::now(), lane, units) {
                Ok(()) => break,
                Err(wait) => tokio::time::sleep(wait).await,
            }
        }
        let waited = started.elapsed();
        if !waited.is_zero() {
            let mut state = self.lock();
            let slot = &mut state.waited[lane.index()];
            *slot = slot.saturating_add(waited);
        }
    }

    /// Records that the provider throttled a request. `retry_after` is the delay it
    /// asked for, if any.
    pub fn report_throttled(&self, retry_after: Option<Duration>) {
        self.throttled_at(Instant::now(), retry_after);
    }

    /// A snapshot for diagnostics.
    #[must_use]
    pub fn snapshot(&self) -> BudgetSnapshot {
        let now = Instant::now();
        let mut state = self.lock();
        state.advance(now, self.config);
        BudgetSnapshot {
            available: float_to_units(state.tokens),
            units_per_minute: float_to_units_u32(state.rate_per_minute(self.config)),
            paused: state.paused_until.is_some_and(|until| until > now),
            throttles: state.throttles,
            waited: state.waited.iter().sum(),
            waited_by_lane: state.waited,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        // The state is plain numbers, so a panic elsewhere cannot leave it
        // inconsistent in a way that matters more than refusing to run.
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Spends `units` in `lane` now, or says how long to wait before asking again.
    fn try_take(&self, now: Instant, lane: Lane, units: u32) -> Result<(), Duration> {
        let mut state = self.lock();
        state.advance(now, self.config);
        let cost = f64::from(units);
        let capacity = f64::from(self.config.burst);
        let per_second = state.rate_per_minute(self.config) / 60.0;
        match lane {
            Lane::Foreground => {
                // Borrow, within two bursts of debt, so a flood of user actions
                // still slows down instead of exhausting the provider.
                let debt = cost - state.tokens;
                if debt > 2.0 * capacity {
                    return Err(wait_for(debt - 2.0 * capacity, per_second));
                }
            }
            Lane::Incremental | Lane::Backfill => {
                if let Some(until) = state.paused_until
                    && until > now
                {
                    return Err((until - now).max(MIN_WAIT));
                }
                let reserve = if lane == Lane::Backfill {
                    f64::from(self.config.reserve)
                } else {
                    0.0
                };
                // A request dearer than the burst still gets through once the
                // bucket is full, rather than waiting forever.
                let needed = (cost + reserve).min(capacity);
                if state.tokens < needed {
                    return Err(wait_for(needed - state.tokens, per_second));
                }
            }
        }
        state.tokens -= cost;
        Ok(())
    }

    fn throttled_at(&self, now: Instant, retry_after: Option<Duration>) {
        let mut state = self.lock();
        state.advance(now, self.config);
        state.throttles = state.throttles.saturating_add(1);
        state.factor = (state.factor * THROTTLE_FACTOR).max(MIN_FACTOR);
        // The provider's window is spent whatever the bucket believed.
        state.tokens = state.tokens.min(0.0);
        let repeated = state
            .last_throttle
            .is_some_and(|last| now.saturating_duration_since(last) < RECOVERY_INTERVAL);
        state.consecutive_throttles = if repeated {
            state.consecutive_throttles.saturating_add(1)
        } else {
            1
        };
        let growing = DEFAULT_PAUSE.saturating_mul(1 << (state.consecutive_throttles - 1).min(5));
        let pause = retry_after.unwrap_or(growing).min(MAX_PAUSE);
        let until = now + pause;
        state.paused_until = Some(
            state
                .paused_until
                .map_or(until, |current| current.max(until)),
        );
        state.last_throttle = Some(now);
        state.last_recovery = now;
    }
}

impl State {
    /// The refill rate in units per minute.
    fn rate_per_minute(&self, config: BudgetConfig) -> f64 {
        f64::from(config.units_per_minute) * f64::from(self.share_percent) / 100.0 * self.factor
    }

    /// Brings the bucket and the slowdown up to `now`.
    fn advance(&mut self, now: Instant, config: BudgetConfig) {
        // Callers read the clock before taking the lock, so another may have moved
        // the bucket past `now`. Time never runs backwards here.
        let now = now.max(self.updated);
        // Recovery first, in whole intervals, so a long gap climbs several steps and
        // refills at the rate that applied during each.
        let mut cursor = self.updated;
        while self.factor < 1.0
            && self
                .last_throttle
                .is_none_or(|last| now.saturating_duration_since(last) >= RECOVERY_INTERVAL)
            && now.saturating_duration_since(self.last_recovery) >= RECOVERY_INTERVAL
        {
            let step_at = self.last_recovery + RECOVERY_INTERVAL;
            self.refill(step_at.max(cursor), cursor, config);
            cursor = step_at.max(cursor);
            self.factor = (self.factor + RECOVERY_STEP).min(1.0);
            self.last_recovery = step_at;
        }
        self.refill(now, cursor, config);
        self.updated = now;
    }

    fn refill(&mut self, until: Instant, from: Instant, config: BudgetConfig) {
        let elapsed = until.saturating_duration_since(from).as_secs_f64();
        let per_second = self.rate_per_minute(config) / 60.0;
        self.tokens = (self.tokens + elapsed * per_second).min(f64::from(config.burst));
    }
}

/// How long `deficit` units take to refill, never less than `MIN_WAIT`.
fn wait_for(deficit: f64, per_second: f64) -> Duration {
    let seconds = (deficit / per_second).max(0.0);
    Duration::try_from_secs_f64(seconds)
        .unwrap_or(MAX_PAUSE)
        .max(MIN_WAIT)
}

/// A token count is bounded by the burst, far inside `i64`; float-to-integer casts
/// saturate rather than wrap.
fn float_to_units(value: f64) -> i64 {
    value.floor() as i64
}

/// A rate is a small positive number; the cast saturates at the type's bounds.
fn float_to_units_u32(value: f64) -> u32 {
    value.round().max(0.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 6,000 a minute is 100 a second, which keeps the arithmetic readable.
    fn budget() -> RequestBudget {
        RequestBudget::new(
            BudgetConfig {
                units_per_minute: 6_000,
                burst: 400,
                reserve: 100,
            },
            100,
        )
    }

    fn drain(budget: &RequestBudget, now: Instant) {
        // Spend the whole bucket through the foreground lane.
        let available = budget.snapshot().available;
        budget
            .try_take(
                now,
                Lane::Foreground,
                u32::try_from(available.max(0)).expect("bucket fits u32"),
            )
            .expect("foreground may spend what is there");
    }

    #[tokio::test(start_paused = true)]
    async fn the_bucket_refills_at_the_share_of_the_allowance() {
        let budget = RequestBudget::new(BudgetConfig::new(6_000, 400), 80);
        let start = Instant::now();
        drain(&budget, start);
        // 80% of 100 units a second: 80 units a second.
        assert_eq!(
            budget.try_take(start, Lane::Incremental, 80),
            Err(Duration::from_secs(1))
        );
        assert!(
            budget
                .try_take(start + Duration::from_secs(1), Lane::Incremental, 80)
                .is_ok()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn backfill_leaves_the_reserve_for_the_other_lanes() {
        let budget = budget();
        let start = Instant::now();
        drain(&budget, start);
        let later = start + Duration::from_secs(1); // 100 units back
        // 100 is exactly the reserve, so backfill cannot take 60 of it...
        let wait = budget
            .try_take(later, Lane::Backfill, 60)
            .expect_err("backfill waits for the reserve");
        assert_eq!(wait, Duration::from_millis(600));
        // ...while incremental work can.
        assert!(budget.try_take(later, Lane::Incremental, 60).is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn foreground_borrows_and_then_pays_back() {
        let budget = budget();
        let start = Instant::now();
        drain(&budget, start);
        // A send while the bucket is empty goes straight through...
        assert!(budget.try_take(start, Lane::Foreground, 100).is_ok());
        assert_eq!(budget.snapshot().available, -100);
        // ...and the other lanes pay for it: 100 in debt, 60 wanted.
        assert_eq!(
            budget.try_take(start, Lane::Incremental, 60),
            Err(Duration::from_millis(1_600))
        );
    }

    #[tokio::test(start_paused = true)]
    async fn foreground_debt_is_bounded() {
        let budget = budget();
        let start = Instant::now();
        drain(&budget, start);
        // Two bursts of debt are allowed (800); a 120-unit call past that waits.
        for _ in 0..6 {
            assert!(budget.try_take(start, Lane::Foreground, 120).is_ok());
        }
        assert!(budget.try_take(start, Lane::Foreground, 120).is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_dearer_than_the_burst_still_gets_through() {
        let budget = RequestBudget::new(BudgetConfig::new(6_000, 50), 100);
        let start = Instant::now();
        drain(&budget, start);
        let full = start + Duration::from_secs(1);
        assert!(budget.try_take(full, Lane::Backfill, 120).is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn throttling_halves_the_rate_and_pauses_the_background_lanes() {
        let budget = budget();
        let start = Instant::now();
        budget.throttled_at(start, Some(Duration::from_secs(7)));
        let snapshot = budget.snapshot();
        assert_eq!(snapshot.units_per_minute, 3_000);
        assert!(snapshot.paused);
        assert_eq!(
            budget.try_take(start, Lane::Backfill, 20),
            Err(Duration::from_secs(7))
        );
        assert_eq!(
            budget.try_take(start, Lane::Incremental, 20),
            Err(Duration::from_secs(7))
        );
        // Foreground work still goes (the bucket was emptied, so it borrows).
        assert!(budget.try_take(start, Lane::Foreground, 20).is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn repeated_throttling_pauses_longer_but_never_beyond_the_cap() {
        let budget = budget();
        let start = Instant::now();
        let mut now = start;
        let mut pauses = Vec::new();
        for _ in 0..8 {
            budget.throttled_at(now, None);
            let pause = budget
                .try_take(now, Lane::Backfill, 20)
                .expect_err("paused");
            pauses.push(pause);
            now += Duration::from_secs(1);
        }
        assert_eq!(pauses[0], Duration::from_secs(5));
        assert!(pauses[1] > pauses[0]);
        assert!(pauses.iter().all(|pause| *pause <= MAX_PAUSE));
        assert_eq!(budget.snapshot().units_per_minute, 600, "floor is a tenth");
    }

    #[tokio::test(start_paused = true)]
    async fn a_long_retry_after_is_capped() {
        let budget = budget();
        let start = Instant::now();
        budget.throttled_at(start, Some(Duration::from_secs(3_600)));
        assert_eq!(budget.try_take(start, Lane::Backfill, 20), Err(MAX_PAUSE));
    }

    #[tokio::test(start_paused = true)]
    async fn the_rate_climbs_back_one_step_per_quiet_interval() {
        let budget = budget();
        let start = Instant::now();
        budget.throttled_at(start, Some(Duration::from_secs(1)));
        assert_eq!(budget.snapshot().units_per_minute, 3_000);
        tokio::time::advance(RECOVERY_INTERVAL).await;
        assert_eq!(budget.snapshot().units_per_minute, 3_600);
        tokio::time::advance(RECOVERY_INTERVAL * 2).await;
        assert_eq!(budget.snapshot().units_per_minute, 4_800);
        tokio::time::advance(RECOVERY_INTERVAL * 10).await;
        assert_eq!(budget.snapshot().units_per_minute, 6_000);
    }

    #[tokio::test(start_paused = true)]
    async fn the_rate_does_not_recover_while_throttling_continues() {
        let budget = budget();
        for _ in 0..4 {
            budget.report_throttled(Some(Duration::from_secs(1)));
            tokio::time::advance(Duration::from_secs(15)).await;
        }
        assert!(budget.snapshot().units_per_minute < 1_000);
    }

    #[tokio::test(start_paused = true)]
    async fn changing_the_share_takes_effect_at_once() {
        let budget = budget();
        budget.set_share(90);
        assert_eq!(budget.snapshot().units_per_minute, 5_400);
        budget.set_share(0);
        assert_eq!(budget.snapshot().units_per_minute, 60, "clamped to 1%");
        budget.set_share(250);
        assert_eq!(budget.snapshot().units_per_minute, 6_000, "clamped to 100%");
    }

    #[tokio::test(start_paused = true)]
    async fn acquire_waits_for_the_refill_and_counts_the_wait() {
        let budget = budget();
        drain(&budget, Instant::now());
        let started = Instant::now();
        budget.acquire(Lane::Incremental, 50).await;
        assert_eq!(started.elapsed(), Duration::from_millis(500));
        assert_eq!(budget.snapshot().waited, Duration::from_millis(500));
        let by_lane = budget.snapshot().waited_by_lane;
        assert_eq!(
            by_lane[Lane::Incremental.index()],
            Duration::from_millis(500)
        );
        assert_eq!(by_lane[Lane::Foreground.index()], Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn a_cancelled_acquire_spends_nothing() {
        let budget = budget();
        drain(&budget, Instant::now());
        let waiting = tokio::time::timeout(
            Duration::from_millis(100),
            budget.acquire(Lane::Backfill, 60),
        )
        .await;
        assert!(waiting.is_err(), "it was still waiting");
        // Only the 10 units that refilled in 100 ms are there.
        assert!((9..=10).contains(&budget.snapshot().available));
    }

    /// The headline property: whatever the demand, no minute spends more than the
    /// allowance, and a steady demand uses nearly all of the share it was given.
    #[tokio::test(start_paused = true)]
    async fn a_saturated_lane_stays_inside_the_allowance_and_uses_the_share() {
        const MINUTES: u32 = 10;
        let budget = RequestBudget::new(BudgetConfig::new(6_000, 300), 80);
        let origin = Instant::now();
        let mut spent: Vec<(Duration, u32)> = Vec::new();
        while origin.elapsed() < Duration::from_secs(u64::from(MINUTES) * 60) {
            budget.acquire(Lane::Backfill, 20).await;
            spent.push((origin.elapsed(), 20));
        }
        let total: u32 = spent.iter().map(|(_, units)| units).sum();
        // 80% of 6,000 for ten minutes, plus the initial burst, minus the reserve
        // that backfill never touches.
        let ceiling = 4_800 * MINUTES + 300;
        let floor = 4_800 * MINUTES - 600;
        assert!(total <= ceiling, "{total} exceeds {ceiling}");
        assert!(total >= floor, "{total} is below {floor}");
        // Any sliding minute stays under the provider's allowance.
        for (index, (start, _)) in spent.iter().enumerate() {
            let window: u32 = spent[index..]
                .iter()
                .take_while(|(at, _)| *at < *start + Duration::from_secs(60))
                .map(|(_, units)| units)
                .sum();
            assert!(window <= 6_000, "a minute spent {window} units");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_throttling_storm_backs_off_instead_of_hammering() {
        let budget = RequestBudget::new(BudgetConfig::new(6_000, 300), 80);
        let origin = Instant::now();
        let mut attempts = 0_u32;
        // The provider throttles every request for two simulated minutes.
        while origin.elapsed() < Duration::from_secs(120) {
            budget.acquire(Lane::Backfill, 20).await;
            attempts += 1;
            budget.report_throttled(None);
        }
        // Unpaced, the same two minutes would admit 480 requests at 80% of the rate.
        assert!(attempts < 30, "{attempts} requests during a storm");
        assert!(
            budget.snapshot().units_per_minute < 2_400,
            "the rate fell to well under half"
        );
    }
}
