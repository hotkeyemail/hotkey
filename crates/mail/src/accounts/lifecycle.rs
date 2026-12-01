//! Connect, reconnect, cancel, disconnect and remove, with startup recovery.
//!
//! SQLite and the OS credential store cannot share a transaction, so every
//! operation orders its writes so that an interruption at any step leaves a state
//! that [`hotkey_engine::account::recover`] can repair:
//!
//! - Connect stores a hidden `Pending` record, then credentials, then marks the
//!   account authenticated. Success is acknowledged only after all three.
//! - Disconnect stops provider access (and records that revocation is owed) before
//!   deleting credentials, so a crash never leaves a usable account without
//!   credentials, or credentials the user believes are gone.
//!
//! One async mutex serializes the multi-step writes. It is never held while waiting
//! for the user, only while storing results.
//!
//! The lifecycle also decides which accounts the engine has open: every kept
//! account's mail is opened at startup and on connect, and removed after its record
//! is deleted. A crash between those two steps leaves mail without a record, which
//! the startup sweep deletes.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Duration,
};

use hotkey_engine::{
    AccountId, AccountProfile, Capabilities, Engine, OutgoingState, SyncEvent, SyncSettings,
    account::{Connection, Recovery, RemoteRevocation, StoredAuthentication, recover},
};
use tokio::sync::{Mutex, watch};

use super::{
    LifecycleError,
    attempts::{AttemptGuard, AttemptOutcome, AttemptTarget, Attempts, Participation},
    credentials::{Credentials, Secret},
    provider::{AuthorizationRequest, AuthorizedAccount, IdentityProvider, PushChannel},
    status::StatusHub,
};
use crate::{
    appearance::{AccountAppearance, AccountColor, AccountIcon},
    persistence::{AccountRecord, Persistence},
};

#[derive(Debug, Clone, Copy)]
pub struct LifecycleConfig {
    /// How long an interactive authorization may run before it is abandoned.
    pub attempt_timeout: Duration,
    /// How long to wait for the provider to confirm a revocation.
    pub revocation_timeout: Duration,
    /// Whether to launch workers on startup and after connecting an account.
    pub start_workers: bool,
    /// Initial worker settings, until the host updates them.
    pub sync_settings: SyncSettings,
}

impl Default for LifecycleConfig {
    fn default() -> Self {
        Self {
            attempt_timeout: Duration::from_secs(5 * 60),
            revocation_timeout: Duration::from_secs(10),
            start_workers: true,
            sync_settings: SyncSettings::default(),
        }
    }
}

pub struct AccountLifecycle {
    persistence: Arc<Persistence>,
    engine: Arc<Engine>,
    credentials: Credentials,
    provider: Arc<dyn IdentityProvider>,
    status: Arc<StatusHub>,
    attempts: Arc<Attempts>,
    /// Serializes multi-step writes across SQLite and the credential store.
    pub(super) commit: Arc<Mutex<()>>,
    sync_generations: Arc<std::sync::Mutex<BTreeMap<AccountId, u64>>>,
    config: LifecycleConfig,
}

impl AccountLifecycle {
    /// Loads stored accounts, repairs anything an earlier run left half-done, and
    /// publishes the initial status.
    ///
    /// # Errors
    /// Returns `StorageUnavailable` if accounts cannot be read or repaired.
    pub(crate) async fn start(
        persistence: Arc<Persistence>,
        engine: Arc<Engine>,
        credentials: Credentials,
        provider: Arc<dyn IdentityProvider>,
        config: LifecycleConfig,
    ) -> Result<Self, LifecycleError> {
        let status = Arc::new(StatusHub::default());
        let lifecycle = Self {
            attempts: Attempts::new(Arc::clone(&status)),
            persistence,
            engine,
            credentials,
            provider,
            status,
            commit: Arc::new(Mutex::new(())),
            sync_generations: Arc::new(std::sync::Mutex::new(BTreeMap::new())),
            config,
        };
        lifecycle.recover_accounts().await?;
        lifecycle.open_kept_accounts().await?;
        Ok(lifecycle)
    }

    pub fn status(&self) -> &StatusHub {
        &self.status
    }

    pub fn push_channel(&self, account: AccountId) -> Option<Arc<dyn PushChannel>> {
        self.provider
            .push_channel(account, self.credentials.clone())
    }

    pub(crate) async fn shutdown(&self, grace: Duration) {
        self.attempts.cancel_all();
        let _commit = self.commit.lock().await;
        if let Ok(mut generations) = self.sync_generations.lock() {
            generations.clear();
        }
        self.engine.shutdown(grace).await;
    }

