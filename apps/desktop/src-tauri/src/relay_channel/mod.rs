mod account;
mod backoff;
#[cfg(test)]
mod fakes;
mod ports;
mod status;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::Duration,
};

use hotkey_engine::{AccountId, account::Authentication};
use hotkey_mail::{MailRuntime, StatusSnapshot};
use hotkey_relay_client::RelayEndpoint;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::async_runtime::JoinHandle;
use tokio::sync::watch;

pub use self::status::RelaySnapshot;
use self::{
    account::{AccountChannel, Timings},
    backoff::{Jitter, RandomJitter},
    ports::{Connector, Mailboxes, RelayConnector, RuntimeMailboxes},
    status::{RelayAccountState, RelayAvailability, StatusBoard},
};

const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct RelayStatusChanged;

impl tauri_specta::Event for RelayStatusChanged {
    const NAME: &'static str = "relay-status-changed";
}

pub struct RelayChannel {
    board: Arc<StatusBoard>,
    enabled: watch::Sender<bool>,
    supervisor: Mutex<Option<JoinHandle<()>>>,
}

fn availability(enabled: bool) -> RelayAvailability {
    if enabled {
        RelayAvailability::On
    } else {
        RelayAvailability::Off
    }
}

impl RelayChannel {
    pub fn from_environment(mail: &Arc<MailRuntime>, enabled: bool) -> Self {
        let endpoint =
            hotkey_mail::relay_url_from_environment().and_then(|url| RelayEndpoint::parse(&url));
        match endpoint {
            Some(endpoint) => Self::start(
                mail.accounts().status().subscribe(),
                Arc::new(RelayConnector::new(endpoint, HEARTBEAT_TIMEOUT)),
                Arc::new(RuntimeMailboxes::new(Arc::clone(mail))),
                Timings::DEFAULT,
                enabled,
            ),
            None => Self::unconfigured(),
        }
    }

    fn unconfigured() -> Self {
        Self {
            board: StatusBoard::new(RelayAvailability::NotConfigured),
            enabled: watch::channel(false).0,
            supervisor: Mutex::new(None),
        }
    }

