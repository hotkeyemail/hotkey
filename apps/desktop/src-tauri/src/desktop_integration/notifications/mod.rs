//! One cancellable poller coalesces durable incremental-arrival hints into alerts that
//! name a single message or count a burst. A consumed hint is never retried as if OS
//! delivery were transactional.
mod budget;
mod click;
mod content;

use super::{DesktopIntegration, NotificationProblem, PreferencesStore};
use budget::WaiterBudget;
use content::{Alert, Arrivals};
use hotkey_mail::MailRuntime;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri_plugin_notification::NotificationExt;

pub use click::NotificationOpened;

/// At most one alert per this long. Mail that arrives meanwhile stays in the engine's
/// bounded queue and joins the next alert, and the OS keeps one waiting thread per alert
/// that can report a click, so this also bounds those threads.
const MIN_ALERT_INTERVAL: Duration = Duration::from_secs(60);

/// Whether an alert shown at `last` still holds off the next one at `now`.
fn cooling(last: Option<Instant>, now: Instant) -> bool {
    last.is_some_and(|at| now.saturating_duration_since(at) < MIN_ALERT_INTERVAL)
}

/// Linux and BSD notification servers may render the body as markup, so sender-controlled
/// subject text must not be able to form tags or links there.
fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The alert to show for a claim made at `now`, or none while the interval holds it off.
/// A claim is consumed either way, so a held-off alert is dropped, never retried.
fn within_interval(alert: Option<Alert>, last: Option<Instant>, now: Instant) -> Option<Alert> {
    alert.filter(|_| !cooling(last, now))
}

trait NotificationSink {
    /// Shows an alert. The caller holds a reservation for it.
    fn show(&self, alert: &Alert) -> Result<(), NotificationProblem>;
    /// Claims room to track one more alert, false when the platform's limit is reached. It is
    /// taken before mail is claimed, so consumed mail is never left without room to show it.
    fn reserve(&self) -> bool;
    /// Gives back a reservation that did not end in a shown alert.
    fn release(&self);
}

#[cfg(target_os = "macos")]
const ALERT_SOUND: &str = "new-mail.caf";
#[cfg(windows)]
const ALERT_SOUND: &str = "Default";
#[cfg(all(unix, not(target_os = "macos")))]
const ALERT_SOUND: &str = "message-new-instant";

struct NativeSink {
    app: tauri::AppHandle,
    budget: Arc<WaiterBudget>,
}
impl NotificationSink for NativeSink {
    fn show(&self, alert: &Alert) -> Result<(), NotificationProblem> {
        let body = if cfg!(all(unix, not(target_os = "macos"))) {
            escape_markup(&alert.body)
        } else {
            alert.body.clone()
        };
        self.app
            .notification()
            .builder()
            .title(&alert.title)
            .body(body)
            .sound(ALERT_SOUND)
            .extra(click::TARGET_KEY, alert.target)
            .show()
            .map_err(|_| NotificationProblem::PreparationFailed)
    }
    fn reserve(&self) -> bool {
        self.budget.try_reserve()
    }
    fn release(&self) {
        self.budget.release();
    }
}

/// What a cycle consumed from the engine.
#[derive(Default)]
struct Claim {
    arrivals: Vec<Arrivals>,
    reminders: Vec<(hotkey_engine::AccountId, u32)>,
    /// A mailbox could not be read, so a later cycle must look again.
    failed: bool,
}

/// What a cycle reads and consumes: the stored preference and the engine's alert claims.
trait CycleSource {
    fn enabled(&self) -> bool;
    async fn claim(&self, since: i64) -> Claim;
}
struct EngineSource {
    mail: Arc<MailRuntime>,
    preferences: Arc<PreferencesStore>,
}
impl CycleSource for EngineSource {
    fn enabled(&self) -> bool {
        self.preferences.current().mail_notifications
    }
    async fn claim(&self, since: i64) -> Claim {
        let engine = self.mail.engine();
        let mut claim = Claim::default();
        for account in engine.accounts() {
            match engine.claim_incoming_alerts(account.id, since).await {
                Ok(Some(alerts)) => claim.arrivals.push(Arrivals {
                    account: account.id,
                    alerts,
                }),
                Ok(None) => {}
                Err(_) => claim.failed = true,
            }
        }
        let now = now_milliseconds();
        for account in engine.accounts() {
            match engine.claim_due_reminder_alerts(account.id, now).await {
                Ok(count) => claim.reminders.push((account.id, count)),
                Err(_) => claim.failed = true,
            }
        }
        claim
    }
}

