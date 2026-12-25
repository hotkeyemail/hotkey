//! The long-running task that keeps one account synchronized.
//!
//! The work has three lanes that run on their own schedules, in this order of
//! importance: *foreground* (the person's own changes, sends, drafts and bodies they
//! opened), *incremental* (keeping up with the provider) and *history* (older mail).
//! One task runs them, which keeps writes ordered, but history never blocks the
//! others: it runs in steps that are cancelled the moment anything more urgent is
//! due or asked for, and a lane that fails backs off alone.
use std::future::Future;
use std::hash::{BuildHasher, RandomState};
use std::ops::ControlFlow;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until};

use super::backfill::{Backfill, Step};
use super::lanes::Lanes;
use super::pass::{self, ForegroundResult};
use super::{SyncActivity, SyncEvent, SyncFailure, SyncObserver, SyncSettings, monitor};
use crate::budget::Lane;
use crate::provider::{MailProvider, ProviderError};
use crate::store::AccountStore;
use crate::{AccountId, ChannelMode};

/// A running worker and how to stop it.
pub(crate) struct Worker {
    stop: watch::Sender<bool>,
    wakes: Arc<Wakes>,
    backfill_paused: watch::Sender<bool>,
    /// The settings the worker runs with; a change is picked up between steps.
    settings: watch::Sender<SyncSettings>,
    /// The account is suspended by a lifecycle event: no pass starts and running
    /// incremental or history work is dropped. Nothing queued is lost.
    suspended: watch::Sender<bool>,
    channel_mode: watch::Receiver<ChannelMode>,
    pushes_edits: bool,
    /// The adapter the worker synchronizes with, for requests that need the
    /// provider immediately rather than through the outbox (label management).
    provider: Arc<dyn MailProvider>,
    task: JoinHandle<()>,
}

/// What can wake the worker before its next scheduled work.
#[derive(Default)]
struct Wakes {
    /// Check everything now: the window regained focus or the network came back.
    all: Notify,
    /// The notification channel reported a change, or failed and polling takes over.
    incremental: Notify,
    /// The person did something that needs the foreground lane now.
    foreground: Notify,
    /// A draft was saved or discarded, so the worker works out when to push it.
    draft: Notify,
}

impl Worker {
    /// Asks the worker to check everything now instead of waiting for the next check.
    pub(crate) fn sync_now(&self) {
        self.wakes.all.notify_one();
    }

    /// Asks the worker to do the person's own work now: push their changes, send,
    /// or download a body they opened. History is interrupted, nothing else is.
    pub(crate) fn request_foreground(&self) {
        self.wakes.foreground.notify_one();
    }

    /// Tells the worker a draft changed.
    pub(crate) fn draft_edited(&self) {
        self.wakes.draft.notify_one();
    }

    /// Pauses or resumes recent and historical downloads. Resuming wakes the worker
    /// so it does not wait out the poll interval.
    pub(crate) fn set_backfill_paused(&self, paused: bool) {
        self.backfill_paused.send_if_modified(|current| {
            if *current == paused {
                return false;
            }
            *current = paused;
            true
        });
        self.sync_now();
    }

    /// Replaces the settings the worker runs with, without a restart. The change is
    /// seen between steps, never in the middle of a request.
    pub(crate) fn update_settings(&self, settings: SyncSettings) {
        self.settings.send_replace(settings);
    }

    /// Suspends or resumes the worker for a lifecycle event (the system is going to
    /// sleep, the person paused the account). While suspended nothing new starts;
    /// the person's own changes keep being saved locally and wait in the outbox,
    /// and a foreground round already running finishes. Resuming checks everything
    /// at once, pushing whatever queued up.
    pub(crate) fn set_suspended(&self, suspended: bool) {
        let changed = self.suspended.send_if_modified(|current| {
            if *current == suspended {
                return false;
            }
            *current = suspended;
            true
        });
        if changed && !suspended {
            self.sync_now();
        }
    }