    async fn recover_accounts(&self) -> Result<(), LifecycleError> {
        for record in self.persistence.accounts().await? {
            let presence = self.credentials.presence(record.id).await;
            match recover(record.authentication, presence) {
                Recovery::Keep => self.status.show(&record, false),
                Recovery::CredentialsUnavailable => self.status.show(&record, true),
                Recovery::FinalizeSetup => {
                    self.persistence
                        .mark_authenticated(record.id, &record.email, unix_milliseconds())
                        .await?;
                    self.show_stored(record.id).await?;
                }
                Recovery::DiscardPendingSetup => self.persistence.delete_account(record.id).await?,
                Recovery::RequireReconnect => {
                    self.persistence
                        .set_authentication(record.id, StoredAuthentication::ReconnectRequired)
                        .await?;
                    self.show_stored(record.id).await?;
                }
                Recovery::DeleteStrayCredentials => {
                    // A failure leaves harmless leftovers on a disconnected account;
                    // the next startup tries again.
                    let _ = self.credentials.delete(record.id).await;
                    self.status.show(&record, false);
                }
            }
        }
        Ok(())
    }

    /// Opens the mail of every account that survived recovery, then deletes mail
    /// whose account record is gone.
    async fn open_kept_accounts(&self) -> Result<(), LifecycleError> {
        let records = self.persistence.accounts().await?;
        let mut known = BTreeSet::new();
        for record in records {
            known.insert(record.id);
            if record.authentication != StoredAuthentication::Pending {
                self.open_mail(&record).await;
                if self.config.start_workers
                    && record.authentication == StoredAuthentication::Authenticated
                {
                    self.start_mail_sync(record.id).await;
                }
            }
        }
        // Best effort: leftovers are harmless until the next startup tries again.
        let _ = self.engine.remove_unknown_accounts(&known).await;
        Ok(())
    }

    /// Opens the account's mail, also when disconnected, so local mail stays
    /// readable. An unopenable store stays visible through the engine as
    /// unavailable mail; it does not change the account's authentication.
    async fn open_mail(&self, record: &AccountRecord) {
        let _ = self
            .engine
            .open_account(record.id, mail_profile(record))
            .await;
    }

    /// Replaces the account worker, invalidating events from older workers.
    async fn start_mail_sync(&self, account: AccountId) {
        let generation = self.next_sync_generation(account);
        let Some(provider) = self
            .provider
            .mail_provider(account, self.credentials.clone())
        else {
            self.status.fail_sync(account);
            return;
        };
        self.status.begin_sync(account);
        let generations = Arc::clone(&self.sync_generations);
        let commit = Arc::clone(&self.commit);
        let persistence = Arc::clone(&self.persistence);
        let status = Arc::clone(&self.status);
        let observer = Arc::new(move |id, event| {
            {
                // Publish runtime changes in worker order. Holding the generation
                // lock through publication prevents a replaced worker from updating
                // the new worker's status.
                let Ok(current) = generations.lock() else {
                    return;
                };
                if current.get(&id) != Some(&generation) {
                    return;
                }
                match event {
                    SyncEvent::Activity(activity) => {
                        status.set_sync_activity(id, activity);
                        return;
                    }
                    SyncEvent::Synchronized => {
                        status.record_sync_success(id, unix_milliseconds());
                        return;
                    }
                    SyncEvent::Retrying => {
                        status.set_connection(id, Connection::Offline);
                        return;
                    }
                    SyncEvent::Failed => {
                        status.fail_sync(id);
                        return;
                    }
                    SyncEvent::AuthorizationRejected => {}
                }
            }

            let generations = Arc::clone(&generations);
            let commit = Arc::clone(&commit);
            let persistence = Arc::clone(&persistence);
            let status = Arc::clone(&status);
            tokio::spawn(async move {
                let _commit = commit.lock().await;
                let current = generations
                    .lock()
                    .ok()
                    .and_then(|map| map.get(&id).copied());
                if current != Some(generation) {
                    return;
                }
                let Ok(Some(record)) = persistence.account(id).await else {
                    return;
                };
                if record.authentication != StoredAuthentication::Authenticated {
                    return;
                }
                if persistence
                    .set_authentication(id, StoredAuthentication::ReconnectRequired)
                    .await
                    .is_err()
                {
                    return;
                }
                if let Ok(Some(updated)) = persistence.account(id).await {
                    status.show(&updated, false);
                }
            });
        });
        if self
            .engine
            .start_sync(account, provider, self.config.sync_settings, observer)
            .await
            .is_err()
        {
            self.status.fail_sync(account);
        }
    }

