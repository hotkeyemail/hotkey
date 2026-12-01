use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use hotkey_engine::AccountId;
use hotkey_mail::PushChannel;
use hotkey_relay_client::RelayEvent;
use tokio::time::{Instant, sleep};

use super::{
    backoff::{Backoff, Jitter},
    ports::{Connector, Mailboxes},
    status::{RelayAccountState, StatusBoard},
};

#[derive(Debug, Clone, Copy)]
pub struct Timings {
    pub renewal: Duration,
    pub backoff_initial: Duration,
    pub backoff_cap: Duration,
}

impl Timings {
    pub const DEFAULT: Self = Self {
        renewal: Duration::from_secs(24 * 60 * 60),
        backoff_initial: Duration::from_secs(1),
        backoff_cap: Duration::from_secs(5 * 60),
    };
}

pub struct AccountChannel {
    pub account: AccountId,
    pub channel: Arc<dyn PushChannel>,
    pub connector: Arc<dyn Connector>,
    pub mailboxes: Arc<dyn Mailboxes>,
    pub jitter: Arc<dyn Jitter>,
    pub status: Arc<StatusBoard>,
    pub timings: Timings,
}

impl AccountChannel {
    pub async fn run(self) {
        let mut backoff = Backoff::new(self.timings.backoff_initial, self.timings.backoff_cap);
        loop {
            self.status
                .set_account(self.account, RelayAccountState::Connecting);
            if self.attempt().await {
                backoff.reset();
            }
            self.status
                .set_account(self.account, RelayAccountState::Retrying);
            sleep(backoff.after_failure(self.jitter.fraction())).await;
        }
    }

    async fn attempt(&self) -> bool {
        let Ok(token) = self.channel.id_token().await else {
            return false;
        };
        let Ok(mut session) = self.connector.connect(token).await else {
            return false;
        };
        let Ok(expires_at) = self.channel.start().await else {
            return false;
        };
        let renewal = sleep(self.renewal_delay(expires_at));
        tokio::pin!(renewal);
        let mut ready = false;
        loop {
            tokio::select! {
                event = session.next_event() => match event {
                    Ok(RelayEvent::Ready) => {
                        ready = true;
                        self.status
                            .set_account(self.account, RelayAccountState::Connected);
                        self.mailboxes.request_sync(self.account).await;
                    }
                    Ok(RelayEvent::Changed) => self.mailboxes.request_sync(self.account).await,
                    Err(_) => return ready,
                },
                () = &mut renewal => match self.channel.start().await {
                    Ok(expires_at) => {
                        renewal.as_mut().reset(Instant::now() + self.renewal_delay(expires_at));
                    }
                    Err(_) => return ready,
                },
            }
        }
    }

