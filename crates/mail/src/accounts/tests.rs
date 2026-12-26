//! Lifecycle behavior against real disposable SQLite databases, with scripted
//! providers and an in-memory credential store that can fail on demand.
use std::{
    collections::{BTreeMap, VecDeque},
    error::Error,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use hotkey_engine::{
    AccountId, ConversationScope, Engine, PageRequest,
    account::{
        AccountStatus, Authentication, Connection, ExternalIdentity, RemoteRevocation,
        StoredAuthentication,
    },
};
use sqlx::{Connection as _, SqliteConnection};
use tokio::sync::oneshot;

use super::{
    AccountLifecycle, Credentials, LifecycleConfig, LifecycleError, ProviderError,
    credentials::{CredentialStore, CredentialStoreError, Secret},
    provider::{AuthorizationRequest, AuthorizedAccount, IdentityProvider, ProviderFuture},
    status::StatusHub,
};
use crate::persistence::{DATABASE_FILE, Persistence};

type TestResult = Result<(), Box<dyn Error>>;

const ISSUER: &str = "https://issuer.example.invalid";

fn identity(subject: &str) -> Result<ExternalIdentity, Box<dyn Error>> {
    Ok(ExternalIdentity::new(ISSUER, subject)?)
}

// ---------------------------------------------------------------- doubles

#[derive(Default)]
struct StoreFaults {
    reads: bool,
    writes: bool,
    deletes: bool,
}

#[derive(Default)]
struct MemoryCredentialStore {
    entries: Mutex<BTreeMap<u32, Vec<u8>>>,
    faults: Mutex<StoreFaults>,
}

impl MemoryCredentialStore {
    fn contains(&self, account: AccountId) -> bool {
        self.entries
            .lock()
            .is_ok_and(|entries| entries.contains_key(&account.0))
    }

    fn secret(&self, account: AccountId) -> Option<Vec<u8>> {
        self.entries.lock().ok()?.get(&account.0).cloned()
    }

    fn insert(&self, account: AccountId, bytes: &[u8]) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(account.0, bytes.to_vec());
        }
    }

    fn fail(&self, change: impl FnOnce(&mut StoreFaults)) {
        if let Ok(mut faults) = self.faults.lock() {
            change(&mut faults);
        }
    }
}

impl CredentialStore for MemoryCredentialStore {
    fn read(&self, account: AccountId) -> Result<Option<Secret>, CredentialStoreError> {
        let failing = self.faults.lock().is_ok_and(|faults| faults.reads);
        if failing {
            return Err(CredentialStoreError);
        }
        Ok(self.secret(account).map(Secret::new))
    }

    fn write(&self, account: AccountId, secret: &Secret) -> Result<(), CredentialStoreError> {
        let failing = self.faults.lock().is_ok_and(|faults| faults.writes);
        if failing {
            return Err(CredentialStoreError);
        }
        self.insert(account, secret.expose());
        Ok(())
    }

    fn delete(&self, account: AccountId) -> Result<(), CredentialStoreError> {
        let failing = self.faults.lock().is_ok_and(|faults| faults.deletes);
        if failing {
            return Err(CredentialStoreError);
        }
        if let Ok(mut entries) = self.entries.lock() {
            entries.remove(&account.0);
        }
        Ok(())
    }
}

type Authorization = Result<(ExternalIdentity, String), ProviderError>;

enum Script {
    /// Completes immediately.
    Now(Authorization),
    /// Completes when the test releases it, so tests control exactly when a
    /// "late" provider callback arrives.
    Held(oneshot::Receiver<Authorization>),
}

#[derive(Default)]
struct ScriptedProvider {
    scripts: Mutex<VecDeque<Script>>,
    authorizations_started: AtomicUsize,
    revoked: Mutex<Vec<Vec<u8>>>,
    login_hints: Mutex<Vec<Option<String>>>,
    revocation_fails: Mutex<bool>,
    revocation_gate: Mutex<Option<oneshot::Receiver<()>>>,
    mail: Mutex<Option<Arc<dyn hotkey_engine::provider::MailProvider>>>,
}

impl ScriptedProvider {
    fn push(&self, script: Script) {
        if let Ok(mut scripts) = self.scripts.lock() {
            scripts.push_back(script);
        }
    }

    fn succeed_with(&self, subject: &str, email: &str) -> TestResult {
        self.push(Script::Now(Ok((identity(subject)?, email.to_owned()))));
        Ok(())
    }

    fn hold(&self) -> oneshot::Sender<Authorization> {
        let (sender, receiver) = oneshot::channel();
        self.push(Script::Held(receiver));
        sender
    }

    fn revoked(&self) -> Vec<Vec<u8>> {
        self.revoked
            .lock()
            .map(|revoked| revoked.clone())
            .unwrap_or_default()
    }

    fn login_hints(&self) -> Vec<Option<String>> {
        self.login_hints
            .lock()
            .map(|hints| hints.clone())
            .unwrap_or_default()
    }

    fn started(&self) -> usize {
        self.authorizations_started.load(Ordering::SeqCst)
    }
}

/// Credentials the double issues, recognizable in assertions.
fn issued_credentials(email: &str) -> Vec<u8> {
    format!("credentials-for-{email}").into_bytes()
}

impl IdentityProvider for ScriptedProvider {
    fn mail_provider(
        &self,
        _account: AccountId,
        _credentials: Credentials,
    ) -> Option<Arc<dyn hotkey_engine::provider::MailProvider>> {
        self.mail.lock().ok().and_then(|mail| mail.clone())
    }

    fn authorize(
        &self,
        request: AuthorizationRequest,
    ) -> ProviderFuture<'_, Result<AuthorizedAccount, ProviderError>> {
        if let Ok(mut hints) = self.login_hints.lock() {
            hints.push(request.login_hint);
        }
        self.authorizations_started.fetch_add(1, Ordering::SeqCst);
        let script = self
            .scripts
            .lock()
            .ok()
            .and_then(|mut scripts| scripts.pop_front());
        Box::pin(async move {
            let authorization = match script {
                Some(Script::Now(authorization)) => authorization,
                Some(Script::Held(release)) => release.await.unwrap_or(Err(ProviderError::Failed)),
                None => Err(ProviderError::Failed),
            };
            authorization.map(|(identity, email)| AuthorizedAccount {
                credentials: Secret::new(issued_credentials(&email)),
                identity,
                email,
            })
        })
    }

    fn revoke<'a>(
        &'a self,
        credentials: &'a Secret,
    ) -> ProviderFuture<'a, Result<(), ProviderError>> {
        let failing = self.revocation_fails.lock().is_ok_and(|failing| *failing);
        if let Ok(mut revoked) = self.revoked.lock() {
            revoked.push(credentials.expose().to_vec());
        }
        let held = self
            .revocation_gate
            .lock()
            .ok()
            .and_then(|mut gate| gate.take());
        Box::pin(async move {
            if let Some(held) = held {
                held.await.map_err(|_| ProviderError::Failed)?;
            }
            if failing {
                Err(ProviderError::Failed)
            } else {
                Ok(())
            }
        })
    }
}

