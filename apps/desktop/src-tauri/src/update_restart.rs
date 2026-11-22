//! A fail-closed restart handshake, separate from the ordinary quit timeout.
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use tauri_specta::Event;
use tokio::sync::oneshot;

#[derive(Default)]
pub struct RestartSafety {
    restarting: AtomicBool,
    active_sends: AtomicU32,
    attempts: AtomicU32,
    acknowledgement: Mutex<Option<(u32, oneshot::Sender<bool>)>>,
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
    pub fn begin_restart(&self) -> bool {
        !self.restarting.swap(true, Ordering::SeqCst)
    }
    pub fn cancel(&self) {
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
        while self.active_sends.load(Ordering::SeqCst) != 0 {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        let (sender, receiver) = oneshot::channel();
        *self
            .acknowledgement
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((attempt, sender));
        if (UpdateRestartRequested { attempt }).emit(app).is_err() || receiver.await != Ok(true) {
            return false;
        }
        // Scheduled work is already durable, but may become Sending during the scan.
        // Conservatively wait until no scheduled/in-flight work exists. Refused and
        // uncertain sends need recovery and block replacement as well.
        loop {
            let mut waiting = false;
            for account in mail.engine().accounts() {
                if mail.engine().storage_problem(account.id).ok() != Some(None) {
                    return false;
                }
                let Ok(outgoing) = mail.engine().outgoing(account.id).await else {
                    return false;
                };
                for entry in outgoing {
                    use hotkey_engine::OutgoingState;
                    match entry.state {
                        OutgoingState::Sending | OutgoingState::Scheduled => waiting = true,
                        OutgoingState::Uncertain | OutgoingState::Failed => return false,
                        OutgoingState::Sent => {}
                    }
                }
            }
            if !waiting {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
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
    async fn stale_acknowledgement_cannot_approve_later_restart() {
        let safety = RestartSafety::default();
        let (sender, mut receiver) = oneshot::channel();
        *safety.acknowledgement.lock().expect("lock") = Some((2, sender));
        safety.acknowledge(1, true);
        assert!(matches!(
            receiver.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        safety.acknowledge(2, false);
        assert_eq!(receiver.await, Ok(false));
    }

    #[test]
    fn restart_prevents_new_sends_and_failure_reopens_them() {
        let safety = RestartSafety::default();
        let send = safety.begin_send().expect("send");
        assert!(safety.begin_restart());
        assert!(safety.begin_send().is_none());
        assert_eq!(safety.active_sends.load(Ordering::SeqCst), 1);
        drop(send);
        assert_eq!(safety.active_sends.load(Ordering::SeqCst), 0);
        safety.cancel();
        assert!(safety.begin_send().is_some());
    }
}
