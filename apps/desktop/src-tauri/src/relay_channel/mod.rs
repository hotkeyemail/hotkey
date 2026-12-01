mod account;
mod backoff;
#[cfg(test)]
mod fakes;
mod ports;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::Duration,
};

use hotkey_engine::{AccountId, account::Authentication};
use hotkey_mail::{MailRuntime, StatusSnapshot};
use hotkey_relay_client::RelayEndpoint;
use tauri::async_runtime::JoinHandle;
use tokio::sync::watch;

use self::{
    account::{AccountChannel, Timings},
    backoff::{Jitter, RandomJitter},
    ports::{Connector, Mailboxes, RelayConnector, RuntimeMailboxes},
};

const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(20);

pub struct RelayChannel {
    supervisor: Mutex<Option<JoinHandle<()>>>,
}

impl RelayChannel {
    pub fn from_environment(mail: &Arc<MailRuntime>) -> Option<Self> {
        let endpoint = RelayEndpoint::parse(&hotkey_mail::relay_url_from_environment()?)?;
        Some(Self::start(
            mail.accounts().status().subscribe(),
            Arc::new(RelayConnector::new(endpoint, HEARTBEAT_TIMEOUT)),
            Arc::new(RuntimeMailboxes::new(Arc::clone(mail))),
            Timings::DEFAULT,
        ))
    }

    fn start(
        statuses: watch::Receiver<StatusSnapshot>,
        connector: Arc<dyn Connector>,
        mailboxes: Arc<dyn Mailboxes>,
        timings: Timings,
    ) -> Self {
        let supervisor = tauri::async_runtime::spawn(supervise(
            statuses,
            connector,
            mailboxes,
            Arc::new(RandomJitter),
            timings,
        ));
        Self {
            supervisor: Mutex::new(Some(supervisor)),
        }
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

struct Running(BTreeMap<AccountId, JoinHandle<()>>);

impl Drop for Running {
    fn drop(&mut self) {
        for task in self.0.values() {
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

async fn supervise(
    mut statuses: watch::Receiver<StatusSnapshot>,
    connector: Arc<dyn Connector>,
    mailboxes: Arc<dyn Mailboxes>,
    jitter: Arc<dyn Jitter>,
    timings: Timings,
) {
    let mut running = Running(BTreeMap::new());
    loop {
        let wanted = authenticated(&statuses.borrow_and_update());
        let current: BTreeSet<AccountId> = running.0.keys().copied().collect();
        let Plan { start, stop } = plan(&current, &wanted);
        for account in stop {
            if let Some(task) = running.0.remove(&account) {
                task.abort();
            }
        }
        for account in start {
            let Some(channel) = mailboxes.push_channel(account) else {
                continue;
            };
            let task = AccountChannel {
                account,
                channel,
                connector: Arc::clone(&connector),
                mailboxes: Arc::clone(&mailboxes),
                jitter: Arc::clone(&jitter),
                timings,
            };
            running
                .0
                .insert(account, tauri::async_runtime::spawn(task.run()));
        }
        if statuses.changed().await.is_err() {
            return;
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
        let relay = RelayChannel::start(statuses, connector.clone(), mailboxes, QUICK);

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
        let relay = RelayChannel::start(statuses, connector.clone(), mailboxes, QUICK);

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
        let relay = RelayChannel::start(statuses, connector, mailboxes, QUICK);

        within(&mut started).await;
        relay.shutdown().await;
        eventually(|| handle.dropped.load(Ordering::SeqCst)).await;
    }
}