// ---------------------------------------------------------------- harness

/// A uniquely named directory removed on drop, so failed assertions still clean up.
struct DisposableDirectory(PathBuf);

impl DisposableDirectory {
    fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let path =
            std::env::temp_dir().join(format!("hotkey-accounts-{label}-{}", std::process::id()));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for DisposableDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Harness {
    directory: DisposableDirectory,
    credentials: Arc<MemoryCredentialStore>,
    provider: Arc<ScriptedProvider>,
    persistence: Arc<Persistence>,
    engine: Arc<Engine>,
    lifecycle: Arc<AccountLifecycle>,
}

impl Harness {
    async fn new(label: &str) -> Result<Self, Box<dyn Error>> {
        let directory = DisposableDirectory::new(label)?;
        let credentials = Arc::new(MemoryCredentialStore::default());
        let provider = Arc::new(ScriptedProvider::default());
        let (persistence, engine, lifecycle) =
            Self::start(&directory, &credentials, &provider).await?;
        Ok(Self {
            directory,
            credentials,
            provider,
            persistence,
            engine,
            lifecycle,
        })
    }

    async fn start(
        directory: &DisposableDirectory,
        credentials: &Arc<MemoryCredentialStore>,
        provider: &Arc<ScriptedProvider>,
    ) -> Result<(Arc<Persistence>, Arc<Engine>, Arc<AccountLifecycle>), Box<dyn Error>> {
        let persistence = Arc::new(Persistence::open(&directory.0).await?);
        let engine = Arc::new(Engine::new(directory.0.join("accounts")));
        let config = LifecycleConfig {
            attempt_timeout: Duration::from_millis(250),
            revocation_timeout: Duration::from_millis(250),
            ..LifecycleConfig::default()
        };
        let lifecycle = AccountLifecycle::start(
            Arc::clone(&persistence),
            Arc::clone(&engine),
            Credentials::new(Arc::clone(credentials) as Arc<dyn CredentialStore>),
            Arc::clone(provider) as Arc<dyn IdentityProvider>,
            config,
        )
        .await?;
        Ok((persistence, engine, Arc::new(lifecycle)))
    }

    /// Simulates quitting and relaunching: all in-memory state is rebuilt from
    /// SQLite and the credential store.
    async fn restart(&mut self) -> TestResult {
        let (persistence, engine, lifecycle) =
            Self::start(&self.directory, &self.credentials, &self.provider).await?;
        self.persistence = persistence;
        self.engine = engine;
        self.lifecycle = lifecycle;
        Ok(())
    }

    async fn connect_new(&self, subject: &str, email: &str) -> Result<AccountId, Box<dyn Error>> {
        self.provider.succeed_with(subject, email)?;
        Ok(self.lifecycle.connect(None).await?)
    }

    fn mail_directory(&self, id: AccountId) -> PathBuf {
        self.directory.0.join("accounts").join(id.0.to_string())
    }

    fn open_mail_accounts(&self) -> Vec<AccountId> {
        self.engine
            .accounts()
            .iter()
            .map(|account| account.id)
            .collect()
    }

    fn statuses(&self) -> Vec<AccountStatus> {
        self.lifecycle.status().snapshot().accounts
    }

    fn status_of(&self, id: AccountId) -> Result<AccountStatus, Box<dyn Error>> {
        self.statuses()
            .into_iter()
            .find(|status| status.id == id)
            .ok_or_else(|| "account is not shown".into())
    }

    /// Runs SQL on a separate connection, to inject faults or inspect stored state.
    async fn execute(&self, statement: &'static str) -> TestResult {
        let path = self.directory.0.join(DATABASE_FILE);
        let mut connection =
            SqliteConnection::connect(&format!("sqlite:{}", path.display())).await?;
        sqlx::query(statement).execute(&mut connection).await?;
        connection.close().await?;
        Ok(())
    }
}

// ---------------------------------------------------------------- connecting

#[tokio::test]
async fn a_connected_account_is_recovered_after_restart() -> TestResult {
    let mut harness = Harness::new("connect-restart").await?;

    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Authenticated
    );
    assert_eq!(
        harness.credentials.secret(id),
        Some(issued_credentials("one@example.invalid"))
    );

    harness.restart().await?;

    let status = harness.status_of(id)?;
    assert_eq!(status.authentication, Authentication::Authenticated);
    assert_eq!(status.email, "one@example.invalid");
    assert_eq!(status.connection, Connection::Checking);
    Ok(())
}

#[tokio::test]
async fn connecting_a_known_identity_updates_the_existing_account() -> TestResult {
    let harness = Harness::new("duplicate-identity").await?;
    let first = harness
        .connect_new("subject-1", "old@example.invalid")
        .await?;

    let second = harness
        .connect_new("subject-1", "renamed@example.invalid")
        .await?;

    assert_eq!(first, second);
    assert_eq!(harness.statuses().len(), 1);
    assert_eq!(harness.status_of(first)?.email, "renamed@example.invalid");
    Ok(())
}

#[tokio::test]
async fn different_identities_with_the_same_email_are_separate_accounts() -> TestResult {
    let harness = Harness::new("same-email").await?;

    let first = harness
        .connect_new("subject-1", "shared@example.invalid")
        .await?;
    let second = harness
        .connect_new("subject-2", "shared@example.invalid")
        .await?;

    assert_ne!(first, second);
    assert_eq!(harness.statuses().len(), 2);
    Ok(())
}

#[tokio::test]
async fn reconnecting_with_another_identity_fails_and_changes_nothing() -> TestResult {
    let harness = Harness::new("reconnect-mismatch").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    harness.lifecycle.credentials_rejected(id).await?;
    let original_credentials = harness.credentials.secret(id);

    harness
        .provider
        .succeed_with("subject-2", "other@example.invalid")?;
    let result = harness.lifecycle.connect(Some(id)).await;

    assert_eq!(result, Err(LifecycleError::IdentityMismatch));
    let status = harness.status_of(id)?;
    assert_eq!(status.authentication, Authentication::ReconnectRequired);
    assert_eq!(status.email, "one@example.invalid");
    assert_eq!(harness.credentials.secret(id), original_credentials);
    assert_eq!(harness.statuses().len(), 1);
    // The unwanted grant is not kept at the provider.
    assert_eq!(
        harness.provider.revoked(),
        [issued_credentials("other@example.invalid")]
    );
    Ok(())
}