    pub(crate) fn is_suspended(&self) -> bool {
        *self.suspended.borrow()
    }

    /// How the account learns about new mail: from a healthy channel or by polling.
    pub(crate) fn channel_mode(&self) -> ChannelMode {
        *self.channel_mode.borrow()
    }

    /// Whether downloads of recent and historical mail are paused.
    pub(crate) fn backfill_paused(&self) -> bool {
        *self.backfill_paused.borrow()
    }

    /// Whether the provider accepts the account's queued organizing changes.
    pub(crate) fn pushes_edits(&self) -> bool {
        self.pushes_edits
    }

    pub(crate) fn provider(&self) -> Arc<dyn MailProvider> {
        Arc::clone(&self.provider)
    }

    /// False once the task ended: stopped by a permanent failure or rejected
    /// credentials.
    pub(crate) fn is_running(&self) -> bool {
        !self.task.is_finished()
    }

    /// Signals cancellation without waiting on the worker.
    pub(crate) fn request_stop(&self) {
        self.stop.send_replace(true);
    }

    /// Stops the worker and waits for it, so its store can be closed safely.
    pub(crate) async fn stop(mut self) {
        self.request_stop();
        // An error means the worker already ended, which is what we want.
        let _ = (&mut self.task).await;
    }

    /// Like [`Worker::stop`], but gives up at `deadline` and aborts the task. A
    /// pass interrupted this way is safe: every write is a transaction and the
    /// next start resumes from the saved checkpoints.
    pub(crate) async fn stop_by(mut self, deadline: Instant) {
        self.request_stop();
        if tokio::time::timeout_at(deadline, &mut self.task)
            .await
            .is_err()
        {
            self.task.abort();
            let _ = (&mut self.task).await;
        }
    }

    pub(crate) fn spawn(
        account: AccountId,
        store: Arc<AccountStore>,
        provider: Arc<dyn MailProvider>,
        settings: SyncSettings,
        observer: SyncObserver,
    ) -> Self {
        spawn_worker(account, store, provider, settings, observer)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Dropping a join handle detaches its task. If a caller drops the engine
        // or cancels a shutdown mid-wait, synchronization still has to stop.
        self.task.abort();
    }
}

/// Why the worker looked up from what it was doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wake {
    Foreground,
    All,
    Incremental,
    Draft,
    /// Something scheduled became due.
    Timer,
}

/// When each lane next runs, and how it is doing.
struct LaneClock {
    due: Instant,
    failures: u32,
    failed_at: Option<Instant>,
}

impl LaneClock {
    fn due_now(now: Instant) -> Self {
        Self {
            due: now,
            failures: 0,
            failed_at: None,
        }
    }

    fn is_due(&self, now: Instant) -> bool {
        self.due <= now
    }

    /// Notes that the lane is about to run again, charging the time it spent backing
    /// off to the provider's counters. `accounted` is how far backoff has been
    /// charged for any lane, so lanes that back off together are counted once.
    fn begin(
        &mut self,
        now: Instant,
        accounted: &mut Option<Instant>,
        provider: &dyn MailProvider,
    ) {
        let Some(failed_at) = self.failed_at.take() else {
            return;
        };
        let from = accounted.map_or(failed_at, |charged| charged.max(failed_at));
        if now > from {
            provider.record_backoff(now - from);
            *accounted = Some(now);
        }
    }

    fn succeeded(&mut self, next: Instant) {
        self.failures = 0;
        self.failed_at = None;
        self.due = next;
    }

    fn failed(&mut self, now: Instant, max: Duration) {
        self.failures = self.failures.saturating_add(1);
        self.failed_at = Some(now);
        self.due = now + backoff(self.failures, max);
    }
}

struct Clocks {
    foreground: LaneClock,
    incremental: LaneClock,
    history: LaneClock,
    /// History reported nothing left to download. Cleared when something may have
    /// changed that.
    history_idle: bool,
    /// How far the time spent backing off has been charged to the provider's
    /// counters, for any lane.
    backoff_accounted: Option<Instant>,
    /// A hint arrived since incremental last started, so what it announced may not
    /// be in that pass.
    hinted: bool,
}

