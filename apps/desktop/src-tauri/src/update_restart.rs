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

/// The one restart in progress, which keeps new sends refused while it lives.
///
/// Dropping it reopens sends unless it was committed.
#[must_use = "dropping the attempt reopens sends unless installation committed"]
pub struct RestartAttempt<'a> {
    safety: &'a RestartSafety,
    committed: bool,
}

impl RestartAttempt<'_> {
    /// Keeps sends refused for the rest of the process.
    ///
    /// For an installation that finished, or one left running at shutdown.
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

/// One admitted send, which a restart waits for before it asks to save drafts.
#[must_use = "hold the guard through send submission"]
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
    /// Refuses new sends and returns the attempt that holds them refused.
    ///
    /// Returns `None` while another attempt holds them.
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
}

impl RestartAttempt<'_> {
    /// Saves drafts and drains sends, returning the attempt if mail is safe to leave.
    ///
    /// Returns `None` and reopens sends when `request` cannot ask the webview to
    /// save, the save is not acknowledged, mail storage has a problem, `outgoing`
    /// fails, a send is failed or uncertain, or preparation exceeds 30 seconds.
    /// Dropping the future reopens sends too.
    pub async fn prepare<O: Future<Output = Option<Vec<OutgoingState>>>>(
        self,
        request: impl FnOnce(u32) -> bool,
        engine: &hotkey_engine::Engine,
        mut outgoing: impl FnMut(hotkey_engine::AccountId) -> O,
    ) -> Option<Self> {
        let safety = self.safety;
        let prepared = tokio::time::timeout(Duration::from_secs(30), async {
            while safety.active_sends.load(Ordering::SeqCst) != 0 {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let attempt = safety
                .attempts
                .fetch_add(1, Ordering::SeqCst)
                .wrapping_add(1);
            let (sender, receiver) = oneshot::channel();
            *safety
                .acknowledgement
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((attempt, sender));
            if !request(attempt) || receiver.await != Ok(true) {
                return false;
            }
            loop {
                let mut waiting = false;
                for account in engine.accounts() {
                    if engine.storage_problem(account.id).ok() != Some(None) {
                        return false;
                    }
                    let Some(states) = outgoing(account.id).await else {
                        return false;
                    };
                    for state in states {
                        match state {
                            OutgoingState::Sending | OutgoingState::Scheduled => waiting = true,
                            OutgoingState::Uncertain | OutgoingState::Failed => return false,
                            OutgoingState::Sent => {}
                        }
                    }
                }
                if !waiting {
                    return true;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        })
        .await
        .unwrap_or(false);
        prepared.then_some(self)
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
    #[tokio::test(start_paused = true)]
    async fn stale_or_failed_draft_acknowledgements_never_approve_restart() {
        let safety = RestartSafety::default();
        let mut stale = 0;
        for saved in [None, Some(false), Some(true)] {
            let attempt = safety.begin_restart().expect("restart");
            let prepared = attempt
                .prepare(
                    |id| {
                        safety.acknowledge(stale, true);
                        stale = id;
                        if let Some(value) = saved {
                            safety.acknowledge(id, value);
                        }
                        true
                    },
                    &hotkey_engine::Engine::new(Default::default()),
                    |_| std::future::ready(Some(vec![])),
                )
                .await;
            assert_eq!(prepared.is_some(), saved == Some(true));
            assert_eq!(safety.begin_send().is_none(), saved == Some(true));
            drop(prepared);
            assert!(safety.begin_send().is_some());
        }
    }

    #[tokio::test]
    async fn failed_storage_blocks_even_an_empty_outbox() {
        use hotkey_engine::{AccountId, AccountProfile, Capabilities, StorageProblem};
        let mail = crate::test_mail::engine_with_mail(&[])
            .await
            .expect("fixture");
        std::fs::create_dir_all(&mail.directory).expect("directory");
        std::fs::write(mail.directory.join("1"), []).expect("obstruct account directory");
        let account = AccountId(1);
        let profile = AccountProfile {
            label: "Test".into(),
            provider_label: "Test".into(),
            capabilities: Capabilities {
                read_inbox: true,
                organize: true,
                multi_membership: true,
            },
            address: None,
        };
        assert!(mail.engine.open_account(account, profile).await.is_err());
        assert_eq!(
            mail.engine.storage_problem(account),
            Ok(Some(StorageProblem::Unavailable))
        );
        let safety = RestartSafety::default();
        let attempt = safety.begin_restart().expect("restart");
        assert!(
            attempt
                .prepare(
                    |id| {
                        safety.acknowledge(id, true);
                        true
                    },
                    &mail.engine,
                    |_| -> std::future::Ready<_> { panic!("unavailable storage") }
                )
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn unresolved_mail_blocks_immediately_but_active_mail_can_drain_or_time_out() {
        use OutgoingState::{Failed, Scheduled, Sending, Sent, Uncertain};
        let mail = crate::test_mail::engine_with_mail(&[(1, 0)])
            .await
            .expect("fixture");
        tokio::time::pause();
        let safety = RestartSafety::default();
        let approve = |id| {
            safety.acknowledge(id, true);
            true
        };
        for state in [None, Some(Failed), Some(Uncertain)] {
            let attempt = safety.begin_restart().expect("restart");
            let start = tokio::time::Instant::now();
            assert!(
                attempt
                    .prepare(approve, &mail.engine, |_| std::future::ready(
                        state.map(|value| vec![value])
                    ))
                    .await
                    .is_none()
            );
            assert_eq!(start.elapsed(), Duration::ZERO);
        }
        for state in [Scheduled, Sending] {
            let attempt = safety.begin_restart().expect("restart");
            let start = tokio::time::Instant::now();
            let mut next = state;
            assert!(
                attempt
                    .prepare(approve, &mail.engine, |_| std::future::ready(Some(vec![
                        std::mem::replace(&mut next, Sent)
                    ])))
                    .await
                    .is_some()
            );
            assert!((200..=201).contains(&start.elapsed().as_millis()));
            let attempt = safety.begin_restart().expect("restart");
            let start = tokio::time::Instant::now();
            assert!(
                attempt
                    .prepare(approve, &mail.engine, |_| std::future::ready(Some(vec![
                        state
                    ])))
                    .await
                    .is_none()
            );
            assert!((30000..=30001).contains(&start.elapsed().as_millis()));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn active_send_prevents_draft_handshake() {
        let safety = RestartSafety::default();
        let _send = safety.begin_send().expect("send");
        let attempt = safety.begin_restart().expect("restart");
        assert!(
            attempt
                .prepare(
                    |_| panic!("active send"),
                    &hotkey_engine::Engine::new(Default::default()),
                    |_| std::future::ready(Some(vec![]))
                )
                .await
                .is_none()
        );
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