#[tokio::test]
async fn reconnecting_the_same_identity_restores_authentication() -> TestResult {
    let harness = Harness::new("reconnect").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    harness.lifecycle.credentials_rejected(id).await?;

    harness
        .provider
        .succeed_with("subject-1", "one@example.invalid")?;
    let reconnected = harness.lifecycle.connect(Some(id)).await?;

    assert_eq!(reconnected, id);
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Authenticated
    );
    Ok(())
}

#[tokio::test]
async fn reconnecting_preselects_the_stored_email_but_new_accounts_get_no_hint() -> TestResult {
    let harness = Harness::new("login-hint").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    harness
        .provider
        .succeed_with("subject-1", "one@example.invalid")?;

    harness.lifecycle.connect(Some(id)).await?;

    assert_eq!(
        harness.provider.login_hints(),
        [None, Some("one@example.invalid".to_owned())]
    );
    Ok(())
}

#[tokio::test]
async fn connecting_an_unknown_account_is_rejected_without_starting_authorization() -> TestResult {
    let harness = Harness::new("unknown").await?;

    let result = harness.lifecycle.connect(Some(AccountId(99))).await;

    assert_eq!(result, Err(LifecycleError::UnknownAccount));
    assert_eq!(harness.provider.started(), 0);
    Ok(())
}

#[tokio::test]
async fn a_declined_authorization_adds_no_account() -> TestResult {
    let harness = Harness::new("declined").await?;
    harness
        .provider
        .push(Script::Now(Err(ProviderError::Denied)));

    let result = harness.lifecycle.connect(None).await;

    assert_eq!(result, Err(LifecycleError::Denied));
    assert!(harness.statuses().is_empty());
    assert!(
        !harness
            .lifecycle
            .status()
            .snapshot()
            .new_account_attempt_active
    );
    Ok(())
}

// ------------------------------------------------- attempts, cancel, timeout

#[tokio::test]
async fn repeated_starts_join_the_running_attempt() -> TestResult {
    let harness = Harness::new("join").await?;
    let release = harness.provider.hold();

    let first = tokio::spawn({
        let lifecycle = Arc::clone(&harness.lifecycle);
        async move { lifecycle.connect(None).await }
    });
    wait_until(|| {
        harness
            .lifecycle
            .status()
            .snapshot()
            .new_account_attempt_active
    })
    .await?;
    let second = tokio::spawn({
        let lifecycle = Arc::clone(&harness.lifecycle);
        async move { lifecycle.connect(None).await }
    });
    // Give the second caller time to join before the provider answers.
    tokio::time::sleep(Duration::from_millis(20)).await;
    release
        .send(Ok((identity("subject-1")?, "one@example.invalid".into())))
        .map_err(|_| "provider future was dropped")?;

    let first = first.await??;
    let second = second.await??;
    assert_eq!(first, second);
    assert_eq!(harness.provider.started(), 1);
    assert_eq!(harness.statuses().len(), 1);
    Ok(())
}

#[tokio::test]
async fn cancelling_ignores_a_late_provider_result() -> TestResult {
    let harness = Harness::new("cancel").await?;
    let release = harness.provider.hold();
    let attempt = tokio::spawn({
        let lifecycle = Arc::clone(&harness.lifecycle);
        async move { lifecycle.connect(None).await }
    });
    wait_until(|| {
        harness
            .lifecycle
            .status()
            .snapshot()
            .new_account_attempt_active
    })
    .await?;

    harness.lifecycle.cancel_connect(None);

    assert_eq!(attempt.await?, Err(LifecycleError::Cancelled));
    // The provider answers after cancellation; nothing may be connected by it.
    let late = release.send(Ok((identity("subject-1")?, "late@example.invalid".into())));
    assert!(late.is_err(), "the cancelled flow must have been dropped");
    assert!(harness.statuses().is_empty());
    assert!(
        !harness
            .lifecycle
            .status()
            .snapshot()
            .new_account_attempt_active
    );
    Ok(())
}

#[tokio::test]
async fn a_result_that_arrives_after_cancellation_began_is_discarded_and_revoked() -> TestResult {
    let harness = Harness::new("cancel-before-commit").await?;
    let release = harness.provider.hold();
    let attempt = tokio::spawn({
        let lifecycle = Arc::clone(&harness.lifecycle);
        async move { lifecycle.connect(None).await }
    });
    wait_until(|| harness.provider.started() == 1).await?;

    // Hold the commit lock so the attempt gets the provider's answer, then has to
    // wait to store it: the window in which a cancel can land.
    let commit = harness.lifecycle.commit.lock().await;
    release
        .send(Ok((identity("subject-1")?, "one@example.invalid".into())))
        .map_err(|_| "provider future was dropped")?;
    tokio::time::sleep(Duration::from_millis(20)).await;
    harness.lifecycle.cancel_connect(None);
    drop(commit);

    assert_eq!(attempt.await?, Err(LifecycleError::Cancelled));
    assert!(harness.statuses().is_empty());
    assert!(harness.persistence.accounts().await?.is_empty());
    assert_eq!(
        harness.provider.revoked(),
        [issued_credentials("one@example.invalid")]
    );
    Ok(())
}

#[tokio::test]
async fn an_attempt_times_out_and_can_be_retried() -> TestResult {
    let harness = Harness::new("timeout").await?;
    let _never_released = harness.provider.hold();

    let result = harness.lifecycle.connect(None).await;

    assert_eq!(result, Err(LifecycleError::TimedOut));
    assert!(harness.statuses().is_empty());
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Authenticated
    );
    Ok(())
}

#[tokio::test]
async fn an_account_shows_connecting_only_while_its_attempt_runs() -> TestResult {
    let harness = Harness::new("connecting-state").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    harness.lifecycle.credentials_rejected(id).await?;
    let release = harness.provider.hold();
    let attempt = tokio::spawn({
        let lifecycle = Arc::clone(&harness.lifecycle);
        async move { lifecycle.connect(Some(id)).await }
    });

    wait_until(|| {
        harness
            .status_of(id)
            .is_ok_and(|s| s.authentication == Authentication::Connecting)
    })
    .await?;
    release
        .send(Ok((identity("subject-1")?, "one@example.invalid".into())))
        .map_err(|_| "provider future was dropped")?;
    attempt.await??;

    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Authenticated
    );
    Ok(())
}

