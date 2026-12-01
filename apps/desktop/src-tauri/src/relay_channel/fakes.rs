use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime},
};

use hotkey_engine::{AccountId, provider::ProviderError};
use hotkey_mail::{ProviderFuture, PushChannel};
use hotkey_relay_client::{ConnectError, RelayEvent, SessionEnd};
use tokio::sync::mpsc;

use super::{
    backoff::Jitter,
    ports::{Connector, Mailboxes, PortFuture, SessionPort},
};

pub struct FixedJitter(pub f64);

impl Jitter for FixedJitter {
    fn fraction(&self) -> f64 {
        self.0
    }
}

pub struct FakeChannel {
    pub id_tokens: AtomicUsize,
    pub starts: AtomicUsize,
    id_token_failures: AtomicUsize,
    start_results: Mutex<VecDeque<bool>>,
    started: mpsc::UnboundedSender<()>,
}

impl FakeChannel {
    pub fn new(
        id_token_failures: usize,
        start_results: &[bool],
    ) -> (Arc<Self>, mpsc::UnboundedReceiver<()>) {
        let (started, receiver) = mpsc::unbounded_channel();
        let channel = Arc::new(Self {
            id_tokens: AtomicUsize::new(0),
            starts: AtomicUsize::new(0),
            id_token_failures: AtomicUsize::new(id_token_failures),
            start_results: Mutex::new(start_results.iter().copied().collect()),
            started,
        });
        (channel, receiver)
    }
}

impl PushChannel for FakeChannel {
    fn id_token(&self) -> ProviderFuture<'_, Result<String, ProviderError>> {
        Box::pin(async move {
            self.id_tokens.fetch_add(1, Ordering::SeqCst);
            let failing = self
                .id_token_failures
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                    left.checked_sub(1)
                })
                .is_ok();
            if failing {
                Err(ProviderError::Temporary)
            } else {
                Ok("identity".to_owned())
            }
        })
    }

    fn start(&self) -> ProviderFuture<'_, Result<SystemTime, ProviderError>> {
        Box::pin(async move {
            self.starts.fetch_add(1, Ordering::SeqCst);
            let succeeds = self
                .start_results
                .lock()
                .ok()
                .and_then(|mut results| results.pop_front())
                .unwrap_or(true);
            if !succeeds {
                return Err(ProviderError::Temporary);
            }
            let _ = self.started.send(());
            Ok(SystemTime::now() + Duration::from_secs(3600))
        })
    }

    fn stop(&self) -> ProviderFuture<'_, Result<(), ProviderError>> {
        Box::pin(async { Ok(()) })
    }
}

pub struct FakeSession {
    events: mpsc::UnboundedReceiver<Result<RelayEvent, SessionEnd>>,
    dropped: Arc<AtomicBool>,
}

impl Drop for FakeSession {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

impl SessionPort for FakeSession {
    fn next_event(&mut self) -> PortFuture<'_, Result<RelayEvent, SessionEnd>> {
        Box::pin(async move { self.events.recv().await.unwrap_or(Err(SessionEnd::Closed)) })
    }
}

pub struct SessionHandle {
    pub events: mpsc::UnboundedSender<Result<RelayEvent, SessionEnd>>,
    pub dropped: Arc<AtomicBool>,
}

pub fn session() -> (FakeSession, SessionHandle) {
    let (sender, events) = mpsc::unbounded_channel();
    let dropped = Arc::new(AtomicBool::new(false));
    (
        FakeSession {
            events,
            dropped: Arc::clone(&dropped),
        },
        SessionHandle {
            events: sender,
            dropped,
        },
    )
}

pub struct FakeConnector {
    pub connects: AtomicUsize,
    script: Mutex<VecDeque<Result<FakeSession, ConnectError>>>,
}

impl FakeConnector {
    pub fn new(script: Vec<Result<FakeSession, ConnectError>>) -> Arc<Self> {
        Arc::new(Self {
            connects: AtomicUsize::new(0),
            script: Mutex::new(script.into()),
        })
    }
}

impl Connector for FakeConnector {
    fn connect(
        &self,
        id_token: String,
    ) -> PortFuture<'_, Result<Box<dyn SessionPort>, ConnectError>> {
        Box::pin(async move {
            assert_eq!(id_token, "identity");
            self.connects.fetch_add(1, Ordering::SeqCst);
            let next = self
                .script
                .lock()
                .ok()
                .and_then(|mut script| script.pop_front());
            match next {
                Some(Ok(session)) => Ok(Box::new(session) as Box<dyn SessionPort>),
                Some(Err(error)) => Err(error),
                None => Err(ConnectError::Unavailable),
            }
        })
    }
}

pub struct FakeMailboxes {
    channel: Option<Arc<FakeChannel>>,
    syncs: mpsc::UnboundedSender<AccountId>,
}

impl FakeMailboxes {
    pub fn new(
        channel: Option<Arc<FakeChannel>>,
    ) -> (Arc<Self>, mpsc::UnboundedReceiver<AccountId>) {
        let (syncs, receiver) = mpsc::unbounded_channel();
        (Arc::new(Self { channel, syncs }), receiver)
    }
}

impl Mailboxes for FakeMailboxes {
    fn push_channel(&self, _account: AccountId) -> Option<Arc<dyn PushChannel>> {
        self.channel
            .clone()
            .map(|channel| channel as Arc<dyn PushChannel>)
    }

    fn request_sync(&self, account: AccountId) -> PortFuture<'_, ()> {
        Box::pin(async move {
            let _ = self.syncs.send(account);
        })
    }
}

pub async fn within<T>(receiver: &mut mpsc::UnboundedReceiver<T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), receiver.recv())
        .await
        .expect("an event within five seconds")
        .expect("the sender is still open")
}

pub async fn eventually(condition: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the condition became true within five seconds");
}