    fn next_sync_generation(&self, account: AccountId) -> u64 {
        let Ok(mut generations) = self.sync_generations.lock() else {
            return 0;
        };
        let generation = generations.entry(account).or_default();
        *generation = generation.saturating_add(1);
        *generation
    }

    /// Connects a new account (`None`) or reconnects an existing one.
    ///
    /// Repeated starts for the same target join the running attempt. Connecting an
    /// identity that is already stored updates that account instead of adding one.
    /// Success is returned only after credentials and metadata are both stored.
    ///
    /// # Errors
    /// See [`LifecycleError`]. On any error the previously stored account, if any,
    /// keeps its state.
    pub async fn connect(&self, target: Option<AccountId>) -> Result<AccountId, LifecycleError> {
        let (attempt_target, login_hint) = match target {
            Some(id) => {
                let record = self.acknowledged_account(id).await?;
                (AttemptTarget::Existing(id), Some(record.email))
            }
            None => (AttemptTarget::New, None),
        };
        match self.attempts.begin(attempt_target) {
            Participation::Follower(outcome) => wait_for_outcome(outcome).await,
            Participation::Driver(mut guard) => {
                let outcome = self.drive(&mut guard, target, login_hint).await;
                guard.finish(outcome);
                outcome
            }
        }
    }

    /// Cancels a running attempt. Late provider results are then ignored.
    pub fn cancel_connect(&self, target: Option<AccountId>) {
        self.attempts.cancel(attempt_target(target));
    }

    async fn drive(
        &self,
        guard: &mut AttemptGuard,
        target: Option<AccountId>,
        login_hint: Option<String>,
    ) -> AttemptOutcome {
        let authorized = self.authorize(guard, login_hint).await?;

        let _commit = self.commit.lock().await;
        // A cancel, timeout or disconnect can land between the provider answering and
        // this point. Its result must not connect the account.
        if !guard.begin_commit() {
            drop(_commit);
            self.discard_authorization(authorized).await;
            return Err(LifecycleError::Cancelled);
        }
        self.store_authorization(target, authorized).await
    }

    async fn authorize(
        &self,
        guard: &mut AttemptGuard,
        login_hint: Option<String>,
    ) -> Result<AuthorizedAccount, LifecycleError> {
        let request = AuthorizationRequest { login_hint };
        // Losing a branch drops the provider future, which must cancel its flow.
        tokio::select! {
            result = self.provider.authorize(request) => result.map_err(LifecycleError::from),
            () = guard.cancelled() => Err(LifecycleError::Cancelled),
            () = tokio::time::sleep(self.config.attempt_timeout) => Err(LifecycleError::TimedOut),
        }
    }

    /// Stores a verified authorization. The caller holds the commit lock.
    async fn store_authorization(
        &self,
        target: Option<AccountId>,
        authorized: AuthorizedAccount,
    ) -> AttemptOutcome {
        let existing = match target {
            Some(id) => {
                let record = self.acknowledged_account(id).await?;
                if record.identity != authorized.identity {
                    // Never replace an account with a different identity.
                    self.discard_authorization(authorized).await;
                    return Err(LifecycleError::IdentityMismatch);
                }
                Some(record)
            }
            None => {
                self.persistence
                    .account_by_identity(&authorized.identity)
                    .await?
            }
        };

        let AuthorizedAccount {
            identity,
            email,
            credentials,
        } = authorized;
        let id = match existing {
            Some(record) => {
                self.credentials.write(record.id, credentials).await?;
                record.id
            }
            None => {
                let record = self
                    .persistence
                    .insert_pending_account(&identity, &email)
                    .await?;
                if let Err(error) = self.credentials.write(record.id, credentials).await {
                    // Best effort: if this fails, startup recovery discards the
                    // unacknowledged record because it has no credentials.
                    let _ = self.persistence.delete_account(record.id).await;
                    return Err(error.into());
                }
                record.id
            }
        };

        // The acknowledgment: only now is the account reported as connected.
        self.persistence
            .mark_authenticated(id, &email, unix_milliseconds())
            .await?;
        let record = self.show_stored(id).await?;
        self.open_mail(&record).await;
        if self.config.start_workers {
            self.start_mail_sync(id).await;
        }
        Ok(id)
    }

    /// Revokes credentials that were obtained but will not be kept.
    async fn discard_authorization(&self, authorized: AuthorizedAccount) {
        // Best effort. These credentials were never stored, so there is nothing for
        // the user to act on if revocation fails; the failed attempt is reported.
        let revoke = self.provider.revoke(&authorized.credentials);
        let _ = tokio::time::timeout(self.config.revocation_timeout, revoke).await;
    }