#[tokio::test]
async fn disconnecting_during_authorization_prevents_reconnection() -> TestResult {
    let harness = Harness::new("disconnect-during").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let release = harness.provider.hold();
    let attempt = tokio::spawn({
        let lifecycle = Arc::clone(&harness.lifecycle);
        async move { lifecycle.connect(Some(id)).await }
    });
    wait_until(|| {
        harness
            .status_of(id)
            .is_ok_and(|s| s.authentication == Authentication::Connecting)
    })
    .await?;

    harness.lifecycle.disconnect(id).await?;

    assert_eq!(attempt.await?, Err(LifecycleError::Cancelled));
    assert!(
        release
            .send(Ok((identity("subject-1")?, "one@example.invalid".into())))
            .is_err()
    );
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Disconnected
    );
    assert!(!harness.credentials.contains(id));
    Ok(())
}

// ------------------------------------------------------- failure and recovery

#[tokio::test]
async fn a_credential_write_failure_leaves_no_account_behind() -> TestResult {
    let mut harness = Harness::new("credential-write-failure").await?;
    harness.credentials.fail(|faults| faults.writes = true);
    harness
        .provider
        .succeed_with("subject-1", "one@example.invalid")?;

    let result = harness.lifecycle.connect(None).await;

    assert_eq!(result, Err(LifecycleError::CredentialStoreUnavailable));
    assert!(harness.statuses().is_empty());
    assert!(harness.persistence.accounts().await?.is_empty());
    harness.restart().await?;
    assert!(harness.statuses().is_empty());
    Ok(())
}

#[tokio::test]
async fn a_metadata_write_failure_is_not_acknowledged_and_recovers_on_restart() -> TestResult {
    let mut harness = Harness::new("metadata-write-failure").await?;
    harness
        .execute(
            "CREATE TRIGGER inject_failure BEFORE UPDATE OF state ON accounts
             WHEN NEW.state = 'authenticated'
             BEGIN SELECT RAISE(ABORT, 'injected failure'); END",
        )
        .await?;
    harness
        .provider
        .succeed_with("subject-1", "one@example.invalid")?;

    let result = harness.lifecycle.connect(None).await;

    // Credentials were stored but the account was never acknowledged.
    assert_eq!(result, Err(LifecycleError::StorageUnavailable));
    assert!(harness.statuses().is_empty());
    let stored = harness.persistence.accounts().await?;
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].authentication, StoredAuthentication::Pending);

    harness.execute("DROP TRIGGER inject_failure").await?;
    harness.restart().await?;

    let id = stored[0].id;
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Authenticated
    );
    Ok(())
}

#[tokio::test]
async fn retrying_after_an_interrupted_setup_reuses_the_unacknowledged_account() -> TestResult {
    let harness = Harness::new("retry-after-interruption").await?;
    harness
        .execute(
            "CREATE TRIGGER inject_failure BEFORE UPDATE OF state ON accounts
             WHEN NEW.state = 'authenticated'
             BEGIN SELECT RAISE(ABORT, 'injected failure'); END",
        )
        .await?;
    harness
        .provider
        .succeed_with("subject-1", "one@example.invalid")?;
    assert!(harness.lifecycle.connect(None).await.is_err());
    harness.execute("DROP TRIGGER inject_failure").await?;

    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;

    assert_eq!(harness.persistence.accounts().await?.len(), 1);
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Authenticated
    );
    Ok(())
}

#[tokio::test]
async fn unacknowledged_setup_without_credentials_is_discarded_on_restart() -> TestResult {
    let mut harness = Harness::new("discard-pending").await?;
    harness
        .persistence
        .insert_pending_account(&identity("subject-1")?, "one@example.invalid")
        .await?;

    harness.restart().await?;

    assert!(harness.persistence.accounts().await?.is_empty());
    assert!(harness.statuses().is_empty());
    Ok(())
}

#[tokio::test]
async fn lost_credentials_require_reconnect_without_losing_the_account() -> TestResult {
    let mut harness = Harness::new("lost-credentials").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    if let Ok(mut entries) = harness.credentials.entries.lock() {
        entries.clear();
    }

    harness.restart().await?;

    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::ReconnectRequired
    );
    Ok(())
}

#[tokio::test]
async fn an_unreadable_credential_store_is_not_treated_as_a_rejection() -> TestResult {
    let mut harness = Harness::new("unreadable-store").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    harness.credentials.fail(|faults| faults.reads = true);

    harness.restart().await?;

    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::CredentialsUnavailable
    );
    let stored = harness
        .persistence
        .account(id)
        .await?
        .ok_or("missing account")?;
    assert_eq!(stored.authentication, StoredAuthentication::Authenticated);

    harness.credentials.fail(|faults| faults.reads = false);
    harness.restart().await?;
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Authenticated
    );
    Ok(())
}

#[tokio::test]
async fn stray_credentials_of_a_disconnected_account_are_deleted_on_restart() -> TestResult {
    let mut harness = Harness::new("stray-credentials").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    harness.lifecycle.disconnect(id).await?;
    harness.credentials.insert(id, b"left-behind");

    harness.restart().await?;

    assert!(!harness.credentials.contains(id));
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Disconnected
    );
    Ok(())
}

#[tokio::test]
async fn rejected_credentials_require_reconnect_and_survive_restart() -> TestResult {
    let mut harness = Harness::new("rejected").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;

    harness.lifecycle.credentials_rejected(id).await?;
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::ReconnectRequired
    );

    harness.restart().await?;
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::ReconnectRequired
    );
    Ok(())
}

// ---------------------------------------------------- disconnect and removal

#[tokio::test]
async fn disconnect_revokes_deletes_credentials_and_keeps_the_account() -> TestResult {
    let mut harness = Harness::new("disconnect").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;

    let revocation = harness.lifecycle.disconnect(id).await?;

    assert_eq!(revocation, RemoteRevocation::Revoked);
    assert_eq!(
        harness.provider.revoked(),
        [issued_credentials("one@example.invalid")]
    );
    assert!(!harness.credentials.contains(id));
    let status = harness.status_of(id)?;
    assert_eq!(status.authentication, Authentication::Disconnected);
    assert!(!status.remote_revocation_pending);

    harness.restart().await?;
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Disconnected
    );
    Ok(())
}

