//! A fail-closed restart handshake, separate from the ordinary quit timeout.
use hotkey_engine::OutgoingState;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::Duration;
use tauri_specta::Event;
use tokio::sync::oneshot;

#[derive(Default)]
pub struct RestartSafety {
    restarting: AtomicBool,
    active_sends: AtomicU32,
    attempts: AtomicU32,
    acknowledgement: Mutex<Option<(u32, oneshot::Sender<bool>)>>,
}

pub struct RestartAttempt<'a> {
    safety: &'a RestartSafety,
    committed: bool,
}

impl RestartAttempt<'_> {
    pub fn commit(mut self) {
        self.committed = true;
    }
}

impl Drop for RestartAttempt<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.safety.cancel();
        }
    }
}

pub struct SendGuard<'a>(&'a RestartSafety);
impl Drop for SendGuard<'_> {
    fn drop(&mut self) {
        self.0.active_sends.fetch_sub(1, Ordering::SeqCst);
    }
}
impl RestartSafety {
    /// Brackets a transport operation that can create a scheduled send. Existing
    /// provider sends are checked separately in the engine after this counter drains.
    pub fn begin_send(&self) -> Option<SendGuard<'_>> {
        self.active_sends.fetch_add(1, Ordering::SeqCst);
        let guard = SendGuard(self);
        if self.restarting.load(Ordering::SeqCst) {
            drop(guard);
            None
        } else {
            Some(guard)
        }
    }
    fn acknowledge(&self, attempt: u32, saved: bool) {
        let mut acknowledgement = self
            .acknowledgement
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if acknowledgement
            .as_ref()
            .is_some_and(|(waiting, _)| *waiting == attempt)
            && let Some((_, sender)) = acknowledgement.take()
        {
            let _ = sender.send(saved);
        }
    }
    pub fn begin_restart(&self) -> Option<RestartAttempt<'_>> {
        (!self.restarting.swap(true, Ordering::SeqCst)).then(|| RestartAttempt {
            safety: self,
            committed: false,
        })
    }
    fn cancel(&self) {
        self.acknowledgement
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        self.restarting.store(false, Ordering::SeqCst);
    }
    pub fn in_progress(&self) -> bool {
        self.restarting.load(Ordering::SeqCst)
    }
    pub async fn prepare(&self, app: &tauri::AppHandle, mail: &hotkey_mail::MailRuntime) -> bool {
        self.prepare_with(
            |attempt| (UpdateRestartRequested { attempt }).emit(app).is_ok(),
            || async {
                let mut states = Vec::new();
                for account in mail.engine().accounts() {
                    if mail.engine().storage_problem(account.id).ok() != Some(None) {
                        return None;
                    }
                    let entries = mail.engine().outgoing(account.id).await.ok()?;
                    states.extend(entries.into_iter().map(|entry| entry.state));
                }
                Some(states)
            },
            Duration::from_secs(30),
        )
        .await
    }

    async fn prepare_with<F: Future<Output = Option<Vec<OutgoingState>>>>(
        &self,
        request: impl FnOnce(u32) -> bool,
        mut outgoing: impl FnMut() -> F,
        deadline: Duration,
    ) -> bool {
        tokio::time::timeout(deadline, async {
            while self.active_sends.load(Ordering::SeqCst) != 0 {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let attempt = self.attempts.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
            let (sender, receiver) = oneshot::channel();
            *self
                .acknowledgement
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((attempt, sender));
            if !request(attempt) || receiver.await != Ok(true) {
                return false;
            }
            loop {
                let Some(states) = outgoing().await else {
                    return false;
                };
                let mut waiting = false;
                for state in states {
                    match state {
                        OutgoingState::Sending | OutgoingState::Scheduled => waiting = true,
                        OutgoingState::Uncertain | OutgoingState::Failed => return false,
                        OutgoingState::Sent => {}
                    }
                }
                if !waiting {
                    return true;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        })
        .await
        .unwrap_or(false)
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct UpdateRestartRequested {
    pub attempt: u32,
}
impl Event for UpdateRestartRequested {
    const NAME: &'static str = "update-restart-requested";
}

#[tauri::command]
#[specta::specta]
pub fn finish_update_prepare(attempt: u32, saved: bool, safety: tauri::State<'_, RestartSafety>) {
    safety.acknowledge(attempt, saved);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn stale_or_failed_draft_acknowledgements_never_approve_restart() {
        let safety = RestartSafety::default();
        let mut stale = 0;
        for saved in [None, Some(false), Some(true)] {
            let attempt = safety.begin_restart().expect("restart");
            let prepared = safety
                .prepare_with(
                    |id| {
                        safety.acknowledge(stale, true);
                        stale = id;
                        if let Some(value) = saved {
                            safety.acknowledge(id, value);
                        }
                        true
                    },
                    || async { Some(vec![]) },
                    Duration::ZERO,
                )
                .await;
            assert_eq!(prepared, saved == Some(true));
            drop(attempt);
            assert!(safety.begin_send().is_some());
        }
    }

    #[tokio::test]
    async fn unavailable_storage_and_outstanding_mail_block_restart() {
        use OutgoingState::{Failed, Scheduled, Sending, Sent, Uncertain};
        let safety = RestartSafety::default();
        for state in [
            None,
            Some(Failed),
            Some(Uncertain),
            Some(Scheduled),
            Some(Sending),
            Some(Sent),
        ] {
            let attempt = safety.begin_restart().expect("restart");
            let prepared = safety
                .prepare_with(
                    |id| {
                        safety.acknowledge(id, true);
                        true
                    },
                    || std::future::ready(state.map(|value| vec![value])),
                    Duration::ZERO,
                )
                .await;
            assert_eq!(prepared, matches!(state, Some(Sent)));
            drop(attempt);
            assert!(safety.begin_send().is_some());
        }
    }

    #[tokio::test]
    async fn active_send_prevents_draft_handshake() {
        let safety = RestartSafety::default();
        let _send = safety.begin_send().expect("send");
        let attempt = safety.begin_restart().expect("restart");
        assert!(
            !safety
                .prepare_with(
                    |_| panic!("active send"),
                    || async { Some(vec![]) },
                    Duration::ZERO
                )
                .await
        );
        drop(attempt);
        assert!(safety.begin_send().is_some());
    }

    #[test]
    fn abandoned_restart_reopens_sends() {
        let safety = RestartSafety::default();
        {
            let _attempt = safety.begin_restart();
            assert!(safety.begin_send().is_none());
        }
        assert!(safety.begin_send().is_some());
    }
}