    fn start(
        statuses: watch::Receiver<StatusSnapshot>,
        connector: Arc<dyn Connector>,
        mailboxes: Arc<dyn Mailboxes>,
        timings: Timings,
        enabled: bool,
    ) -> Self {
        let board = StatusBoard::new(availability(enabled));
        let (enabled, enabled_changes) = watch::channel(enabled);
        let supervisor = tauri::async_runtime::spawn(supervise(Supervision {
            statuses,
            enabled: enabled_changes,
            connector,
            mailboxes,
            jitter: Arc::new(RandomJitter),
            board: Arc::clone(&board),
            timings,
        }));
        Self {
            board,
            enabled,
            supervisor: Mutex::new(Some(supervisor)),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        if self.board.snapshot().availability == RelayAvailability::NotConfigured {
            return;
        }
        self.board.set_availability(availability(enabled));
        self.enabled.send_if_modified(|current| {
            let changed = *current != enabled;
            *current = enabled;
            changed
        });
    }

    pub fn snapshot(&self) -> RelaySnapshot {
        self.board.snapshot()
    }

    pub fn subscribe(&self) -> watch::Receiver<RelaySnapshot> {
        self.board.subscribe()
    }

    pub async fn shutdown(&self) {
        let supervisor = self
            .supervisor
            .lock()
            .ok()
            .and_then(|mut supervisor| supervisor.take());
        if let Some(supervisor) = supervisor {
            supervisor.abort();
            let _ = supervisor.await;
        }
    }
}

pub fn forward_relay_status(app: tauri::AppHandle, relay: &RelayChannel) {
    use tauri_specta::Event;
    let mut changes = relay.subscribe();
    tauri::async_runtime::spawn(async move {
        while changes.changed().await.is_ok() {
            let _ = RelayStatusChanged.emit(&app);
        }
    });
}

#[tauri::command]
#[specta::specta]
pub fn relay_status(relay: tauri::State<'_, RelayChannel>) -> RelaySnapshot {
    relay.snapshot()
}

struct Running {
    tasks: BTreeMap<AccountId, Option<JoinHandle<()>>>,
    board: Arc<StatusBoard>,
}

impl Running {
    fn stop(&mut self, account: AccountId) {
        if let Some(Some(task)) = self.tasks.remove(&account) {
            task.abort();
        }
        self.board.remove_account(account);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        for task in self.tasks.values().flatten() {
            task.abort();
        }
    }
}

fn authenticated(snapshot: &StatusSnapshot) -> BTreeSet<AccountId> {
    snapshot
        .accounts
        .iter()
        .filter(|status| status.authentication == Authentication::Authenticated)
        .map(|status| status.id)
        .collect()
}

struct Plan {
    start: Vec<AccountId>,
    stop: Vec<AccountId>,
}

fn plan(running: &BTreeSet<AccountId>, wanted: &BTreeSet<AccountId>) -> Plan {
    Plan {
        start: wanted.difference(running).copied().collect(),
        stop: running.difference(wanted).copied().collect(),
    }
}

struct Supervision {
    statuses: watch::Receiver<StatusSnapshot>,
    enabled: watch::Receiver<bool>,
    connector: Arc<dyn Connector>,
    mailboxes: Arc<dyn Mailboxes>,
    jitter: Arc<dyn Jitter>,
    board: Arc<StatusBoard>,
    timings: Timings,
}

async fn supervise(mut supervision: Supervision) {
    let mut running = Running {
        tasks: BTreeMap::new(),
        board: Arc::clone(&supervision.board),
    };
    loop {
        let wanted = if *supervision.enabled.borrow_and_update() {
            authenticated(&supervision.statuses.borrow_and_update())
        } else {
            BTreeSet::new()
        };
        let current: BTreeSet<AccountId> = running.tasks.keys().copied().collect();
        let Plan { start, stop } = plan(&current, &wanted);
        for account in stop {
            running.stop(account);
        }
        for account in start {
            let Some(channel) = supervision.mailboxes.push_channel(account) else {
                supervision
                    .board
                    .set_account(account, RelayAccountState::Unavailable);
                running.tasks.insert(account, None);
                continue;
            };
            let task = AccountChannel {
                account,
                channel,
                connector: Arc::clone(&supervision.connector),
                mailboxes: Arc::clone(&supervision.mailboxes),
                jitter: Arc::clone(&supervision.jitter),
                status: Arc::clone(&supervision.board),
                timings: supervision.timings,
            };
            running
                .tasks
                .insert(account, Some(tauri::async_runtime::spawn(task.run())));
        }
        tokio::select! {
            changed = supervision.statuses.changed() => if changed.is_err() { return },
            changed = supervision.enabled.changed() => if changed.is_err() { return },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use hotkey_engine::account::{AccountStatus, Connection};
    use hotkey_relay_client::RelayEvent;

    use super::*;
    use crate::relay_channel::fakes::{
        FakeChannel, FakeConnector, FakeMailboxes, eventually, session, within,
    };

    fn status(id: u32, authentication: Authentication) -> AccountStatus {
        AccountStatus {
            id: AccountId(id),
            email: String::new(),
            authentication,
            connection: Connection::Checking,
            sync_failed: false,
            sync_activity: None,
            last_synced_at: None,
            remote_revocation_pending: false,
        }
    }

    fn snapshot(revision: u64, accounts: Vec<AccountStatus>) -> StatusSnapshot {
        StatusSnapshot {
            revision,
            accounts,
            presentations: Vec::new(),
            new_account_attempt_active: false,
        }
    }

    const QUICK: Timings = Timings {
        renewal: Duration::from_secs(3600),
        backoff_initial: Duration::from_millis(5),
        backoff_cap: Duration::from_millis(20),
    };

    fn ids(values: &[u32]) -> BTreeSet<AccountId> {
        values.iter().copied().map(AccountId).collect()
    }

    #[test]
    fn the_plan_starts_new_accounts_and_stops_those_that_left() {
        let Plan { start, stop } = plan(&ids(&[1, 2]), &ids(&[2, 3]));
        assert_eq!(start, [AccountId(3)]);
        assert_eq!(stop, [AccountId(1)]);
        let Plan { start, stop } = plan(&ids(&[2]), &ids(&[2]));
        assert!(start.is_empty() && stop.is_empty());
    }

    #[test]
    fn only_authenticated_accounts_are_wanted() {
        let accounts = vec![
            status(1, Authentication::Authenticated),
            status(2, Authentication::ReconnectRequired),
            status(3, Authentication::Disconnected),
            status(4, Authentication::CredentialsUnavailable),
            status(5, Authentication::Authenticated),
        ];
        assert_eq!(authenticated(&snapshot(1, accounts)), ids(&[1, 5]));
    }

    #[tokio::test]
    async fn an_account_gets_a_channel_while_authenticated_and_loses_it_when_it_leaves() {
        let (open, handle) = session();
        let (channel, _started) = FakeChannel::new(0, &[]);
        let connector = FakeConnector::new(vec![Ok(open)]);
        let (mailboxes, mut syncs) = FakeMailboxes::new(Some(channel));
        let (sender, statuses) = watch::channel(snapshot(
            1,
            vec![
                status(1, Authentication::Authenticated),
                status(2, Authentication::ReconnectRequired),
            ],
        ));
        let relay = RelayChannel::start(statuses, connector.clone(), mailboxes, QUICK, true);

        handle
            .events
            .send(Ok(RelayEvent::Ready))
            .expect("the session is open");
        assert_eq!(within(&mut syncs).await, AccountId(1));
        assert_eq!(connector.connects.load(Ordering::SeqCst), 1);

        sender
            .send(snapshot(
                2,
                vec![status(1, Authentication::ReconnectRequired)],
            ))
            .expect("the supervisor is listening");
        eventually(|| handle.dropped.load(Ordering::SeqCst)).await;
        relay.shutdown().await;
    }

    #[tokio::test]
    async fn an_account_without_a_push_channel_is_left_to_polling() {
        let connector = FakeConnector::new(Vec::new());
        let (mailboxes, _syncs) = FakeMailboxes::new(None);
        let (_sender, statuses) =
            watch::channel(snapshot(1, vec![status(1, Authentication::Authenticated)]));
        let relay = RelayChannel::start(statuses, connector.clone(), mailboxes, QUICK, true);

        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(connector.connects.load(Ordering::SeqCst), 0);
        relay.shutdown().await;
    }

    #[tokio::test]
    async fn shutdown_ends_every_account_session() {
        let (open, handle) = session();
        let (channel, mut started) = FakeChannel::new(0, &[]);
        let connector = FakeConnector::new(vec![Ok(open)]);
        let (mailboxes, _syncs) = FakeMailboxes::new(Some(channel));
        let (_sender, statuses) =
            watch::channel(snapshot(1, vec![status(1, Authentication::Authenticated)]));
        let relay = RelayChannel::start(statuses, connector, mailboxes, QUICK, true);

        within(&mut started).await;
        relay.shutdown().await;
        eventually(|| handle.dropped.load(Ordering::SeqCst)).await;
    }

    #[tokio::test]
    async fn turning_the_relay_off_drops_sessions_and_on_again_reconnects() {
        let (first, first_handle) = session();
        let (second, second_handle) = session();
        let (channel, _started) = FakeChannel::new(0, &[]);
        let connector = FakeConnector::new(vec![Ok(first), Ok(second)]);
        let (mailboxes, mut syncs) = FakeMailboxes::new(Some(channel));
        let (_sender, statuses) =
            watch::channel(snapshot(1, vec![status(1, Authentication::Authenticated)]));
        let relay = RelayChannel::start(statuses, connector.clone(), mailboxes, QUICK, true);
        first_handle
            .events
            .send(Ok(RelayEvent::Ready))
            .expect("the session is open");
        within(&mut syncs).await;
        assert_eq!(relay.snapshot().availability, RelayAvailability::On);
        assert_eq!(relay.snapshot().accounts.len(), 1);

        relay.set_enabled(false);
        eventually(|| first_handle.dropped.load(Ordering::SeqCst)).await;
        assert_eq!(relay.snapshot().availability, RelayAvailability::Off);
        assert!(relay.snapshot().accounts.is_empty());

        relay.set_enabled(true);
        second_handle
            .events
            .send(Ok(RelayEvent::Ready))
            .expect("the session is open");
        within(&mut syncs).await;
        assert_eq!(connector.connects.load(Ordering::SeqCst), 2);
        relay.shutdown().await;
    }

    #[tokio::test]
    async fn a_relay_that_starts_off_connects_nothing_until_enabled() {
        let (open, _handle) = session();
        let (channel, _started) = FakeChannel::new(0, &[]);
        let connector = FakeConnector::new(vec![Ok(open)]);
        let (mailboxes, _syncs) = FakeMailboxes::new(Some(channel));
        let (_sender, statuses) =
            watch::channel(snapshot(1, vec![status(1, Authentication::Authenticated)]));
        let relay = RelayChannel::start(statuses, connector.clone(), mailboxes, QUICK, false);

        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(connector.connects.load(Ordering::SeqCst), 0);
        assert_eq!(relay.snapshot().availability, RelayAvailability::Off);

        relay.set_enabled(true);
        eventually(|| connector.connects.load(Ordering::SeqCst) == 1).await;
        relay.shutdown().await;
    }

    #[tokio::test]
    async fn an_account_without_a_push_channel_is_reported_unavailable_until_it_leaves() {
        let connector = FakeConnector::new(Vec::new());
        let (mailboxes, _syncs) = FakeMailboxes::new(None);
        let (sender, statuses) =
            watch::channel(snapshot(1, vec![status(1, Authentication::Authenticated)]));
        let relay = RelayChannel::start(statuses, connector, mailboxes, QUICK, true);

        eventually(|| {
            relay.snapshot().accounts.first().map(|entry| entry.state)
                == Some(RelayAccountState::Unavailable)
        })
        .await;
        sender
            .send(snapshot(2, Vec::new()))
            .expect("the supervisor is listening");
        eventually(|| relay.snapshot().accounts.is_empty()).await;
        relay.shutdown().await;
    }

    #[test]
    fn a_build_without_a_relay_ignores_the_setting() {
        let relay = RelayChannel::unconfigured();
        relay.set_enabled(true);
        assert_eq!(
            relay.snapshot(),
            RelaySnapshot {
                availability: RelayAvailability::NotConfigured,
                accounts: Vec::new(),
            }
        );
    }
}