#[tokio::test]
async fn a_failed_revocation_stays_visible_across_restarts() -> TestResult {
    let mut harness = Harness::new("revocation-failure").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    if let Ok(mut failing) = harness.provider.revocation_fails.lock() {
        *failing = true;
    }

    let revocation = harness.lifecycle.disconnect(id).await?;

    assert_eq!(revocation, RemoteRevocation::Failed);
    assert!(
        !harness.credentials.contains(id),
        "local credentials are deleted regardless"
    );
    assert!(harness.status_of(id)?.remote_revocation_pending);

    harness.restart().await?;
    assert!(harness.status_of(id)?.remote_revocation_pending);
    Ok(())
}

#[tokio::test]
async fn disconnecting_twice_does_not_hide_an_unconfirmed_revocation() -> TestResult {
    let harness = Harness::new("disconnect-twice").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    if let Ok(mut failing) = harness.provider.revocation_fails.lock() {
        *failing = true;
    }
    harness.lifecycle.disconnect(id).await?;

    let second = harness.lifecycle.disconnect(id).await?;

    assert_eq!(second, RemoteRevocation::NotNeeded);
    assert!(harness.status_of(id)?.remote_revocation_pending);
    Ok(())
}

#[tokio::test]
async fn removal_releases_no_window_for_reconnect_while_revocation_is_pending() -> TestResult {
    let harness = Harness::new("remove-during-revocation").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let (release, held) = oneshot::channel();
    *harness
        .provider
        .revocation_gate
        .lock()
        .expect("revocation gate") = Some(held);
    let lifecycle = Arc::clone(&harness.lifecycle);
    let removal = tokio::spawn(async move { lifecycle.remove(id).await });

    wait_for_revocation_start(&harness.provider).await?;
    harness
        .provider
        .succeed_with("subject-1", "one@example.invalid")?;
    assert_eq!(
        harness.lifecycle.connect(Some(id)).await,
        Err(LifecycleError::UnknownAccount)
    );
    assert!(!harness.credentials.contains(id));
    assert!(release.send(()).is_ok());
    assert_eq!(removal.await??, RemoteRevocation::Revoked);
    Ok(())
}

#[tokio::test]
async fn disconnecting_again_while_revoke_is_pending_can_still_clear_the_receipt() -> TestResult {
    let harness = Harness::new("duplicate-disconnect-pending").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let (release, held) = oneshot::channel();
    *harness
        .provider
        .revocation_gate
        .lock()
        .expect("revocation gate") = Some(held);
    let lifecycle = Arc::clone(&harness.lifecycle);
    let disconnect = tokio::spawn(async move { lifecycle.disconnect(id).await });

    wait_for_revocation_start(&harness.provider).await?;
    assert_eq!(
        harness.lifecycle.disconnect(id).await?,
        RemoteRevocation::NotNeeded
    );
    assert!(release.send(()).is_ok());
    assert_eq!(disconnect.await??, RemoteRevocation::Revoked);
    assert!(!harness.status_of(id)?.remote_revocation_pending);
    Ok(())
}