impl Clocks {
    fn new(now: Instant) -> Self {
        Self {
            foreground: LaneClock::due_now(now),
            incremental: LaneClock::due_now(now),
            history: LaneClock::due_now(now),
            history_idle: false,
            backoff_accounted: None,
            hinted: false,
        }
    }

    /// Notes that `lane` is about to run, charging its time spent backing off once.
    fn begin(&mut self, lane: Lane, now: Instant, provider: &dyn MailProvider) {
        let clock = match lane {
            Lane::Foreground => &mut self.foreground,
            Lane::Incremental => &mut self.incremental,
            Lane::Backfill => &mut self.history,
        };
        clock.begin(now, &mut self.backoff_accounted, provider);
    }

    /// Applies a wake-up and says whether it should interrupt what is running.
    fn apply(&mut self, wake: Wake, now: Instant, settings: &SyncSettings) -> bool {
        match wake {
            Wake::Foreground => {
                self.foreground.due = now;
                true
            }
            Wake::All => {
                // The network may be back: forget any backoff and look at everything.
                self.foreground.due = now;
                self.incremental.due = now;
                self.history.due = now;
                self.history_idle = false;
                true
            }
            Wake::Incremental => {
                self.incremental.due = now;
                self.hinted = true;
                true
            }
            Wake::Draft => {
                // Leave the draft alone for the push delay, then see whether it is due.
                self.foreground.due = self.foreground.due.min(now + settings.draft_push_delay);
                false
            }
            Wake::Timer => true,
        }
    }

    /// The next moment something becomes due that `running` should give way to:
    /// the person's own work interrupts everything, keeping up interrupts history,
    /// and history is never urgent. With nothing running, any lane that is waiting.
    fn next_due(&self, running: Option<Running>) -> Instant {
        match running {
            Some(Running::Incremental) => self.foreground.due,
            Some(Running::History) => self.foreground.due.min(self.incremental.due),
            None => {
                let mut next = self.foreground.due.min(self.incremental.due);
                if self.history.failures > 0 {
                    next = next.min(self.history.due);
                }
                next
            }
        }
    }
}

/// Resolves when the worker should look up from its work.
async fn woken(wakes: &Wakes, deadline: Instant) -> Wake {
    tokio::select! {
        biased;
        () = wakes.foreground.notified() => Wake::Foreground,
        () = wakes.all.notified() => Wake::All,
        () = wakes.incremental.notified() => Wake::Incremental,
        () = wakes.draft.notified() => Wake::Draft,
        () = sleep_until(deadline) => Wake::Timer,
    }
}

/// The lanes whose work can be interrupted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Running {
    Incremental,
    History,
}

/// How a piece of work that may be interrupted ended.
enum Ended<T> {
    Stopped,
    /// Something more urgent is due or was asked for; the work was dropped.
    Interrupted,
    Done(T),
}

/// Runs `work` until it finishes, the worker is stopped, or something more urgent
/// is due or asked for, or the worker is suspended. Draft edits only reschedule and
/// never interrupt, and a hint during incremental work only schedules another check.
async fn interruptible<T>(
    stopped: &mut watch::Receiver<bool>,
    suspended: &mut watch::Receiver<bool>,
    wakes: &Wakes,
    clocks: &mut Clocks,
    settings: &SyncSettings,
    running: Running,
    work: impl Future<Output = T>,
) -> Ended<T> {
    let mut work = pin!(work);
    loop {
        let deadline = clocks.next_due(Some(running));
        tokio::select! {
            biased;
            _ = stopped.changed() => return Ended::Stopped,
            _ = suspended.changed() => {
                if *suspended.borrow_and_update() {
                    return Ended::Interrupted;
                }
            }
            wake = woken(wakes, deadline) => {
                let interrupts = clocks.apply(wake, Instant::now(), settings);
                if interrupts && !(running == Running::Incremental && wake == Wake::Incremental) {
                    return Ended::Interrupted;
                }
            }
            value = &mut work => return Ended::Done(value),
        }
    }
}

