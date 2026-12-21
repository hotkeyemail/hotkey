//! Command-line entry point for the shared Hotkey mail runtime.
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hotkey_mail::{
    CredentialStore, GoogleProvider, IdentityProvider, KeychainCredentialStore, LifecycleConfig,
    MailRuntime, UnavailableProvider,
    engine::{AccountId, ConversationScope, MessageId, PageRequest, SearchScope},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const USAGE: &str = "Usage: hotkey-headless <data-directory> <command>
  accounts
  connect [account-id]
  disconnect <account-id>
  inbox [account-id]
  message <account-id> <message-id>
  search <query>
  sync <seconds>";

enum Command {
    Accounts,
    Connect(Option<AccountId>),
    Disconnect(AccountId),
    Inbox(Option<AccountId>),
    Message(AccountId, MessageId),
    Search(String),
    Sync(Duration),
}

impl Command {
    fn parse(args: &[OsString]) -> Result<Self, &'static str> {
        match args {
            [verb] if verb == "accounts" => Ok(Self::Accounts),
            [verb] if verb == "connect" => Ok(Self::Connect(None)),
            [verb, id] if verb == "connect" => Ok(Self::Connect(Some(account_id(id)?))),
            [verb, id] if verb == "disconnect" => Ok(Self::Disconnect(account_id(id)?)),
            [verb] if verb == "inbox" => Ok(Self::Inbox(None)),
            [verb, id] if verb == "inbox" => Ok(Self::Inbox(Some(account_id(id)?))),
            [verb, account, message] if verb == "message" => {
                let message = positive_number(message).ok_or("invalid message ID")?;
                Ok(Self::Message(account_id(account)?, MessageId(message)))
            }
            [verb, query] if verb == "search" => Ok(Self::Search(
                query.to_str().ok_or("invalid search query")?.to_owned(),
            )),
            [verb, seconds] if verb == "sync" => {
                let seconds = positive_number(seconds).ok_or("invalid sync duration")?;
                Ok(Self::Sync(Duration::from_secs(u64::from(seconds))))
            }
            _ => Err(USAGE),
        }
    }
}

fn positive_number(text: &OsString) -> Option<u32> {
    text.to_str()?
        .parse::<u32>()
        .ok()
        .filter(|number| *number > 0)
}

fn account_id(text: &OsString) -> Result<AccountId, &'static str> {
    positive_number(text)
        .map(AccountId)
        .ok_or("invalid account ID")
}

