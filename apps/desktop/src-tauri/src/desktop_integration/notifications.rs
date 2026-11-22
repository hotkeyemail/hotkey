//! One cancellable poller coalesces durable incremental-arrival hints into generic
//! alerts. A consumed hint is never retried as if OS delivery were transactional.
use super::{DesktopIntegration, NotificationProblem, PreferencesStore};
use hotkey_mail::MailRuntime;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri_plugin_notification::NotificationExt;

trait NotificationSink {
    fn prepare(&self) -> Result<(), NotificationProblem>;
}
struct NativeSink(tauri::AppHandle);
impl NotificationSink for NativeSink {
    fn prepare(&self) -> Result<(), NotificationProblem> {
        // No action listener: the plugin otherwise creates an unbounded waiting
        // thread per notification on macOS. Click navigation needs a bounded API.
        self.0
            .notification()
            .builder()
            .title("Hotkey")
            .body("New mail is available.")
            .show()
            .map_err(|_| NotificationProblem::PreparationFailed)
    }
}

fn deliver(
    enabled: bool,
    claimed: bool,
    sink: &impl NotificationSink,
) -> Result<(), NotificationProblem> {
    if enabled && claimed {
        sink.prepare()?;
    }
    Ok(())
}

pub struct NotificationWorker {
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
        let task = tauri::async_runtime::spawn(async move {
            let sink = NativeSink(app);
            let engine = mail.engine();
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = stopped.changed() => break,
                    _ = interval.tick() => {},
                }
                let work = async {
                    let mut claimed = false;
                    let mut failed = false;
                    // Do not announce mail from before this launch or a long sleep.
                    let since = started.max(now_milliseconds().saturating_sub(15 * 60 * 1000));
                    for account in engine.accounts() {
                        match engine.claim_incoming_alerts(account.id, since).await {
                            Ok(found) => claimed |= found.is_some(),
                            Err(_) => failed = true,
                        }
                    }
                    // Read the preference after claims, so disabling during a slow
                    // database read cannot produce a later alert from that read.
                    let enabled = preferences.current().mail_notifications;
                    if !enabled {
                        integration.set_problem(None);
                    } else if let Err(problem) = deliver(true, claimed, &sink) {
                        integration.set_problem(Some(problem));
                    } else if failed {
                        integration.set_problem(Some(NotificationProblem::QueueUnavailable));
                    } else if claimed
                        || integration.problem() == Some(NotificationProblem::QueueUnavailable)
                    {
                        integration.set_problem(None);
                    }
                };
                tokio::select! {
                    _ = stopped.changed() => break,
                    _ = work => {},
                }
            }
        });
        Self {
            stop,
            task: Mutex::new(Some(task)),
        }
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
        fn prepare(&self) -> Result<(), NotificationProblem> {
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
        assert_eq!(deliver(false, true, &sink), Ok(()));
        assert_eq!(deliver(true, false, &sink), Ok(()));
        assert_eq!(sink.calls.get(), 0);
        assert_eq!(deliver(true, true, &sink), Ok(()));
        assert_eq!(sink.calls.get(), 1);
    }
    #[test]
    fn preparation_failure_is_not_a_delivery_confirmation() {
        let sink = FakeSink {
            calls: Cell::new(0),
            fail: true,
        };
        assert_eq!(
            deliver(true, true, &sink),
            Err(NotificationProblem::PreparationFailed)
        );
    }
}