struct Reporter {
    account: AccountId,
    observer: SyncObserver,
}

impl Reporter {
    fn emit(&self, event: SyncEvent) {
        (self.observer)(self.account, event);
    }

    fn activity(&self, activity: SyncActivity) {
        self.emit(SyncEvent::Activity(activity));
    }

    /// Applies one lane's result. `Break` ends the worker; `Continue(None)` is a
    /// temporary failure that the lane will retry after backing off.
    ///
    /// `connection` says whether a temporary failure speaks for the account's
    /// connection and is announced as such. History's does not: throttled or slow
    /// downloads are shown by the request counters, and the account is still online.
    fn settle<T>(
        &self,
        result: Result<T, SyncFailure>,
        clock: &mut LaneClock,
        connection: bool,
        max_backoff: Duration,
    ) -> ControlFlow<(), Option<T>> {
        match result {
            Ok(value) => ControlFlow::Continue(Some(value)),
            Err(SyncFailure::Provider(ProviderError::Temporary | ProviderError::PageExpired)) => {
                clock.failed(Instant::now(), max_backoff);
                if connection {
                    self.emit(SyncEvent::Retrying);
                }
                ControlFlow::Continue(None)
            }
            Err(SyncFailure::Provider(ProviderError::AuthorizationRejected)) => {
                self.emit(SyncEvent::AuthorizationRejected);
                ControlFlow::Break(())
            }
            Err(_) => {
                self.emit(SyncEvent::Failed);
                ControlFlow::Break(())
            }
        }
    }
}