    /// Stops provider access and deletes local credentials, keeping local mail and
    /// work. Revocation failures stay visible in the account status.
    ///
    /// # Errors
    /// Returns `CredentialStoreUnavailable` if credentials could not be read or
    /// deleted. The account is still marked disconnected in that case.
    pub async fn disconnect(&self, id: AccountId) -> Result<RemoteRevocation, LifecycleError> {
        self.attempts.cancel(AttemptTarget::Existing(id));
        let (credentials, generation) = {
            let _commit = self.commit.lock().await;
            self.disconnect_local(id).await?
        };
        let revocation = self.revoke_disconnected(credentials.as_ref()).await;
        if revocation == RemoteRevocation::Revoked {
            let _commit = self.commit.lock().await;
            // A later disconnect or reconnect owns the record now. A delayed
            // receipt can only clear the obligation that initiated the request.
            if self.is_sync_generation(id, generation) {
                self.persistence.clear_revocation_pending(id).await?;
                self.show_stored(id).await?;
            }
        }
        Ok(revocation)
    }

    /// Stops provider access and deletes credentials while the commit lock is held.
    async fn disconnect_local(
        &self,
        id: AccountId,
    ) -> Result<(Option<Secret>, u64), LifecycleError> {
        self.attempts.cancel(AttemptTarget::Existing(id));
        let record = self.acknowledged_account(id).await?;
        let read = self.credentials.read(id).await;
        if record.authentication == StoredAuthentication::Disconnected && matches!(read, Ok(None)) {
            // A duplicate disconnect has no new revocation to record. Let the
            // original request clear its obligation when it returns.
            return Ok((None, 0));
        }
        let generation = self.next_sync_generation(id);
        self.engine.stop_sync(id).await;
        // An unreadable store may still hold credentials, so revocation stays owed.
        let revocation_owed = record.remote_revocation_pending || !matches!(read, Ok(None));
        self.persistence
            .mark_disconnected(id, revocation_owed)
            .await?;
        self.show_stored(id).await?;

        let credentials = read?;
        if credentials.is_some() {
            self.credentials.delete(id).await?;
        }
        Ok((credentials, generation))
    }

    async fn revoke_disconnected(&self, credentials: Option<&Secret>) -> RemoteRevocation {
        let Some(credentials) = credentials else {
            return RemoteRevocation::NotNeeded;
        };
        let revoke = self.provider.revoke(credentials);
        match tokio::time::timeout(self.config.revocation_timeout, revoke).await {
            Ok(Ok(())) => RemoteRevocation::Revoked,
            Ok(Err(_)) | Err(_) => RemoteRevocation::Failed,
        }
    }

    fn is_sync_generation(&self, id: AccountId, generation: u64) -> bool {
        self.sync_generations
            .lock()
            .is_ok_and(|current| current.get(&id) == Some(&generation))
    }

    /// Permanently removes the account, credentials and its local mail.
    ///
    /// This is destructive: callers must have shown the user that local data tied to
    /// the account, especially unsent drafts and pending operations, will be lost
    /// (see `Engine::unsent_work`).
    ///
    /// # Errors
    /// The account is kept if its credentials cannot be deleted, so they are not
    /// orphaned in the credential store. Returns `UncertainMessages` while delivery
    /// is uncertain, or `StorageUnavailable` if delivery state cannot be checked.
    pub async fn remove(&self, id: AccountId) -> Result<RemoteRevocation, LifecycleError> {
        self.attempts.cancel(AttemptTarget::Existing(id));
        let credentials = {
            let _commit = self.commit.lock().await;
            let record = self.acknowledged_account(id).await?;
            // Stop delivery before inspecting authoritative storage: a worker must not
            // create an uncertain send between this check and deleting the account.
            self.engine.stop_sync(id).await;
            let deliveries = self.engine.outgoing(id).await;
            let failure = match deliveries {
                Ok(entries)
                    if entries.iter().any(|entry| {
                        matches!(
                            entry.state,
                            OutgoingState::Sending | OutgoingState::Uncertain
                        )
                    }) =>
                {
                    Some(LifecycleError::UncertainMessages)
                }
                Ok(_) => None,
                Err(_) => Some(LifecycleError::StorageUnavailable),
            };
            if let Some(failure) = failure {
                if self.config.start_workers
                    && record.authentication == StoredAuthentication::Authenticated
                {
                    self.start_mail_sync(id).await;
                }
                return Err(failure);
            }
            let (credentials, _) = self.disconnect_local(id).await?;
            self.persistence.delete_account(id).await?;
            self.status.hide(id);
            if let Ok(mut generations) = self.sync_generations.lock() {
                generations.remove(&id);
            }
            // The record is the authority and is already gone. Mail that fails to
            // delete now is deleted by the next startup's sweep.
            let _ = self.engine.remove_account(id).await;
            credentials
        };
        Ok(self.revoke_disconnected(credentials.as_ref()).await)
    }