async fn wait_for_revocation_start(provider: &ScriptedProvider) -> TestResult {
    tokio::time::timeout(Duration::from_secs(1), async {
        while provider.revoked().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    Ok(())
}

#[tokio::test]
async fn a_credential_store_failure_during_disconnect_still_stops_provider_access() -> TestResult {
    let harness = Harness::new("disconnect-store-failure").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    harness.credentials.fail(|faults| faults.deletes = true);

    let result = harness.lifecycle.disconnect(id).await;

    assert_eq!(result, Err(LifecycleError::CredentialStoreUnavailable));
    let status = harness.status_of(id)?;
    assert_eq!(status.authentication, Authentication::Disconnected);
    assert!(status.remote_revocation_pending, "revocation is still owed");
    Ok(())
}

#[tokio::test]
async fn removing_an_account_deletes_its_record_and_credentials() -> TestResult {
    let mut harness = Harness::new("remove").await?;
    let removed = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let kept = harness
        .connect_new("subject-2", "two@example.invalid")
        .await?;

    harness.lifecycle.remove(removed).await?;

    assert!(!harness.credentials.contains(removed));
    assert!(harness.credentials.contains(kept));
    assert_eq!(harness.statuses().len(), 1);
    harness.restart().await?;
    assert_eq!(harness.statuses().len(), 1);
    assert_eq!(
        harness.status_of(kept)?.authentication,
        Authentication::Authenticated
    );
    Ok(())
}

// ------------------------------------------------------------------- mail

fn inbox_of(account: AccountId) -> ConversationScope<'static> {
    ConversationScope::Mailbox {
        account,
        mailbox: None,
    }
}

#[tokio::test]
async fn connecting_opens_the_account_mail_and_restart_reopens_it() -> TestResult {
    let mut harness = Harness::new("mail-open").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;

    assert_eq!(harness.open_mail_accounts(), [id]);
    assert_eq!(harness.engine.accounts()[0].label, "one@example.invalid");
    let page = harness
        .engine
        .conversation_page(inbox_of(id), PageRequest::newest(10)?)
        .await?;
    assert_eq!(page.total, 0);
    assert!(harness.mail_directory(id).is_dir());

    harness.restart().await?;
    assert_eq!(harness.open_mail_accounts(), [id]);
    Ok(())
}

#[tokio::test]
async fn disconnected_accounts_keep_readable_mail() -> TestResult {
    let mut harness = Harness::new("mail-disconnect").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    harness.lifecycle.disconnect(id).await?;
    harness.restart().await?;

    assert_eq!(harness.open_mail_accounts(), [id]);
    assert!(
        harness
            .engine
            .conversation_page(inbox_of(id), PageRequest::newest(1)?)
            .await
            .is_ok()
    );
    Ok(())
}

#[tokio::test]
async fn removing_an_account_deletes_its_mail() -> TestResult {
    let harness = Harness::new("mail-remove").await?;
    let removed = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let kept = harness
        .connect_new("subject-2", "two@example.invalid")
        .await?;

    harness.lifecycle.remove(removed).await?;

    assert_eq!(harness.open_mail_accounts(), [kept]);
    assert!(!harness.mail_directory(removed).exists());
    assert!(harness.mail_directory(kept).is_dir());
    Ok(())
}

#[tokio::test]
async fn startup_deletes_mail_left_by_an_interrupted_removal() -> TestResult {
    let mut harness = Harness::new("mail-sweep").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    // As if the app quit after deleting the record but before deleting the mail.
    harness.persistence.delete_account(id).await?;

    harness.restart().await?;

    assert!(harness.open_mail_accounts().is_empty());
    assert!(!harness.mail_directory(id).exists());
    Ok(())
}

#[tokio::test]
async fn removal_keeps_the_account_when_credentials_cannot_be_deleted() -> TestResult {
    let harness = Harness::new("remove-store-failure").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    harness.credentials.fail(|faults| faults.deletes = true);

    let result = harness.lifecycle.remove(id).await;

    assert_eq!(result, Err(LifecycleError::CredentialStoreUnavailable));
    assert_eq!(harness.persistence.accounts().await?.len(), 1);
    assert_eq!(harness.open_mail_accounts(), [id], "its mail is kept too");
    Ok(())
}

#[tokio::test]
async fn removed_account_ids_are_never_reused() -> TestResult {
    let harness = Harness::new("id-reuse").await?;
    let removed = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    harness.lifecycle.remove(removed).await?;

    let replacement = harness
        .connect_new("subject-2", "two@example.invalid")
        .await?;

    assert_ne!(removed, replacement);
    Ok(())
}

// ------------------------------------------------------------- observation

#[tokio::test]
async fn subscribers_start_from_the_current_snapshot_and_see_ordered_changes() -> TestResult {
    let harness = Harness::new("observe").await?;
    let first = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let mut observer = harness.lifecycle.status().subscribe();

    // The first value is the snapshot as of subscribing, never an older one.
    let initial = observer.borrow_and_update().clone();
    assert_eq!(initial.accounts.len(), 1);

    harness.lifecycle.credentials_rejected(first).await?;
    observer.changed().await?;
    let after_rejection = observer.borrow_and_update().clone();
    assert!(after_rejection.revision > initial.revision);
    assert_eq!(
        after_rejection.accounts[0].authentication,
        Authentication::ReconnectRequired
    );
    Ok(())
}

#[tokio::test]
async fn a_slow_observer_sees_only_the_latest_snapshot_with_a_newer_revision() -> TestResult {
    let harness = Harness::new("slow-observer").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let mut observer = harness.lifecycle.status().subscribe();
    let seen = observer.borrow_and_update().revision;

    harness.lifecycle.credentials_rejected(id).await?;
    harness
        .provider
        .succeed_with("subject-1", "one@example.invalid")?;
    harness.lifecycle.connect(Some(id)).await?;
    harness.lifecycle.disconnect(id).await?;

    observer.changed().await?;
    let latest = observer.borrow_and_update().clone();
    assert!(latest.revision > seen);
    assert_eq!(
        latest.accounts[0].authentication,
        Authentication::Disconnected
    );
    Ok(())
}

#[tokio::test]
async fn changing_one_account_leaves_other_accounts_untouched() -> TestResult {
    let harness = Harness::new("isolation").await?;
    let first = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let second = harness
        .connect_new("subject-2", "two@example.invalid")
        .await?;
    let before = harness.status_of(second)?;

    harness.lifecycle.credentials_rejected(first).await?;
    harness.lifecycle.disconnect(first).await?;

    assert_eq!(harness.status_of(second)?, before);
    Ok(())
}

fn sample_appearance() -> crate::AccountAppearance {
    crate::AccountAppearance::new(
        "Sample",
        crate::AccountColor::Red,
        crate::AccountIcon::Provider,
    )
    .expect("valid appearance")
}

#[test]
fn unchanged_status_does_not_publish_a_new_revision() -> TestResult {
    let hub = StatusHub::default();
    let record = crate::persistence::AccountRecord {
        id: AccountId(1),
        identity: identity("subject-1")?,
        email: "one@example.invalid".into(),
        authentication: StoredAuthentication::Authenticated,
        remote_revocation_pending: false,
        appearance: sample_appearance(),
        position: 1,
        connected_at: None,
    };

    hub.show(&record, false);
    let revision = hub.snapshot().revision;
    hub.show(&record, false);
    hub.set_connection(AccountId(99), Connection::Offline);

    assert_eq!(hub.snapshot().revision, revision);
    Ok(())
}

#[test]
fn pending_setup_is_never_shown() -> TestResult {
    let hub = StatusHub::default();
    let record = crate::persistence::AccountRecord {
        id: AccountId(1),
        identity: identity("subject-1")?,
        email: "one@example.invalid".into(),
        authentication: StoredAuthentication::Pending,
        remote_revocation_pending: false,
        appearance: sample_appearance(),
        position: 1,
        connected_at: None,
    };

    hub.show(&record, false);

    assert!(hub.snapshot().accounts.is_empty());
    assert_eq!(hub.snapshot().revision, 0);
    Ok(())
}

#[test]
fn connection_state_changes_are_published_per_account() -> TestResult {
    let hub = StatusHub::default();
    let record = |id: u32, subject: &str| -> Result<_, Box<dyn Error>> {
        Ok(crate::persistence::AccountRecord {
            id: AccountId(id),
            identity: identity(subject)?,
            email: format!("{subject}@example.invalid"),
            authentication: StoredAuthentication::Authenticated,
            remote_revocation_pending: false,
            appearance: sample_appearance(),
            position: id,
            connected_at: None,
        })
    };
    hub.show(&record(1, "one")?, false);
    hub.show(&record(2, "two")?, false);

    hub.set_connection(AccountId(1), Connection::Online);

    let accounts = hub.snapshot().accounts;
    assert_eq!(accounts[0].connection, Connection::Online);
    assert_eq!(accounts[1].connection, Connection::Checking);
    Ok(())
}

#[tokio::test]
async fn dropping_a_subscription_releases_it() {
    let hub = StatusHub::default();
    let observer = hub.subscribe();
    drop(observer);
    // Publishing with no subscribers must neither fail nor retain history.
    hub.set_attempt_in_progress(super::attempts::AttemptTarget::New, true);
    assert!(hub.snapshot().new_account_attempt_active);
}

/// Polls a condition that another task will make true, failing instead of hanging.
async fn wait_until(mut condition: impl FnMut() -> bool) -> TestResult {
    for _ in 0..200 {
        if condition() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    Err("condition was not met in time".into())
}

/// Fails the first sync request with a controlled provider error.
struct FailingMail(hotkey_engine::provider::ProviderError);
impl hotkey_engine::provider::MailProvider for FailingMail {
    fn capabilities(&self) -> hotkey_engine::Capabilities {
        hotkey_engine::Capabilities {
            read_inbox: true,
            organize: true,
            multi_membership: true,
        }
    }
    fn mailboxes(
        &self,
    ) -> hotkey_engine::provider::ProviderFuture<'_, Vec<hotkey_engine::provider::RemoteMailbox>>
    {
        Box::pin(async { Err(self.0) })
    }
    fn scopes(&self) -> hotkey_engine::provider::ProviderFuture<'_, Vec<String>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn current_cursor<'a>(
        &'a self,
        _: &'a str,
    ) -> hotkey_engine::provider::ProviderFuture<'a, String> {
        Box::pin(async { Err(hotkey_engine::provider::ProviderError::Failed) })
    }
    fn changes_since<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
    ) -> hotkey_engine::provider::ProviderFuture<'a, hotkey_engine::provider::Changes> {
        Box::pin(async { Err(hotkey_engine::provider::ProviderError::Failed) })
    }
    fn list<'a>(
        &'a self,
        _: &'a str,
        _: Option<&'a str>,
        _: u32,
    ) -> hotkey_engine::provider::ProviderFuture<'a, hotkey_engine::provider::ListedPage> {
        Box::pin(async { Err(hotkey_engine::provider::ProviderError::Failed) })
    }
    fn states<'a>(
        &'a self,
        _: &'a str,
        _: &'a [String],
    ) -> hotkey_engine::provider::ProviderFuture<'a, Vec<hotkey_engine::provider::RemoteState>>
    {
        Box::pin(async { Err(hotkey_engine::provider::ProviderError::Failed) })
    }
    fn raw<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
    ) -> hotkey_engine::provider::ProviderFuture<'a, Vec<u8>> {
        Box::pin(async { Err(hotkey_engine::provider::ProviderError::Failed) })
    }
}