fn spawn_worker(
    account: AccountId,
    store: Arc<AccountStore>,
    provider: Arc<dyn MailProvider>,
    settings: SyncSettings,
    observer: SyncObserver,
) -> Worker {
    let pushes_edits = provider.supports_organizing_push();
    let shared_provider = Arc::clone(&provider);
    let (stop, mut stopped) = watch::channel(false);
    let (backfill_paused, paused) = watch::channel(false);
    let (settings_sender, mut settings_updates) = watch::channel(settings);
    let (suspended, mut suspension) = watch::channel(false);
    let (mode, channel_mode) = watch::channel(ChannelMode::Polling);
    let worker_mode = channel_mode.clone();
    let monitored = Arc::clone(&provider);
    let wakes = Arc::new(Wakes::default());
    let worker_wakes = Arc::clone(&wakes);
    let supervisor_observer = Arc::clone(&observer);
    let run = tokio::spawn(async move {
        let reporter = Reporter { account, observer };
        let mut settings = settings;
        if pass::validate(settings).is_err() {
            reporter.emit(SyncEvent::Failed);
            return;
        }
        let wakes = worker_wakes;
        let lanes = Lanes::new(&provider);
        provider.set_request_budget(settings.budget_percent);
        let mut clocks = Clocks::new(Instant::now());
        // The monitor ends with the worker, however the worker ends.
        let _monitor = AbortOnDrop(tokio::spawn(monitor::run(
            move || {
                let provider = Arc::clone(&monitored);
                async move { provider.open_notification_channel().await }
            },
            mode,
            {
                let wakes = Arc::clone(&wakes);
                move || wakes.incremental.notify_one()
            },
            settings.max_backoff,
        )));
        loop {
            // Settings changed since the last step take effect before the next one,
            // also while suspended.
            if settings_updates.has_changed().unwrap_or(false) {
                let updated = *settings_updates.borrow_and_update();
                apply_settings(
                    &mut settings,
                    updated,
                    &mut clocks,
                    *worker_mode.borrow(),
                    provider.as_ref(),
                );
            }
            if *suspension.borrow_and_update() {
                // Suspended by a lifecycle event: start nothing until resumed.
                reporter.activity(SyncActivity::WaitingForNextCheck);
                tokio::select! {
                    _ = stopped.changed() => return,
                    _ = settings_updates.changed() => {}
                    _ = suspension.changed() => {
                        if !*suspension.borrow_and_update() {
                            // Everything may have changed while away.
                            clocks.apply(Wake::All, Instant::now(), &settings);
                        }
                    }
                }
                continue;
            }
            // Whatever is due runs now, the person's own work first.
            let now = Instant::now();
            if clocks.foreground.is_due(now) {
                clocks.begin(Lane::Foreground, now, provider.as_ref());
                let mut accepted_send = false;
                let work = async {
                    let _synchronization = store.synchronization.lock().await;
                    pass::foreground(&store, &lanes, settings, &mut accepted_send).await
                };
                let result = tokio::select! {
                    _ = stopped.changed() => return,
                    result = work => result,
                };
                if accepted_send && clocks.incremental.failures == 0 {
                    clocks.incremental.due = Instant::now();
                }
                let recovering = clocks.foreground.failures > 0;
                match reporter.settle(result, &mut clocks.foreground, true, settings.max_backoff) {
                    ControlFlow::Break(()) => return,
                    ControlFlow::Continue(None) => {}
                    ControlFlow::Continue(Some(done)) => {
                        clocks
                            .foreground
                            .succeeded(Instant::now() + foreground_wait(&done, &settings));
                        if recovering {
                            // The connection is back: say so without waiting for the
                            // next incremental check.
                            reporter.emit(SyncEvent::Synchronized);
                        }
                        if done.pushed {
                            // What was pushed changed the provider's state: read it.
                            clocks.incremental.due = Instant::now();
                        }
                    }
                }
                continue;
            }
            if clocks.incremental.is_due(now) {
                clocks.begin(Lane::Incremental, now, provider.as_ref());
                clocks.hinted = false;
                let work = async {
                    let _synchronization = store.synchronization.lock().await;
                    pass::incremental(&store, &lanes, settings, &|activity| {
                        reporter.activity(activity);
                    })
                    .await
                };
                match interruptible(
                    &mut stopped,
                    &mut suspension,
                    &wakes,
                    &mut clocks,
                    &settings,
                    Running::Incremental,
                    work,
                )
                .await
                {
                    Ended::Stopped => return,
                    // Run what interrupted it; incremental is still due.
                    Ended::Interrupted => {}
                    Ended::Done(result) => {
                        match reporter.settle(
                            result,
                            &mut clocks.incremental,
                            true,
                            settings.max_backoff,
                        ) {
                            ControlFlow::Break(()) => return,
                            ControlFlow::Continue(None) => {}
                            ControlFlow::Continue(Some(())) => {
                                let interval = match *worker_mode.borrow() {
                                    ChannelMode::Polling => settings.poll_interval,
                                    ChannelMode::Notified => {
                                        settings.safety_poll_interval.max(settings.poll_interval)
                                    }
                                };
                                clocks.incremental.succeeded(Instant::now() + interval);
                                if clocks.hinted {
                                    // A hint came in while this pass ran.
                                    clocks.incremental.due = Instant::now();
                                }
                                // A new scope or an expired cursor may have left history
                                // to download.
                                clocks.history_idle = false;
                                reporter.emit(SyncEvent::Synchronized);
                            }
                        }
                    }
                }
                continue;
            }
            let downloads_paused = *paused.borrow();
            let history_runs =
                !downloads_paused && !clocks.history_idle && clocks.history.is_due(now);
            if history_runs {
                clocks.begin(Lane::Backfill, now, provider.as_ref());
                let work = history_step(&store, &lanes, settings, &reporter);
                match interruptible(
                    &mut stopped,
                    &mut suspension,
                    &wakes,
                    &mut clocks,
                    &settings,
                    Running::History,
                    work,
                )
                .await
                {
                    Ended::Stopped => return,
                    Ended::Interrupted => {}
                    Ended::Done(result) => {
                        match reporter.settle(
                            result,
                            &mut clocks.history,
                            false,
                            settings.max_backoff,
                        ) {
                            ControlFlow::Break(()) => return,
                            ControlFlow::Continue(None) => {}
                            ControlFlow::Continue(Some(Step::Worked)) => {
                                // Stored mail reaches the list through the store's own
                                // change notifications.
                                clocks.history.succeeded(Instant::now());
                                // Fold unpinned WAL frames incrementally between backfill
                                // pages without blocking active readers.
                                store.checkpoint().await;
                            }
                            ControlFlow::Continue(Some(Step::Idle)) => {
                                clocks.history.succeeded(Instant::now());
                                clocks.history_idle = true;
                                // Between steps nothing is mid-write, which is when the
                                // log can be folded or reset.
                                store.checkpoint().await;
                                reporter.activity(SyncActivity::WaitingForNextCheck);
                            }
                        }
                    }
                }
                continue;
            }
            // Nothing to do until something is due or asked for.
            reporter.activity(if downloads_paused {
                SyncActivity::DownloadsPaused
            } else {
                SyncActivity::WaitingForNextCheck
            });
            let deadline = clocks.next_due(None);
            tokio::select! {
                _ = stopped.changed() => return,
                _ = settings_updates.changed() => {
                    let updated = *settings_updates.borrow_and_update();
                    apply_settings(
                    &mut settings,
                    updated,
                    &mut clocks,
                    *worker_mode.borrow(),
                    provider.as_ref(),
                );
                }
                wake = woken(&wakes, deadline) => {
                    clocks.apply(wake, Instant::now(), &settings);
                }
            }
        }
    });
    // A panic ends the loop without a final event, which would leave the account
    // looking healthy forever. The supervisor reports it as a failure instead.
    let task = tokio::spawn(async move {
        if let Err(error) = run.await
            && error.is_panic()
        {
            supervisor_observer(account, SyncEvent::Failed);
        }
    });
    Worker {
        stop,
        wakes,
        backfill_paused,
        settings: settings_sender,
        suspended,
        channel_mode,
        pushes_edits,
        provider: shared_provider,
        task,
    }
}