    fn renewal_delay(&self, expires_at: SystemTime) -> Duration {
        let remaining = expires_at
            .duration_since(SystemTime::now())
            .unwrap_or_default();
        self.timings
            .renewal
            .min(remaining / 2)
            .max(self.timings.backoff_initial)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use hotkey_relay_client::{ConnectError, SessionEnd};
    use tokio::sync::mpsc;

    use super::*;
    use crate::relay_channel::fakes::{
        FakeChannel, FakeConnector, FakeMailboxes, FixedJitter, SessionHandle, eventually, session,
        within,
    };
    use crate::relay_channel::status::RelayAvailability;

    const ACCOUNT: AccountId = AccountId(7);

    const QUICK: Timings = Timings {
        renewal: Duration::from_secs(3600),
        backoff_initial: Duration::from_millis(5),
        backoff_cap: Duration::from_millis(20),
    };

    struct Harness {
        channel: Arc<FakeChannel>,
        connector: Arc<FakeConnector>,
        started: mpsc::UnboundedReceiver<()>,
        syncs: mpsc::UnboundedReceiver<AccountId>,
        status: Arc<StatusBoard>,
        task: tokio::task::JoinHandle<()>,
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    fn run(
        id_token_failures: usize,
        start_results: &[bool],
        script: Vec<Result<crate::relay_channel::fakes::FakeSession, ConnectError>>,
        timings: Timings,
    ) -> Harness {
        let (channel, started) = FakeChannel::new(id_token_failures, start_results);
        let connector = FakeConnector::new(script);
        let (mailboxes, syncs) = FakeMailboxes::new(Some(Arc::clone(&channel)));
        let status = StatusBoard::new(RelayAvailability::On);
        let task = tokio::spawn(
            AccountChannel {
                account: ACCOUNT,
                channel: channel.clone(),
                connector: connector.clone(),
                mailboxes,
                jitter: Arc::new(FixedJitter(0.0)),
                status: Arc::clone(&status),
                timings,
            }
            .run(),
        );
        Harness {
            channel,
            connector,
            started,
            syncs,
            status,
            task,
        }
    }

    fn state(harness: &Harness) -> Option<RelayAccountState> {
        harness
            .status
            .snapshot()
            .accounts
            .first()
            .map(|entry| entry.state)
    }

    fn send(handle: &SessionHandle, event: Result<RelayEvent, SessionEnd>) {
        handle.events.send(event).expect("the session is open");
    }

    #[tokio::test]
    async fn the_watch_is_registered_once_connected_and_ready_and_changed_request_syncs() {
        let (open, handle) = session();
        let mut harness = run(0, &[], vec![Ok(open)], QUICK);

        send(&handle, Ok(RelayEvent::Ready));
        send(&handle, Ok(RelayEvent::Changed));

        assert_eq!(within(&mut harness.syncs).await, ACCOUNT);
        assert_eq!(within(&mut harness.syncs).await, ACCOUNT);
        within(&mut harness.started).await;
        assert_eq!(harness.channel.starts.load(Ordering::SeqCst), 1);
        assert_eq!(harness.connector.connects.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_lost_session_reconnects_and_reconciles_without_waiting_for_a_hint() {
        let (first, first_handle) = session();
        let (second, second_handle) = session();
        let mut harness = run(0, &[], vec![Ok(first), Ok(second)], QUICK);

        send(&first_handle, Ok(RelayEvent::Ready));
        send(&first_handle, Err(SessionEnd::HeartbeatLost));
        assert_eq!(within(&mut harness.syncs).await, ACCOUNT);

        send(&second_handle, Ok(RelayEvent::Ready));
        assert_eq!(within(&mut harness.syncs).await, ACCOUNT);
        assert_eq!(harness.connector.connects.load(Ordering::SeqCst), 2);
        assert!(first_handle.dropped.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn failed_attempts_are_retried_until_one_connects() {
        let (open, handle) = session();
        let mut harness = run(
            1,
            &[],
            vec![
                Err(ConnectError::Unavailable),
                Err(ConnectError::Rejected),
                Ok(open),
            ],
            QUICK,
        );

        send(&handle, Ok(RelayEvent::Ready));
        assert_eq!(within(&mut harness.syncs).await, ACCOUNT);
        assert_eq!(harness.channel.id_tokens.load(Ordering::SeqCst), 4);
        assert_eq!(harness.connector.connects.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn a_failed_watch_registration_drops_the_session_and_retries() {
        let (first, first_handle) = session();
        let (second, second_handle) = session();
        let mut harness = run(0, &[false], vec![Ok(first), Ok(second)], QUICK);

        send(&second_handle, Ok(RelayEvent::Ready));
        assert_eq!(within(&mut harness.syncs).await, ACCOUNT);
        assert!(first_handle.dropped.load(Ordering::SeqCst));
        assert_eq!(harness.channel.starts.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn the_watch_is_renewed_while_the_session_stays_open() {
        let (open, _handle) = session();
        let timings = Timings {
            renewal: Duration::from_millis(30),
            ..QUICK
        };
        let mut harness = run(0, &[], vec![Ok(open)], timings);

        for _ in 0..3 {
            within(&mut harness.started).await;
        }
        assert_eq!(harness.connector.connects.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_failed_renewal_reconnects_instead_of_leaving_the_watch_to_lapse() {
        let (first, first_handle) = session();
        let (second, _second_handle) = session();
        let timings = Timings {
            renewal: Duration::from_millis(30),
            ..QUICK
        };
        let harness = run(0, &[true, false], vec![Ok(first), Ok(second)], timings);

        eventually(|| harness.connector.connects.load(Ordering::SeqCst) == 2).await;
        assert!(first_handle.dropped.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn the_published_state_follows_the_attempt() {
        let (open, handle) = session();
        let mut harness = run(0, &[], vec![Ok(open)], QUICK);

        eventually(|| state(&harness) == Some(RelayAccountState::Connecting)).await;
        send(&handle, Ok(RelayEvent::Ready));
        within(&mut harness.syncs).await;
        assert_eq!(state(&harness), Some(RelayAccountState::Connected));

        send(&handle, Err(SessionEnd::Closed));
        eventually(|| state(&harness) == Some(RelayAccountState::Retrying)).await;
    }
}