#[tokio::main]
async fn main() -> ExitCode {
    if let Err(error) = run().await {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if matches!(args.as_slice(), [help] if help == "--help" || help == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    let (directory, args) = args.split_first().ok_or(USAGE)?;
    let command = Command::parse(args)?;
    let initialize_sync = matches!(command, Command::Sync(_));
    let provider: Arc<dyn IdentityProvider> = match GoogleProvider::from_environment() {
        Some(google) => Arc::new(google),
        None if initialize_sync || matches!(command, Command::Connect(_)) => {
            return Err("Google sign-in is unavailable. Configure the OAuth client first.".into());
        }
        None => Arc::new(UnavailableProvider),
    };
    let directory = PathBuf::from(directory);
    let credentials = credential_store(&directory)?;
    let runtime = MailRuntime::open(
        directory,
        credentials,
        provider,
        LifecycleConfig {
            start_workers: initialize_sync,
            ..LifecycleConfig::default()
        },
    )
    .await?;
    let result = execute(&runtime, command).await;
    runtime.shutdown(Duration::from_secs(3)).await;
    let mut output = io::stdout().lock();
    serde_json::to_writer(&mut output, &result?)?;
    writeln!(output)?;
    Ok(())
}

fn credential_store(directory: &Path) -> Result<Arc<dyn CredentialStore>, &'static str> {
    #[cfg(all(debug_assertions, unix))]
    if std::env::var("HOTKEY_DEV_CREDENTIALS").as_deref() == Ok("1") {
        return Ok(Arc::new(hotkey_mail::DevelopmentCredentialStore::new(
            directory.join("development-credentials"),
        )));
    }
    let service = match std::env::var("HOTKEY_KEYCHAIN_SERVICE") {
        Ok(service) if !service.is_empty() => service,
        Ok(_) | Err(std::env::VarError::NotUnicode(_)) => return Err("invalid keychain service"),
        Err(std::env::VarError::NotPresent) => {
            // Account IDs are local to a profile. Give each directory its own
            // default namespace so separate profiles cannot use the same secret.
            let directory = std::fs::create_dir_all(directory)
                .and_then(|()| directory.canonicalize())
                .map_err(|_| "local account storage is unavailable")?;
            let digest = Sha256::digest(directory.as_os_str().as_encoded_bytes());
            format!("dev.hotkey.headless.{}", URL_SAFE_NO_PAD.encode(digest))
        }
    };
    Ok(Arc::new(KeychainCredentialStore::new(service)))
}

async fn execute(
    runtime: &MailRuntime,
    command: Command,
) -> Result<Value, Box<dyn std::error::Error>> {
    let accounts = runtime.accounts();
    let engine = runtime.engine();
    match command {
        Command::Accounts => Ok(account_status(runtime)),
        Command::Connect(id) => Ok(json!({ "accountId": accounts.connect(id).await?.0 })),
        Command::Disconnect(id) => Ok(json!({
            "revocation": format!("{:?}", accounts.disconnect(id).await?)
        })),
        Command::Inbox(id) => {
            let scope = id.map_or(ConversationScope::UnifiedInbox, |account| {
                ConversationScope::Mailbox {
                    account,
                    mailbox: None,
                }
            });
            let page = engine
                .conversation_page(scope, PageRequest::newest(50)?)
                .await?;
            Ok(json!(
                page.conversations
                    .iter()
                    .map(|row| json!({
                        "accountId": row.account_id.0,
                        "threadId": row.thread_id.0,
                        "messageId": row.latest.id.0,
                        "subject": row.latest.subject,
                        "receivedAt": row.latest.received_at,
                        "unreadCount": row.unread_count,
                    }))
                    .collect::<Vec<_>>()
            ))
        }
        Command::Message(account, id) => {
            let message = engine.message(account, id).await?;
            Ok(json!({
                "messageId": message.id.0,
                "subject": message.subject,
                "body": message.body,
                "bodyComplete": message.body_complete
            }))
        }
        Command::Search(query) => {
            let found = engine
                .search_conversations(SearchScope::AllAccounts, &query, 50, false, None)
                .await?;
            Ok(json!(
                found
                    .conversations
                    .iter()
                    .map(|row| json!({
                        "accountId": row.account_id.0,
                        "threadId": row.thread_id.0,
                        "messageId": row.latest.id.0,
                        "subject": row.latest.subject,
                        "snippet": row.latest.snippet,
                        "receivedAt": row.latest.received_at,
                        "messageCount": row.message_count,
                        "unreadCount": row.unread_count,
                    }))
                    .collect::<Vec<_>>()
            ))
        }
        Command::Sync(duration) => {
            tokio::time::sleep(duration).await;
            Ok(account_status(runtime))
        }
    }
}

fn account_status(runtime: &MailRuntime) -> Value {
    let snapshot = runtime.accounts().status().snapshot();
    json!(
        snapshot
            .accounts
            .iter()
            .map(|account| json!({
                "accountId": account.id.0,
                "email": account.email,
                "authentication": format!("{:?}", account.authentication),
                "connection": format!("{:?}", account.connection),
                "syncFailed": account.sync_failed,
                "lastSyncedAt": account.last_synced_at,
                "remoteRevocationPending": account.remote_revocation_pending,
            }))
            .collect::<Vec<_>>()
    )
}