/// Switches the worker to `updated`. A shorter poll interval and a changed delay
/// bring the next checks forward, so a saved setting shows at once; a longer
/// interval applies from the next check. Settings that cannot run (a zero page
/// size) are ignored, as the engine rejects them before they get here.
fn apply_settings(
    current: &mut SyncSettings,
    updated: SyncSettings,
    clocks: &mut Clocks,
    mode: ChannelMode,
    provider: &dyn MailProvider,
) {
    if pass::validate(updated).is_err() {
        return;
    }
    let now = Instant::now();
    if updated.budget_percent != current.budget_percent {
        provider.set_request_budget(updated.budget_percent);
    }
    if updated != *current {
        if clocks.foreground.failures == 0 {
            // The foreground lane recomputes its own wait from the new settings.
            clocks.foreground.due = now;
        }
        if clocks.incremental.failures == 0 {
            let interval = match mode {
                ChannelMode::Polling => updated.poll_interval,
                ChannelMode::Notified => updated.safety_poll_interval.max(updated.poll_interval),
            };
            clocks.incremental.due = clocks.incremental.due.min(now + interval);
        }
    }
    *current = updated;
}

/// Aborts a task when dropped, so a helper never outlives the worker that owns it.
struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// One step of history for every scope that has some left.
async fn history_step(
    store: &AccountStore,
    lanes: &Lanes,
    settings: SyncSettings,
    reporter: &Reporter,
) -> Result<Step, SyncFailure> {
    let _synchronization = store.synchronization.lock().await;
    let report = |activity| reporter.activity(activity);
    for scope in lanes.backfill.scopes().await? {
        let backfill = Backfill {
            store,
            provider: &lanes.backfill,
            settings,
            scope: &scope,
            report: &report,
        };
        if backfill.step().await? == Step::Worked {
            return Ok(Step::Worked);
        }
    }
    Ok(Step::Idle)
}

