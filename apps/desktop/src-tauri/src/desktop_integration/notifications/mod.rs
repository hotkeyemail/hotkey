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
    fn show(&self, alert: &Alert) -> Result<(), NotificationProblem>;
}
struct NativeSink {
    app: tauri::AppHandle,
    budget: Arc<WaiterBudget>,
}
impl NotificationSink for NativeSink {
    fn show(&self, alert: &Alert) -> Result<(), NotificationProblem> {
        if !self.budget.try_reserve() {
            return Err(NotificationProblem::LimitReached);
        }
        let body = if cfg!(all(unix, not(target_os = "macos"))) {
            escape_markup(&alert.body)
        } else {
            alert.body.clone()
        };
        let shown = self
            .app
            .notification()
            .builder()
            .title(&alert.title)
            .body(body)
            .extra(click::TARGET_KEY, alert.target)
            .show();
        if shown.is_err() {
            self.budget.release();
        }
        shown.map_err(|_| NotificationProblem::PreparationFailed)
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
            let engine = mail.engine();
            let mut last_alert: Option<Instant> = None;
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = stopped.changed() => break,
                    _ = interval.tick() => {},
                }
                let work = async {
                    // While cooling down, leave the hints queued so they join the next
                    // alert. A disabled preference still claims, to discard them.
                    let wanted = preferences.current().mail_notifications;
                    if wanted && sink.budget.exhausted() {
                        // Tracking another alert would add a thread nobody can release, so
                        // alerts pause and the hints stay queued. A click frees a slot.
                        integration.set_problem(Some(NotificationProblem::LimitReached));
                        return;
                    }
                    if wanted && integration.problem() == Some(NotificationProblem::LimitReached) {
                        integration.set_problem(None);
                    }
                    if wanted && cooling(last_alert, Instant::now()) {
                        return;
                    }
                    let mut arrivals = Vec::new();
                    let mut failed = false;
                    // Do not announce mail from before this launch or a long sleep.
                    let since = started.max(now_milliseconds().saturating_sub(15 * 60 * 1000));
                    for account in engine.accounts() {
                        match engine.claim_incoming_alerts(account.id, since).await {
                            Ok(Some(alerts)) => arrivals.push(Arrivals {
                                account: account.id,
                                alerts,
                            }),
                            Ok(None) => {}
                            Err(_) => failed = true,
                        }
                    }
                    // The preference may have been off when this cycle began, which skips
                    // the check above. The claim is already consumed, so mail that would
                    // break the interval is dropped like any other consumed hint.
                    let alert =
                        within_interval(Alert::for_arrivals(&arrivals), last_alert, Instant::now());
                    // Read the preference after claims, so disabling during a slow
                    // database read cannot produce a later alert from that read.
                    let enabled = preferences.current().mail_notifications;
                    if !enabled {
                        integration.set_problem(None);
                    } else if let Err(problem) = deliver(true, alert.as_ref(), &sink) {
                        integration.set_problem(Some(problem));
                    } else {
                        if alert.is_some() {
                            last_alert = Some(Instant::now());
                        }
                        if failed {
                            integration.set_problem(Some(NotificationProblem::QueueUnavailable));
                        } else if alert.is_some()
                            || integration.problem() == Some(NotificationProblem::QueueUnavailable)
                        {
                            integration.set_problem(None);
                        }
                    }
                };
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
        NativeSink {
            app: app.clone(),
            budget: Arc::clone(&self.budget),
        }
        .show(&Alert::test())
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
