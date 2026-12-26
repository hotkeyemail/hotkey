//! Client-facing tests with real profile storage and synthetic authorization.
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::Arc,
    time::Duration,
};

use hotkey_mail::{
    AuthorizationRequest, AuthorizedAccount, CredentialStore, IdentityProvider, LifecycleConfig,
    MailRuntime, ProviderError, ProviderFuture, Secret, StartupError, UnavailableProvider,
    engine::{
        ConversationScope, Draft, NewMailbox, NewMessage, PageRequest, ReplyHeaders, Role,
        account::ExternalIdentity, mime::Address,
    },
};

struct Profile(PathBuf);

impl Profile {
    fn new() -> Result<Self, getrandom::Error> {
        let mut suffix = [0; 8];
        getrandom::fill(&mut suffix)?;
        Ok(Self(std::env::temp_dir().join(format!(
            "hotkey-headless-{}-{}",
            std::process::id(),
            u64::from_ne_bytes(suffix)
        ))))
    }

    fn command(&self, args: &[&OsStr]) -> std::io::Result<Output> {
        Command::new(env!("CARGO_BIN_EXE_hotkey-headless"))
            .arg(&self.0)
            .args(args)
            .env_remove("HOTKEY_KEYCHAIN_SERVICE")
            .env("HOTKEY_DEV_CREDENTIALS", "1")
            .output()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn credentials(directory: &Path) -> Arc<dyn CredentialStore> {
    #[cfg(unix)]
    return Arc::new(hotkey_mail::DevelopmentCredentialStore::new(
        directory.join("development-credentials"),
    ));
    #[cfg(not(unix))]
    {
        let _ = directory;
        Arc::new(MemoryCredentials::default())
    }
}

#[cfg(not(unix))]
#[derive(Default)]
struct MemoryCredentials(std::sync::Mutex<Option<Vec<u8>>>);

#[cfg(not(unix))]
impl CredentialStore for MemoryCredentials {
    fn read(
        &self,
        _: hotkey_mail::engine::AccountId,
    ) -> Result<Option<Secret>, hotkey_mail::CredentialStoreError> {
        let bytes = self
            .0
            .lock()
            .map_err(|_| hotkey_mail::CredentialStoreError)?;
        Ok(bytes.clone().map(Secret::new))
    }

    fn write(
        &self,
        _: hotkey_mail::engine::AccountId,
        secret: &Secret,
    ) -> Result<(), hotkey_mail::CredentialStoreError> {
        let mut bytes = self
            .0
            .lock()
            .map_err(|_| hotkey_mail::CredentialStoreError)?;
        *bytes = Some(secret.expose().to_vec());
        Ok(())
    }

    fn delete(
        &self,
        _: hotkey_mail::engine::AccountId,
    ) -> Result<(), hotkey_mail::CredentialStoreError> {
        let mut bytes = self
            .0
            .lock()
            .map_err(|_| hotkey_mail::CredentialStoreError)?;
        *bytes = None;
        Ok(())
    }
}

struct FakeSignIn;

impl IdentityProvider for FakeSignIn {
    fn authorize(
        &self,
        _: AuthorizationRequest,
    ) -> ProviderFuture<'_, Result<AuthorizedAccount, ProviderError>> {
        Box::pin(async {
            Ok(AuthorizedAccount {
                identity: ExternalIdentity::new(
                    "https://synthetic.example.test",
                    "headless-client",
                )
                .map_err(|_| ProviderError::Failed)?,
                email: "fixture@example.test".into(),
                credentials: Secret::new(b"synthetic-credential".to_vec()),
            })
        })
    }

    fn revoke<'a>(&'a self, _: &'a Secret) -> ProviderFuture<'a, Result<(), ProviderError>> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test]
async fn a_headless_client_reopens_the_same_profile_and_reads_its_mail_and_drafts()
-> Result<(), Box<dyn std::error::Error>> {
    let profile = Profile::new()?;
    let credentials = credentials(&profile.0);
    let configuration = LifecycleConfig {
        start_workers: false,
        ..LifecycleConfig::default()
    };
    let runtime = MailRuntime::open(
        profile.0.clone(),
        credentials.clone(),
        Arc::new(FakeSignIn),
        configuration,
    )
    .await?;
    let blocked = MailRuntime::open(
        profile.0.clone(),
        credentials.clone(),
        Arc::new(UnavailableProvider),
        configuration,
    )
    .await;
    assert_eq!(blocked.err(), Some(StartupError::AlreadyOpen));

    let account = runtime.accounts().connect(None).await?;
    let mut changes = runtime.engine().subscribe_mail_changes();
    let inbox = runtime
        .engine()
        .add_mailboxes(
            account,
            &[NewMailbox {
                name: "Inbox".into(),
                role: Some(Role::Inbox),
                provider_ref: Some("INBOX-FIXTURE".into()),
                ..NewMailbox::default()
            }],
        )
        .await?[0];
    runtime
        .engine()
        .add_messages(
            account,
            &[NewMessage {
                received_at: 100,
                sender: Address {
                    name: None,
                    address: "sender@example.test".into(),
                },
                subject: "Synthetic inbox message".into(),
                body: "Synthetic mail for the headless smoke test.".into(),
                unread: true,
                mailboxes: vec![inbox],
                provider_thread: None,
                location: None,
                rfc_message_id: None,
                reply_headers: ReplyHeaders::default(),
            }],
        )
        .await?;
    let draft = runtime
        .engine()
        .save_draft(
            account,
            None,
            &Draft {
                subject: "Persistent draft".into(),
                ..Draft::default()
            },
        )
        .await?;
    assert!(changes.has_changed()?);
    assert!(changes.borrow_and_update().contains_key(&account));
    runtime.shutdown(Duration::from_secs(1)).await;
    drop(runtime);

    #[cfg(all(unix, debug_assertions))]
    {
        let output = profile.command(&[OsStr::new("inbox")])?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let rows: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(rows[0]["subject"], "Synthetic inbox message");
    }

    let reopened = MailRuntime::open(
        profile.0.clone(),
        credentials,
        Arc::new(UnavailableProvider),
        configuration,
    )
    .await?;
    assert_eq!(
        reopened
            .engine()
            .conversation_page(
                ConversationScope::Mailbox {
                    account,
                    mailbox: None
                },
                PageRequest::newest(1)?
            )
            .await?
            .total,
        1
    );
    assert_eq!(
        reopened.engine().draft(account, draft).await?.subject,
        "Persistent draft"
    );
    reopened.shutdown(Duration::from_secs(1)).await;
    Ok(())
}

#[test]
fn the_cli_opens_an_empty_profile() -> Result<(), Box<dyn std::error::Error>> {
    let profile = Profile::new()?;
    let output = profile.command(&[OsStr::new("accounts")])?;
    assert!(output.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&output.stdout)?,
        serde_json::json!([])
    );
    Ok(())
}