/// One poll: claims new mail and shows at most one alert for it.
async fn run_cycle(
    source: &impl CycleSource,
    sink: &impl NotificationSink,
    integration: &DesktopIntegration,
    last_alert: &mut Option<Instant>,
    since: i64,
) {
    // While cooling down, leave the hints queued so they join the next alert. A disabled
    // preference still claims, to discard them.
    let wanted = source.enabled();
    if wanted && cooling(*last_alert, Instant::now()) {
        return;
    }
    // Room to track an alert is reserved before mail is claimed and carried into delivery,
    // so a claim cannot be consumed and then find the room taken. At the limit alerts pause
    // and the hints stay queued. A click frees a slot.
    let mut reserved = false;
    if wanted {
        if !sink.reserve() {
            integration.set_problem(Some(NotificationProblem::LimitReached));
            return;
        }
        reserved = true;
        if integration.problem() == Some(NotificationProblem::LimitReached) {
            integration.set_problem(None);
        }
    }
    let claim = source.claim(since).await;
    // The preference may have been off when this cycle began, which skips the checks above.
    // The claim is already consumed, so mail that would break the interval is dropped like
    // any other consumed hint.
    let alert = within_interval(
        Alert::for_claim(&claim.arrivals, &claim.reminders),
        *last_alert,
        Instant::now(),
    );
    // Read the preference after claims, so disabling during a slow database read cannot
    // produce a later alert from that read.
    let enabled = source.enabled();
    if enabled && alert.is_some() && !reserved {
        // Alerts were switched on during this cycle, so nothing was reserved up front.
        reserved = sink.reserve();
        if !reserved {
            integration.set_problem(Some(NotificationProblem::LimitReached));
            return;
        }
    }
    let shown = deliver(enabled, alert.as_ref(), sink);
    if reserved && !(enabled && alert.is_some() && shown.is_ok()) {
        sink.release();
    }
    if !enabled {
        integration.set_problem(None);
    } else if let Err(problem) = shown {
        integration.set_problem(Some(problem));
    } else {
        if alert.is_some() {
            *last_alert = Some(Instant::now());
        }
        if claim.failed {
            integration.set_problem(Some(NotificationProblem::QueueUnavailable));
        } else if alert.is_some()
            || integration.problem() == Some(NotificationProblem::QueueUnavailable)
        {
            integration.set_problem(None);
        }
    }
}

/// Shows the alert for a cycle's claims, if there is one and alerts are enabled.
fn deliver(
    enabled: bool,
    alert: Option<&Alert>,
    sink: &impl NotificationSink,
) -> Result<(), NotificationProblem> {
    if let (true, Some(alert)) = (enabled, alert) {
        sink.show(alert)?;
    }
    Ok(())
}

/// Opens the target of a clicked alert. The plugin's handler runs on a background thread
/// of its own for each alert and should return quickly.
fn register_click_handler(app: &tauri::AppHandle, budget: Arc<WaiterBudget>) {
    let handle = app.clone();
    let registered = app.notification().on_action(move |performed| {
        if performed.action_id() != "tap" {
            return;
        }
        // The click ends that alert's wait, so its slot is free again.
        budget.release();
        let target = performed
            .notification()
            .map_or(content::OpenTarget::Inbox, |shown| {
                click::target_of(shown.extra())
            });
        click::open(&handle, target);
    });
    // On desktop this cannot fail; without it alerts still show and only clicks are inert.
    debug_assert!(registered.is_ok());
}

pub struct NotificationWorker {
    budget: Arc<WaiterBudget>,
    stop: tokio::sync::watch::Sender<bool>,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

fn now_milliseconds() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(i64::MAX)
}

