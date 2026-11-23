//! Account status observation: one snapshot plus pushed changes.
//!
//! The hub holds the latest status in a `tokio::sync::watch` channel. That gives the
//! guarantees observers need without extra machinery:
//!
//! - A subscriber's first value is the current snapshot, so no update falls between
//!   "read the snapshot" and "start listening".
//! - Only the latest value is retained: memory is bounded, and a slow or reconnecting
//!   observer simply sees the newest snapshot instead of replaying history.
//! - Every change carries a higher `revision`, so a stale snapshot can be rejected.
//! - Dropping the receiver releases the subscription.
use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use hotkey_engine::{
    AccountId, SyncActivity,
    account::{AccountStatus, Authentication, Connection, StoredAuthentication},
};
use tokio::sync::watch;

use super::attempts::AttemptTarget;
use crate::{appearance::AccountAppearance, persistence::AccountRecord};

/// How the person sees one account, kept beside its status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountPresentation {
    pub id: AccountId,
    pub appearance: AccountAppearance,
    /// Where the person put the account. Observers receive accounts already sorted.
    pub position: u32,
    /// Unix milliseconds of the first acknowledged connection, when known.
    pub connected_at: Option<i64>,
}

/// Everything observers need, replaced as a whole on each change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusSnapshot {
    /// Starts at 0 and increases with every visible change.
    pub revision: u64,
    /// Acknowledged accounts in the person's order.
    pub accounts: Vec<AccountStatus>,
    /// Name, color, icon and order of each account in `accounts`, in the same order.
    pub presentations: Vec<AccountPresentation>,
    /// A connection attempt for an account that has no record yet is in progress.
    pub new_account_attempt_active: bool,
}

struct Entry {
    email: String,
    appearance: AccountAppearance,
    position: u32,
    connected_at: Option<i64>,
    stored: StoredAuthentication,
    credentials_unavailable: bool,
    remote_revocation_pending: bool,
    connection: Connection,
    sync_failed: bool,
    sync_activity: Option<SyncActivity>,
    last_synced_at: Option<i64>,
    attempt_in_progress: bool,
}

impl Entry {
    fn status(&self, id: AccountId) -> AccountStatus {
        AccountStatus {
            id,
            email: self.email.clone(),
            authentication: Authentication::derive(
                self.stored,
                self.attempt_in_progress,
                self.credentials_unavailable,
            ),
            connection: self.connection,
            sync_failed: self.sync_failed,
            sync_activity: self.sync_activity,
            last_synced_at: self.last_synced_at,
            remote_revocation_pending: self.remote_revocation_pending,
        }
    }
}

#[derive(Default)]
struct State {
    revision: u64,
    accounts: BTreeMap<AccountId, Entry>,
    new_account_attempt_active: bool,
}

impl State {
    /// Statuses and presentations in the person's order, then by ID.
    fn visible_accounts(&self) -> (Vec<AccountStatus>, Vec<AccountPresentation>) {
        let mut ordered: Vec<_> = self.accounts.iter().collect();
        ordered.sort_by_key(|(id, entry)| (entry.position, **id));
        ordered
            .into_iter()
            .map(|(id, entry)| {
                (
                    entry.status(*id),
                    AccountPresentation {
                        id: *id,
                        appearance: entry.appearance.clone(),
                        position: entry.position,
                        connected_at: entry.connected_at,
                    },
                )
            })
            .unzip()
    }
}

pub struct StatusHub {
    state: Mutex<State>,
    sender: watch::Sender<StatusSnapshot>,
}

impl Default for StatusHub {
    fn default() -> Self {
        let (sender, _) = watch::channel(StatusSnapshot {
            revision: 0,
            accounts: Vec::new(),
            presentations: Vec::new(),
            new_account_attempt_active: false,
        });
        Self {
            state: Mutex::new(State::default()),
            sender,
        }
    }
}

impl StatusHub {
    pub fn snapshot(&self) -> StatusSnapshot {
        self.sender.borrow().clone()
    }

    /// The receiver's current value is the latest snapshot; later changes follow.
    pub fn subscribe(&self) -> watch::Receiver<StatusSnapshot> {
        self.sender.subscribe()
    }

    /// Shows an acknowledged account, keeping its runtime-only connection and
    /// attempt state. Unacknowledged (`Pending`) setup is never shown.
    pub(crate) fn show(&self, record: &AccountRecord, credentials_unavailable: bool) {
        self.show_record(record, Some(credentials_unavailable));
    }