/// How long the foreground lane waits before it runs again: soon if more changes are
/// queued, otherwise until the poll interval, a message due to be sent or a draft
/// due to be pushed.
fn foreground_wait(result: &ForegroundResult, settings: &SyncSettings) -> Duration {
    let mut wait = if result.more_push_work {
        Duration::from_millis(250).min(settings.poll_interval)
    } else {
        settings.poll_interval
    };
    for due in [result.next_send, result.next_draft_push] {
        if let Some(until) = until_due(due) {
            wait = wait.min(until);
        }
    }
    wait
}

/// How long until `due` (milliseconds since the epoch), or `None` without one.
fn until_due(due: Option<i64>) -> Option<Duration> {
    let remaining = due?.saturating_sub(super::sending::now_ms()).max(0);
    Some(Duration::from_millis(u64::try_from(remaining).unwrap_or(0)))
}

/// Exponential backoff from 5 seconds up to `max`, with up to 20% random jitter
/// so many accounts do not retry in lockstep.
pub(super) fn backoff(failures: u32, max: Duration) -> Duration {
    let exponent = failures.saturating_sub(1).min(16);
    let base = Duration::from_secs(5)
        .saturating_mul(1 << exponent)
        .min(max);
    let jitter_percent = RandomState::new().hash_one(failures) % 21;
    base.saturating_add(base * u32::try_from(jitter_percent).unwrap_or(0) / 100)
        .min(max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{Changes, ListedPage, ProviderFuture, RemoteMailbox, RemoteState};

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

    #[tokio::test(start_paused = true)]
    async fn a_lane_that_fails_backs_off_alone() {
        let now = Instant::now();
        let settings = SyncSettings::default();
        let mut clocks = Clocks::new(now);
        clocks.history.failed(now, settings.max_backoff);
        // History is waiting; foreground and incremental are still due now.
        assert!(clocks.foreground.is_due(now));
        assert!(clocks.incremental.is_due(now));
        assert!(!clocks.history.is_due(now));
        // A wake-up for everything forgets the backoff.
        assert!(clocks.apply(Wake::All, now, &settings));
        assert!(clocks.history.is_due(now));
    }

    /// A provider that only remembers the backoff it was told about.
    struct BackoffRecorder(std::sync::Mutex<Duration>);

    impl BackoffRecorder {
        fn total(&self) -> Duration {
            *self.0.lock().unwrap_or_else(|error| error.into_inner())
        }
    }

    impl MailProvider for BackoffRecorder {
        fn capabilities(&self) -> crate::Capabilities {
            crate::Capabilities {
                read_inbox: true,
                organize: false,
                multi_membership: false,
            }
        }
        fn record_backoff(&self, elapsed: Duration) {
            *self.0.lock().unwrap_or_else(|error| error.into_inner()) += elapsed;
        }
        fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn scopes(&self) -> ProviderFuture<'_, Vec<String>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn current_cursor<'a>(&'a self, _: &'a str) -> ProviderFuture<'a, String> {
            Box::pin(async { Ok(String::new()) })
        }
        fn changes_since<'a>(&'a self, _: &'a str, _: &'a str) -> ProviderFuture<'a, Changes> {
            Box::pin(async { Err(ProviderError::Failed) })
        }
        fn list<'a>(
            &'a self,
            _: &'a str,
            _: Option<&'a str>,
            _: u32,
        ) -> ProviderFuture<'a, ListedPage> {
            Box::pin(async { Err(ProviderError::Failed) })
        }
        fn states<'a>(
            &'a self,
            _: &'a str,
            _: &'a [String],
        ) -> ProviderFuture<'a, Vec<RemoteState>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn raw<'a>(&'a self, _: &'a str, _: &'a str) -> ProviderFuture<'a, Vec<u8>> {
            Box::pin(async { Err(ProviderError::Failed) })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn lanes_that_back_off_together_are_charged_once() {
        let start = Instant::now();
        let max = Duration::from_secs(300);
        let provider = BackoffRecorder(std::sync::Mutex::new(Duration::ZERO));
        let mut clocks = Clocks::new(start);
        clocks.foreground.failed(start, max);
        clocks.incremental.failed(start, max);
        clocks.history.failed(start + Duration::from_secs(4), max);

        // Foreground and incremental were out for 10 s together; history for 6 s of
        // that same stretch.
        let later = start + Duration::from_secs(10);
        clocks.begin(Lane::Foreground, later, &provider);
        clocks.begin(Lane::Incremental, later, &provider);
        clocks.begin(Lane::Backfill, later, &provider);
        assert_eq!(provider.total(), Duration::from_secs(10));

        // A later, separate failure is charged on top.
        clocks.incremental.failed(later, max);
        clocks.begin(Lane::Incremental, later + Duration::from_secs(5), &provider);
        assert_eq!(provider.total(), Duration::from_secs(15));
    }

    #[tokio::test(start_paused = true)]
    async fn new_settings_bring_the_next_checks_forward() {
        let now = Instant::now();
        let provider = BackoffRecorder(std::sync::Mutex::new(Duration::ZERO));
        let mut current = SyncSettings::default();
        let mut clocks = Clocks::new(now);
        clocks.foreground.succeeded(now + Duration::from_secs(60));
        clocks.incremental.succeeded(now + Duration::from_secs(60));

        let shorter = SyncSettings {
            poll_interval: Duration::from_secs(15),
            ..current
        };
        apply_settings(
            &mut current,
            shorter,
            &mut clocks,
            ChannelMode::Polling,
            &provider,
        );
        assert_eq!(current.poll_interval, Duration::from_secs(15));
        assert_eq!(clocks.incremental.due, now + Duration::from_secs(15));
        assert_eq!(clocks.foreground.due, now, "re-plans with the new delays");

        // A longer interval never postpones a check that is already due sooner.
        let longer = SyncSettings {
            poll_interval: Duration::from_secs(600),
            ..current
        };
        apply_settings(
            &mut current,
            longer,
            &mut clocks,
            ChannelMode::Polling,
            &provider,
        );
        assert_eq!(clocks.incremental.due, now + Duration::from_secs(15));

        // Unusable settings are ignored.
        let invalid = SyncSettings {
            page_size: 0,
            ..current
        };
        apply_settings(
            &mut current,
            invalid,
            &mut clocks,
            ChannelMode::Polling,
            &provider,
        );
        assert_eq!(current, longer);
    }

    #[tokio::test(start_paused = true)]
    async fn a_hint_makes_incremental_due_and_is_remembered() {
        let now = Instant::now();
        let settings = SyncSettings::default();
        let mut clocks = Clocks::new(now);
        clocks.incremental.succeeded(now + Duration::from_secs(600));
        assert!(!clocks.incremental.is_due(now));
        // It interrupts history; the worker decides not to interrupt a running check.
        assert!(clocks.apply(Wake::Incremental, now, &settings));
        assert!(clocks.incremental.is_due(now));
        assert!(clocks.hinted);
        // The person's own work and the other lanes are untouched.
        assert!(clocks.foreground.is_due(now));
    }

    #[tokio::test(start_paused = true)]
    async fn draft_edits_reschedule_the_foreground_without_interrupting() {
        let now = Instant::now();
        let settings = SyncSettings::default();
        let mut clocks = Clocks::new(now);
        clocks.foreground.succeeded(now + Duration::from_secs(60));
        assert!(!clocks.apply(Wake::Draft, now, &settings));
        assert_eq!(clocks.foreground.due, now + settings.draft_push_delay);
        // A foreground request, though, interrupts and runs at once.
        assert!(clocks.apply(Wake::Foreground, now, &settings));
        assert_eq!(clocks.foreground.due, now);
    }
}