#[tokio::test]
async fn a_connected_account_starts_sync_and_reports_rejected_credentials() -> TestResult {
    let harness = Harness::new("sync-rejected").await?;
    *harness.provider.mail.lock().map_err(|_| "poisoned")? = Some(Arc::new(FailingMail(
        hotkey_engine::provider::ProviderError::AuthorizationRejected,
    )));
    let id = harness
        .connect_new("sync-subject", "sync@example.invalid")
        .await?;
    let mut updates = harness.lifecycle.status().subscribe();
    tokio::time::timeout(
        Duration::from_secs(5),
        updates.wait_for(|snapshot| {
            snapshot.accounts.iter().any(|account| {
                account.id == id && account.authentication == Authentication::ReconnectRequired
            })
        }),
    )
    .await??;
    assert_eq!(
        harness
            .persistence
            .account(id)
            .await?
            .ok_or("missing account")?
            .authentication,
        StoredAuthentication::ReconnectRequired
    );
    Ok(())
}

#[tokio::test]
async fn a_permanent_sync_failure_is_reported_without_rejecting_the_credentials() -> TestResult {
    let harness = Harness::new("sync-failed").await?;
    *harness.provider.mail.lock().map_err(|_| "poisoned")? = Some(Arc::new(FailingMail(
        hotkey_engine::provider::ProviderError::Failed,
    )));
    let id = harness
        .connect_new("sync-subject", "sync@example.invalid")
        .await?;
    let mut updates = harness.lifecycle.status().subscribe();
    tokio::time::timeout(
        Duration::from_secs(5),
        updates.wait_for(|snapshot| {
            snapshot.accounts.iter().any(|account| {
                account.id == id
                    && account.sync_failed
                    && account.authentication == Authentication::Authenticated
            })
        }),
    )
    .await??;
    Ok(())
}

fn presentation_of(
    harness: &Harness,
    id: AccountId,
) -> Result<super::AccountPresentation, Box<dyn Error>> {
    harness
        .lifecycle
        .status()
        .snapshot()
        .presentations
        .into_iter()
        .find(|presentation| presentation.id == id)
        .ok_or_else(|| "account is not shown".into())
}

#[tokio::test]
async fn a_connected_account_starts_with_default_appearance_in_connection_order() -> TestResult {
    let harness = Harness::new("default-appearance").await?;

    let first = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let second = harness
        .connect_new("subject-2", "two@example.invalid")
        .await?;
    let third = harness
        .connect_new("subject-3", "three@example.invalid")
        .await?;

    let names: Vec<_> = [first, second, third]
        .into_iter()
        .map(|id| presentation_of(&harness, id).map(|item| item.appearance.name().to_owned()))
        .collect::<Result<_, _>>()?;
    assert_eq!(names, ["Personal", "Work", "Account 3"]);
    let presentations = harness.lifecycle.status().snapshot().presentations;
    assert_eq!(
        presentations.iter().map(|item| item.id).collect::<Vec<_>>(),
        [first, second, third]
    );
    // The test issuer is not a known provider, so it counts as IMAP (green), and the
    // following accounts take the next free swatches.
    assert_eq!(
        presentations[0].appearance.color(),
        crate::AccountColor::Green
    );
    assert_ne!(
        presentations[1].appearance.color(),
        presentations[0].appearance.color()
    );
    assert!(presentations.iter().all(|item| item.connected_at.is_some()));
    Ok(())
}

#[tokio::test]
async fn reconnecting_keeps_the_original_connection_time_and_appearance() -> TestResult {
    let harness = Harness::new("reconnect-keeps-profile").await?;
    let id = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let before = presentation_of(&harness, id)?;
    harness.lifecycle.credentials_rejected(id).await?;
    harness
        .provider
        .succeed_with("subject-1", "one@example.invalid")?;

    harness.lifecycle.connect(Some(id)).await?;

    assert_eq!(presentation_of(&harness, id)?, before);
    Ok(())
}

#[tokio::test]
async fn an_account_can_be_renamed_but_not_to_a_name_another_account_has() -> TestResult {
    let harness = Harness::new("rename").await?;
    let first = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let second = harness
        .connect_new("subject-2", "two@example.invalid")
        .await?;
    harness
        .lifecycle
        .set_appearance(first, Some("Side project"), None, None)
        .await?;
    harness
        .lifecycle
        .set_appearance(
            first,
            None,
            Some(crate::AccountColor::Purple),
            Some(crate::AccountIcon::Rocket),
        )
        .await?;
    assert_eq!(
        presentation_of(&harness, first)?.appearance.name(),
        "Side project"
    );
    harness
        .lifecycle
        .set_appearance(first, Some("Renamed project"), None, None)
        .await?;
    let taken = harness
        .lifecycle
        .set_appearance(second, Some("renamed PROJECT"), None, None)
        .await;

    assert_eq!(taken, Err(LifecycleError::NameTaken));
    let stored = presentation_of(&harness, first)?;
    assert_eq!(stored.appearance.name(), "Renamed project");
    assert_eq!(stored.appearance.icon(), crate::AccountIcon::Rocket);
    assert_eq!(stored.appearance.color(), crate::AccountColor::Purple);
    assert_eq!(presentation_of(&harness, second)?.appearance.name(), "Work");
    assert_eq!(
        harness
            .lifecycle
            .set_appearance(AccountId(99), Some("Ghost"), None, None)
            .await,
        Err(LifecycleError::UnknownAccount)
    );
    Ok(())
}