    /// Refreshes persisted presentation without changing credential availability.
    /// Read and publication share the status lock so a concurrent sync result wins.
    pub(crate) fn refresh(&self, record: &AccountRecord) {
        self.show_record(record, None);
    }

    fn show_record(&self, record: &AccountRecord, credentials_unavailable: Option<bool>) {
        self.change(|state| {
            if record.authentication == StoredAuthentication::Pending {
                state.accounts.remove(&record.id);
                return;
            }
            let previous = state.accounts.get(&record.id);
            let connection = previous.map_or(Connection::Checking, |entry| entry.connection);
            let attempt_in_progress = previous.is_some_and(|entry| entry.attempt_in_progress);
            state.accounts.insert(
                record.id,
                Entry {
                    email: record.email.clone(),
                    appearance: record.appearance.clone(),
                    position: record.position,
                    connected_at: record.connected_at,
                    stored: record.authentication,
                    credentials_unavailable: credentials_unavailable.unwrap_or_else(|| {
                        previous.is_some_and(|entry| entry.credentials_unavailable)
                    }),
                    remote_revocation_pending: record.remote_revocation_pending,
                    connection,
                    sync_failed: previous.is_some_and(|entry| entry.sync_failed),
                    sync_activity: previous.and_then(|entry| entry.sync_activity),
                    last_synced_at: previous.and_then(|entry| entry.last_synced_at),
                    attempt_in_progress,
                },
            );
        });
    }

    pub(crate) fn hide(&self, id: AccountId) {
        self.change(|state| {
            state.accounts.remove(&id);
        });
    }

    /// Records reachability learned from a real provider request or network change.
    pub(crate) fn set_connection(&self, id: AccountId, connection: Connection) {
        self.change(|state| {
            if let Some(entry) = state.accounts.get_mut(&id) {
                entry.connection = connection;
            }
        });
    }

    pub(super) fn begin_sync(&self, id: AccountId) {
        self.change(|state| {
            if let Some(entry) = state.accounts.get_mut(&id) {
                entry.connection = Connection::Checking;
                entry.sync_failed = false;
                entry.sync_activity = None;
            }
        });
    }

    /// A synchronization pass completed at `completed_at` (Unix milliseconds): the
    /// provider is reachable and mail is current as of that moment.
    pub(super) fn record_sync_success(&self, id: AccountId, completed_at: i64) {
        self.change(|state| {
            if let Some(entry) = state.accounts.get_mut(&id) {
                entry.connection = Connection::Online;
                entry.credentials_unavailable = false;
                entry.last_synced_at = Some(completed_at);
            }
        });
    }

    pub(super) fn fail_sync(&self, id: AccountId) {
        self.change(|state| {
            if let Some(entry) = state.accounts.get_mut(&id) {
                entry.sync_failed = true;
                entry.sync_activity = None;
            }
        });
    }

    pub(super) fn set_sync_activity(&self, id: AccountId, activity: SyncActivity) {
        self.change(|state| {
            if let Some(entry) = state.accounts.get_mut(&id) {
                if entry.connection == Connection::Offline {
                    entry.connection = Connection::Checking;
                }
                entry.sync_activity = Some(activity);
            }
        });
    }

    pub(super) fn set_attempt_in_progress(&self, target: AttemptTarget, in_progress: bool) {
        self.change(|state| match target {
            AttemptTarget::New => state.new_account_attempt_active = in_progress,
            AttemptTarget::Existing(id) => {
                if let Some(entry) = state.accounts.get_mut(&id) {
                    entry.attempt_in_progress = in_progress;
                }
            }
        });
    }

    /// Applies a change and publishes a new revision only if observers would see a
    /// difference. Publishing happens under the lock so revisions arrive in order.
    fn change(&self, apply: impl FnOnce(&mut State)) {
        let mut state = self.lock();

        apply(&mut state);

        let (accounts_after, presentations_after) = state.visible_accounts();
        {
            let previous = self.sender.borrow();
            if accounts_after == previous.accounts
                && presentations_after == previous.presentations
                && state.new_account_attempt_active == previous.new_account_attempt_active
            {
                return;
            }
        }
        state.revision += 1;
        self.sender.send_replace(StatusSnapshot {
            revision: state.revision,
            accounts: accounts_after,
            presentations: presentations_after,
            new_account_attempt_active: state.new_account_attempt_active,
        });
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Every mutation leaves the state consistent before it can panic, so a
        // poisoned lock does not mean corrupt data.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