impl NotificationWorker {
    pub fn start(
        app: tauri::AppHandle,
        mail: Arc<MailRuntime>,
        preferences: Arc<PreferencesStore>,
        integration: Arc<DesktopIntegration>,
    ) -> Self {
        let (stop, mut stopped) = tokio::sync::watch::channel(false);
        let started = now_milliseconds();
        let budget = Arc::new(WaiterBudget::native());
        register_click_handler(&app, Arc::clone(&budget));
        let worker_budget = Arc::clone(&budget);
        let task = tauri::async_runtime::spawn(async move {
            let sink = NativeSink {
                app,
                budget: worker_budget,
            };
            let source = EngineSource { mail, preferences };
            let mut last_alert: Option<Instant> = None;
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = stopped.changed() => break,
                    _ = interval.tick() => {},
                }
                // Do not announce mail from before this launch or a long sleep.
                let since = started.max(now_milliseconds().saturating_sub(15 * 60 * 1000));
                let work = run_cycle(&source, &sink, &integration, &mut last_alert, since);
                tokio::select! {
                    _ = stopped.changed() => break,
                    _ = work => {},
                }
            }
        });
        Self {
            budget,
            stop,
            task: Mutex::new(Some(task)),
        }
    }

    /// Sends the alert a person asks for from settings, to check that alerts reach them.
    /// It ignores the preference and the rate limit, but not the tracking limit.
    pub fn send_test(&self, app: &tauri::AppHandle) -> Result<(), NotificationProblem> {
        let sink = NativeSink {
            app: app.clone(),
            budget: Arc::clone(&self.budget),
        };
        if !sink.reserve() {
            return Err(NotificationProblem::LimitReached);
        }
        let shown = sink.show(&Alert::test());
        if shown.is_err() {
            sink.release();
        }
        shown
    }

    pub async fn shutdown(&self) {
        let _ = self.stop.send(true);
        let task = self
            .task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(mut task) = task
            && tokio::time::timeout(Duration::from_secs(1), &mut task)
                .await
                .is_err()
        {
            task.abort();
            let _ = task.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    struct FakeSink {
        calls: Cell<u32>,
        fail: bool,
    }
    impl NotificationSink for FakeSink {
        fn reserve(&self) -> bool {
            true
        }
        fn release(&self) {}
        fn show(&self, _: &Alert) -> Result<(), NotificationProblem> {
            self.calls.set(self.calls.get() + 1);
            if self.fail {
                Err(NotificationProblem::PreparationFailed)
            } else {
                Ok(())
            }
        }
    }
    #[test]
    fn disabled_or_empty_cycles_never_request_delivery() {
        let sink = FakeSink {
            calls: Cell::new(0),
            fail: false,
        };
        let alert = Alert::test();
        assert_eq!(deliver(false, Some(&alert), &sink), Ok(()));
        assert_eq!(deliver(true, None, &sink), Ok(()));
        assert_eq!(sink.calls.get(), 0);
        assert_eq!(deliver(true, Some(&alert), &sink), Ok(()));
        assert_eq!(sink.calls.get(), 1);
    }
    #[test]
    fn alerts_are_held_off_for_the_minimum_interval() {
        let shown = Instant::now();
        assert!(!cooling(None, shown));
        assert!(cooling(Some(shown), shown));
        assert!(cooling(
            Some(shown),
            shown + MIN_ALERT_INTERVAL - Duration::from_secs(1)
        ));
        assert!(!cooling(Some(shown), shown + MIN_ALERT_INTERVAL));
    }
    #[test]
    fn a_claim_that_would_break_the_interval_is_consumed_without_delivery() {
        let shown = Instant::now();
        let soon = shown + Duration::from_secs(5);
        let sink = FakeSink {
            calls: Cell::new(0),
            fail: false,
        };
        // Alerts were switched on while the claim ran, within a minute of the last alert.
        let held_off = within_interval(Some(Alert::test()), Some(shown), soon);
        assert_eq!(held_off, None);
        assert_eq!(deliver(true, held_off.as_ref(), &sink), Ok(()));
        assert_eq!(sink.calls.get(), 0);
        let later = shown + MIN_ALERT_INTERVAL;
        assert_eq!(
            within_interval(Some(Alert::test()), Some(shown), later),
            Some(Alert::test())
        );
        assert_eq!(
            within_interval(Some(Alert::test()), None, soon),
            Some(Alert::test())
        );
    }
    fn one_arrival() -> Claim {
        Claim {
            arrivals: vec![Arrivals {
                account: hotkey_engine::AccountId(1),
                alerts: hotkey_engine::IncomingAlerts {
                    count: 1,
                    newest: hotkey_engine::IncomingAlert {
                        thread_id: hotkey_engine::ThreadId(4),
                        sender: "Ada".into(),
                        subject: "Lunch?".into(),
                    },
                },
            }],
            reminders: Vec::new(),
            failed: false,
        }
    }
    /// A sink with room for a fixed number of tracked alerts.
    struct LedgerSink {
        capacity: u32,
        held: Cell<u32>,
        shown: Cell<u32>,
        fail: bool,
    }
    impl LedgerSink {
        fn with_capacity(capacity: u32, fail: bool) -> Self {
            Self {
                capacity,
                held: Cell::new(0),
                shown: Cell::new(0),
                fail,
            }
        }
    }
    impl NotificationSink for LedgerSink {
        fn reserve(&self) -> bool {
            let room = self.held.get() < self.capacity;
            if room {
                self.held.set(self.held.get() + 1);
            }
            room
        }
        fn release(&self) {
            self.held.set(self.held.get().saturating_sub(1));
        }
        fn show(&self, _: &Alert) -> Result<(), NotificationProblem> {
            self.shown.set(self.shown.get() + 1);
            if self.fail {
                Err(NotificationProblem::PreparationFailed)
            } else {
                Ok(())
            }
        }
    }
    /// Alerts are on; while the claim is pending, a test alert asks for a slot, as
    /// `send_test` does, and one arrival (or none) comes back.
    struct InterloperSource<'a> {
        sink: &'a LedgerSink,
        interloper_got_a_slot: Cell<Option<bool>>,
        arrives: bool,
    }
    impl CycleSource for InterloperSource<'_> {
        fn enabled(&self) -> bool {
            true
        }
        async fn claim(&self, _: i64) -> Claim {
            self.interloper_got_a_slot.set(Some(self.sink.reserve()));
            if self.arrives {
                one_arrival()
            } else {
                Claim::default()
            }
        }
    }
    fn cycle_with_interloper(
        capacity: u32,
        arrives: bool,
        fail: bool,
    ) -> (LedgerSink, Option<bool>, DesktopIntegration) {
        let sink = LedgerSink::with_capacity(capacity, fail);
        let source = InterloperSource {
            sink: &sink,
            interloper_got_a_slot: Cell::new(None),
            arrives,
        };
        let integration = DesktopIntegration::new();
        tauri::async_runtime::block_on(run_cycle(&source, &sink, &integration, &mut None, 0));
        let interloper = source.interloper_got_a_slot.get();
        (sink, interloper, integration)
    }
    #[test]
    fn a_test_alert_cannot_take_the_slot_reserved_for_claimed_mail() {
        // Room for one: the cycle reserves it before claiming, so the test alert asking
        // during the claim is refused and the claimed mail is still shown.
        let (sink, interloper, integration) = cycle_with_interloper(1, true, false);
        assert_eq!(interloper, Some(false));
        assert_eq!(sink.shown.get(), 1);
        assert_eq!(sink.held.get(), 1, "the shown alert keeps its slot");
        assert_eq!(integration.problem(), None);
    }
    #[test]
    fn a_reservation_that_ends_without_a_shown_alert_is_released() {
        let (empty, _, _) = cycle_with_interloper(2, false, false);
        assert_eq!(empty.shown.get(), 0);
        assert_eq!(empty.held.get(), 1, "only the interloper's slot remains");
        let (failed, _, integration) = cycle_with_interloper(2, true, true);
        assert_eq!(failed.shown.get(), 1);
        assert_eq!(failed.held.get(), 1, "the failed alert gave its slot back");
        assert_eq!(
            integration.problem(),
            Some(NotificationProblem::PreparationFailed)
        );
    }
    struct OnlyReminders;
    impl CycleSource for OnlyReminders {
        fn enabled(&self) -> bool {
            true
        }
        async fn claim(&self, _: i64) -> Claim {
            Claim {
                reminders: vec![(hotkey_engine::AccountId(1), 2)],
                ..Claim::default()
            }
        }
    }
    #[test]
    fn due_reminders_alone_produce_one_counted_alert() {
        let sink = FakeSink {
            calls: Cell::new(0),
            fail: false,
        };
        let integration = DesktopIntegration::new();
        let mut last_alert = None;
        tauri::async_runtime::block_on(run_cycle(
            &OnlyReminders,
            &sink,
            &integration,
            &mut last_alert,
            0,
        ));
        assert_eq!(sink.calls.get(), 1);
        assert!(last_alert.is_some());
    }
    struct CapturingSink {
        shown: std::cell::RefCell<Vec<Alert>>,
    }
    impl NotificationSink for CapturingSink {
        fn reserve(&self) -> bool {
            true
        }
        fn release(&self) {}
        fn show(&self, alert: &Alert) -> Result<(), NotificationProblem> {
            self.shown.borrow_mut().push(alert.clone());
            Ok(())
        }
    }
    struct MailAndReminders;
    impl CycleSource for MailAndReminders {
        fn enabled(&self) -> bool {
            true
        }
        async fn claim(&self, _: i64) -> Claim {
            Claim {
                reminders: vec![(hotkey_engine::AccountId(1), 1)],
                ..one_arrival()
            }
        }
    }
    #[test]
    fn a_due_reminder_is_delivered_in_every_cycle_that_also_brings_mail() {
        let sink = CapturingSink {
            shown: std::cell::RefCell::new(Vec::new()),
        };
        let integration = DesktopIntegration::new();
        for _ in 0..3 {
            tauri::async_runtime::block_on(run_cycle(
                &MailAndReminders,
                &sink,
                &integration,
                &mut None,
                0,
            ));
        }
        let shown = sink.shown.borrow();
        assert_eq!(shown.len(), 3);
        assert!(
            shown
                .iter()
                .all(|alert| alert.body == "1 new message · 1 reminder due")
        );
    }
    /// Alerts are off when a cycle begins and on again by the time its claim returns.
    struct SwitchedOnDuringClaim {
        reads: Cell<u32>,
        claims: Cell<u32>,
    }
    impl CycleSource for SwitchedOnDuringClaim {
        fn enabled(&self) -> bool {
            self.reads.set(self.reads.get() + 1);
            self.reads.get() > 1
        }
        async fn claim(&self, _: i64) -> Claim {
            self.claims.set(self.claims.get() + 1);
            one_arrival()
        }
    }
    #[test]
    fn enabling_alerts_during_a_claim_consumes_the_hint_without_breaking_the_interval() {
        let source = SwitchedOnDuringClaim {
            reads: Cell::new(0),
            claims: Cell::new(0),
        };
        let sink = FakeSink {
            calls: Cell::new(0),
            fail: false,
        };
        let integration = DesktopIntegration::new();
        let shown = Instant::now();
        let mut last_alert = Some(shown);
        tauri::async_runtime::block_on(run_cycle(&source, &sink, &integration, &mut last_alert, 0));
        // The cycle began disabled, so it claimed; it then saw alerts on, inside the interval.
        assert_eq!(source.claims.get(), 1);
        assert_eq!(sink.calls.get(), 0);
        assert_eq!(last_alert, Some(shown));
        assert_eq!(integration.problem(), None);
        // The next cycle is enabled and still cooling, so it leaves the queue alone: the
        // dropped hint is not replayed and nothing new is consumed early.
        tauri::async_runtime::block_on(run_cycle(&source, &sink, &integration, &mut last_alert, 0));
        assert_eq!(source.claims.get(), 1);
        assert_eq!(sink.calls.get(), 0);
    }
    struct AlwaysEnabled {
        claims: Cell<u32>,
    }
    impl CycleSource for AlwaysEnabled {
        fn enabled(&self) -> bool {
            true
        }
        async fn claim(&self, _: i64) -> Claim {
            self.claims.set(self.claims.get() + 1);
            Claim::default()
        }
    }
    struct FullSink;
    impl NotificationSink for FullSink {
        fn reserve(&self) -> bool {
            false
        }
        fn release(&self) {}
        fn show(&self, _: &Alert) -> Result<(), NotificationProblem> {
            unreachable!("a full sink is never asked to show")
        }
    }
    #[test]
    fn at_the_tracking_limit_alerts_pause_without_claiming_and_say_so() {
        let source = AlwaysEnabled {
            claims: Cell::new(0),
        };
        let integration = DesktopIntegration::new();
        let mut last_alert = None;
        tauri::async_runtime::block_on(run_cycle(
            &source,
            &FullSink,
            &integration,
            &mut last_alert,
            0,
        ));
        assert_eq!(source.claims.get(), 0);
        assert_eq!(
            integration.problem(),
            Some(NotificationProblem::LimitReached)
        );
    }
    #[test]
    fn markup_in_a_body_is_escaped_for_servers_that_render_it() {
        assert_eq!(
            escape_markup("<a href=\"x\">R&D</a>"),
            "&lt;a href=\"x\"&gt;R&amp;D&lt;/a&gt;"
        );
        assert_eq!(escape_markup("plain subject"), "plain subject");
    }
    #[test]
    fn preparation_failure_is_not_a_delivery_confirmation() {
        let sink = FakeSink {
            calls: Cell::new(0),
            fail: true,
        };
        assert_eq!(
            deliver(true, Some(&Alert::test()), &sink),
            Err(NotificationProblem::PreparationFailed)
        );
    }
}
