//! Engines over disposable mail databases, seeded with synthetic messages, for
//! transport tests. Never real mail.
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use hotkey_engine::{
    AccountId, AccountProfile, Capabilities, Engine, Folder, Message, MessageId, MessageState,
};

/// An engine whose accounts directory is deleted when this is dropped.
pub struct TestMail {
    pub engine: Engine,
    directory: PathBuf,
}

impl Drop for TestMail {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

/// Opens each `(account id, message count)` with synthetic unread inbox messages.
pub async fn engine_with_mail(
    accounts: &[(u32, u32)],
) -> Result<TestMail, Box<dyn std::error::Error>> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let directory = std::env::temp_dir().join(format!(
        "hotkey-desktop-mail-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&directory);
    let test = TestMail {
        engine: Engine::new(directory.clone()),
        directory,
    };
    for &(account_id, message_count) in accounts {
        let profile = AccountProfile {
            label: format!("Account {account_id}"),
            provider_label: "Test".into(),
            capabilities: Capabilities {
                read_inbox: true,
                organize: true,
            },
        };
        test.engine
            .open_account(AccountId(account_id), profile)
            .await?;
        let messages: Vec<Message> = (0..message_count)
            .map(|id| Message {
                id: MessageId(id),
                sender: format!("Sender {id}"),
                subject: format!("Subject {id}"),
                body: "Synthetic body".into(),
                state: MessageState {
                    folder: Folder::Inbox,
                    unread: true,
                },
            })
            .collect();
        test.engine
            .add_messages(AccountId(account_id), &messages)
            .await?;
    }
    Ok(test)
}