#[tokio::test]
async fn reordering_changes_the_order_observers_see_and_survives_restart() -> TestResult {
    let harness = Harness::new("reorder").await?;
    let first = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let second = harness
        .connect_new("subject-2", "two@example.invalid")
        .await?;
    let third = harness
        .connect_new("subject-3", "three@example.invalid")
        .await?;

    harness.lifecycle.reorder(&[third, first, second]).await?;

    let order = |harness: &Harness| -> Vec<AccountId> {
        harness
            .lifecycle
            .status()
            .snapshot()
            .accounts
            .iter()
            .map(|status| status.id)
            .collect()
    };
    assert_eq!(order(&harness), [third, first, second]);
    let (_, _, lifecycle) =
        Harness::start(&harness.directory, &harness.credentials, &harness.provider).await?;
    let restarted: Vec<_> = lifecycle
        .status()
        .snapshot()
        .accounts
        .iter()
        .map(|status| status.id)
        .collect();
    assert_eq!(restarted, [third, first, second]);
    Ok(())
}

#[tokio::test]
async fn an_order_that_misses_repeats_or_invents_an_account_changes_nothing() -> TestResult {
    let harness = Harness::new("bad-reorder").await?;
    let first = harness
        .connect_new("subject-1", "one@example.invalid")
        .await?;
    let second = harness
        .connect_new("subject-2", "two@example.invalid")
        .await?;

    for bad in [
        vec![first],
        vec![first, first],
        vec![first, second, AccountId(99)],
        vec![],
    ] {
        assert_eq!(
            harness.lifecycle.reorder(&bad).await,
            Err(LifecycleError::OrderInvalid)
        );
    }

    let order: Vec<_> = harness.statuses().iter().map(|status| status.id).collect();
    assert_eq!(order, [first, second]);
    Ok(())
}

#[tokio::test]
async fn migration_gives_existing_accounts_default_profiles() -> TestResult {
    // The migration SQL run over a table as it was before the profile columns.
    let options = sqlx::sqlite::SqliteConnectOptions::new().in_memory(true);
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;
    sqlx::raw_sql(include_str!("../../migrations/0001_accounts.sql"))
        .execute(&pool)
        .await?;
    for (issuer, subject) in [
        ("https://accounts.google.com", "a"),
        ("https://login.microsoftonline.com", "b"),
        ("imap.example.invalid", "c"),
    ] {
        sqlx::query(
            "INSERT INTO accounts(identity_issuer, identity_subject, email, state)
             VALUES (?, ?, 'x@example.invalid', 'authenticated')",
        )
        .bind(issuer)
        .bind(subject)
        .execute(&pool)
        .await?;
    }

    sqlx::raw_sql(include_str!("../../migrations/0002_account_profile.sql"))
        .execute(&pool)
        .await?;

    let rows: Vec<(String, String, String, i64, Option<i64>)> = sqlx::query_as(
        "SELECT name, color, icon, position, connected_at FROM accounts ORDER BY position",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        rows,
        [
            ("Personal".into(), "red".into(), "provider".into(), 1, None),
            ("Work".into(), "blue".into(), "provider".into(), 2, None),
            (
                "Account 3".into(),
                "green".into(),
                "provider".into(),
                3,
                None
            ),
        ]
    );
    Ok(())
}

#[tokio::test]
async fn removal_keeps_credentials_and_mail_while_delivery_is_unresolved() -> TestResult {
    let harness = Harness::new("remove-uncertain").await?;
    let id = harness
        .connect_new("subject-uncertain", "fixture@example.invalid")
        .await?;
    let path = harness.mail_directory(id).join("mail.sqlite");
    let mut connection = SqliteConnection::connect(&format!("sqlite:{}", path.display())).await?;
    sqlx::query(
        "INSERT INTO outgoing_messages
         (rfc_message_id, raw, to_text, cc_text, bcc_text, subject, body, send_after, created_at, status)
         VALUES ('fixture@example.invalid', X'00', '', '', '', 'Fixture', '', 0, 0, 'uncertain')",
    ).execute(&mut connection).await?;
    connection.close().await?;

    for state in ["uncertain", "sending"] {
        let mut connection =
            SqliteConnection::connect(&format!("sqlite:{}", path.display())).await?;
        sqlx::query("UPDATE outgoing_messages SET status = ?")
            .bind(state)
            .execute(&mut connection)
            .await?;
        connection.close().await?;
        assert_eq!(
            harness.lifecycle.remove(id).await,
            Err(LifecycleError::UncertainMessages)
        );
        assert_eq!(
            harness.engine.outgoing(id).await?[0].state,
            if state == "sending" {
                hotkey_engine::OutgoingState::Sending
            } else {
                hotkey_engine::OutgoingState::Uncertain
            }
        );
    }
    assert!(harness.credentials.contains(id));
    assert!(harness.mail_directory(id).exists());
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Authenticated
    );
    Ok(())
}

#[tokio::test]
async fn presentation_edits_preserve_current_credential_availability() -> TestResult {
    let mut harness = Harness::new("presentation-credentials").await?;
    let id = harness
        .connect_new("subject-presentation", "fixture@example.invalid")
        .await?;
    harness.credentials.fail(|faults| faults.reads = true);
    harness.restart().await?;
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::CredentialsUnavailable
    );

    harness
        .lifecycle
        .set_appearance(id, Some("Updated"), None, None)
        .await?;
    harness.lifecycle.reorder(&[id]).await?;
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::CredentialsUnavailable
    );

    harness.lifecycle.status().record_sync_success(id, 123);
    harness.lifecycle.reorder(&[id]).await?;
    assert_eq!(
        harness.status_of(id)?.authentication,
        Authentication::Authenticated
    );
    Ok(())
}

#[tokio::test]
async fn reconnecting_an_account_with_unknown_connection_time_keeps_it_unknown() -> TestResult {
    let harness = Harness::new("reconnect-migrated-time").await?;
    let id = harness
        .connect_new("subject-migrated", "fixture@example.invalid")
        .await?;
    harness
        .execute("UPDATE accounts SET connected_at = NULL")
        .await?;
    harness.lifecycle.credentials_rejected(id).await?;
    harness
        .provider
        .succeed_with("subject-migrated", "fixture@example.invalid")?;
    harness.lifecycle.connect(Some(id)).await?;
    assert_eq!(presentation_of(&harness, id)?.connected_at, None);
    Ok(())
}