    /// Records that the provider rejected an account's credentials. Cached mail and
    /// local work are kept; operations needing authorization must pause.
    ///
    /// # Errors
    /// Returns `UnknownAccount` or `StorageUnavailable`.
    pub async fn credentials_rejected(&self, id: AccountId) -> Result<(), LifecycleError> {
        let _commit = self.commit.lock().await;
        let record = self.acknowledged_account(id).await?;
        if record.authentication != StoredAuthentication::Authenticated {
            return Ok(());
        }
        self.next_sync_generation(id);
        self.engine.stop_sync(id).await;
        self.persistence
            .set_authentication(id, StoredAuthentication::ReconnectRequired)
            .await?;
        self.show_stored(id).await?;
        Ok(())
    }

    /// Updates the supplied parts of an account's appearance.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `NameInvalid`, `NameTaken` when another account has
    /// the name, or `StorageUnavailable`.
    pub async fn set_appearance(
        &self,
        id: AccountId,
        name: Option<&str>,
        color: Option<AccountColor>,
        icon: Option<AccountIcon>,
    ) -> Result<(), LifecycleError> {
        let _commit = self.commit.lock().await;
        let current = self.acknowledged_account(id).await?.appearance;
        let appearance = AccountAppearance::new(
            name.unwrap_or_else(|| current.name()),
            color.unwrap_or_else(|| current.color()),
            icon.unwrap_or_else(|| current.icon()),
        )
        .map_err(|_| LifecycleError::NameInvalid)?;
        self.persistence.update_appearance(id, &appearance).await?;
        self.status.refresh(&self.acknowledged_account(id).await?);
        Ok(())
    }

    /// Stores the person's order of accounts. `order` lists every connected account
    /// exactly once, first account first.
    ///
    /// # Errors
    /// Returns `OrderInvalid` when `order` omits, repeats or invents an account.
    pub async fn reorder(&self, order: &[AccountId]) -> Result<(), LifecycleError> {
        let _commit = self.commit.lock().await;
        self.persistence.reorder_accounts(order).await?;
        for record in self.persistence.accounts().await? {
            if record.authentication != StoredAuthentication::Pending {
                self.status.refresh(&record);
            }
        }
        Ok(())
    }

    /// An account that exists and has been acknowledged to the user.
    async fn acknowledged_account(&self, id: AccountId) -> Result<AccountRecord, LifecycleError> {
        match self.persistence.account(id).await? {
            Some(record) if record.authentication != StoredAuthentication::Pending => Ok(record),
            Some(_) | None => Err(LifecycleError::UnknownAccount),
        }
    }

    /// Publishes the stored state of an account to observers and returns it.
    async fn show_stored(&self, id: AccountId) -> Result<AccountRecord, LifecycleError> {
        let record = self
            .persistence
            .account(id)
            .await?
            .ok_or(LifecycleError::UnknownAccount)?;
        self.status.show(&record, false);
        Ok(record)
    }
}

/// How an account's mail is presented. Google is the only identity provider, so
/// every account is Gmail; provider adapters will supply their own profiles.
fn mail_profile(record: &AccountRecord) -> AccountProfile {
    AccountProfile {
        label: record.email.clone(),
        provider_label: "Gmail".to_owned(),
        capabilities: Capabilities {
            read_inbox: true,
            organize: true,
            // Gmail labels: a message can carry several.
            multi_membership: true,
        },
        address: Some(record.email.clone()),
    }
}

/// The current time in Unix milliseconds; zero if the clock is before the epoch.
fn unix_milliseconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or_default()
}

fn attempt_target(target: Option<AccountId>) -> AttemptTarget {
    target.map_or(AttemptTarget::New, AttemptTarget::Existing)
}

async fn wait_for_outcome(mut outcome: watch::Receiver<Option<AttemptOutcome>>) -> AttemptOutcome {
    match outcome.wait_for(Option::is_some).await {
        Ok(finished) => (*finished).unwrap_or(Err(LifecycleError::Cancelled)),
        // The attempt ended without publishing an outcome: it was cancelled.
        Err(_) => Err(LifecycleError::Cancelled),
    }
}
