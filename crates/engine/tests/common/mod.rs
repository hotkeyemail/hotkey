//! An engine over real, disposable SQLite databases, seeded with synthetic mail.
#![allow(
    dead_code,
    reason = "each test binary uses a different part of this helper"
)]

use std::error::Error as StdError;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use hotkey_engine::{
    AccountId, AccountProfile, Capabilities, Engine, Folder, Message, MessageId, MessageState,
    MessageTarget,
};

pub type TestResult = Result<(), Box<dyn StdError>>;

/// Both capabilities on, as a provider account has them.
pub const FULL_ACCESS: Capabilities = Capabilities {
    read_inbox: true,
    organize: true,
};

pub fn target(account_id: u32, message_id: u32) -> MessageTarget {
    MessageTarget {
        account_id: AccountId(account_id),
        message_id: MessageId(message_id),
    }
}

pub fn profile(label: &str, capabilities: Capabilities) -> AccountProfile {
    AccountProfile {
        label: label.into(),
        provider_label: "Test".into(),
        capabilities,
    }
}

/// Synthetic message `id` for `account_label`, unread in the inbox.
pub fn synthetic_message(id: u32, account_label: &str) -> Message {
    Message {
        id: MessageId(id),
        sender: format!("Sender {id} · {account_label}"),
        subject: format!("Subject {id}"),
        body: "Synthetic body, never real mail.".into(),
        state: MessageState {
            folder: Folder::Inbox,
            unread: true,
        },
    }
}

/// An engine whose accounts directory is deleted when this is dropped.
pub struct TestEngine {
    pub engine: Engine,
    pub accounts_directory: PathBuf,
}

impl TestEngine {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let accounts_directory = std::env::temp_dir().join(format!(
            "hotkey-engine-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&accounts_directory);
        Self {
            engine: Engine::new(accounts_directory.clone()),
            accounts_directory,
        }
    }

    /// Opens account `id` with full access and `message_count` synthetic messages.
    pub async fn with_account(
        self,
        id: u32,
        label: &str,
        message_count: u32,
    ) -> Result<Self, Box<dyn StdError>> {
        self.engine
            .open_account(AccountId(id), profile(label, FULL_ACCESS))
            .await?;
        let messages: Vec<Message> = (0..message_count)
            .map(|message_id| synthetic_message(message_id, label))
            .collect();
        self.engine.add_messages(AccountId(id), &messages).await?;
        Ok(self)
    }
}

impl Drop for TestEngine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.accounts_directory);
    }
}
