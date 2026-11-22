//! Engines over disposable mail databases, seeded with synthetic messages, for
//! transport tests. Never real mail.
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use hotkey_engine::{
    AccountId, AccountProfile, Capabilities, Engine, MailboxId, NewMailbox, NewMessage,
    ReplyHeaders, Role,
};

/// The Inbox of every seeded account: the first mailbox stored.
pub const INBOX: MailboxId = MailboxId(1);
/// The Trash mailbox of every seeded account.
pub const TRASH: MailboxId = MailboxId(2);
/// The Starred mailbox of every seeded account, stored after Inbox and Trash.
pub const STARRED: MailboxId = MailboxId(3);
/// An account label ("Receipts") that no seeded message carries.
pub const LABEL: MailboxId = MailboxId(4);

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

/// Opens each `(account id, message count)` as a Gmail-like account with Inbox,
/// Trash, Starred and a "Receipts" label, holding that many synthetic unread Inbox
/// messages with IDs from 1. Each account can send as `account-<id>@example.test`.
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
        let account = AccountId(account_id);
        let profile = AccountProfile {
            label: format!("Account {account_id}"),
            provider_label: "Test".into(),
            capabilities: Capabilities {
                read_inbox: true,
                organize: true,
                multi_membership: true,
            },
            address: Some(format!("account-{account_id}@example.test")),
        };
        test.engine.open_account(account, profile).await?;
        let role_mailbox = |name: &str, role| NewMailbox {
            name: name.into(),
            role: Some(role),
            provider_ref: None,
            ..NewMailbox::default()
        };
        test.engine
            .add_mailboxes(
                account,
                &[
                    role_mailbox("Inbox", Role::Inbox),
                    role_mailbox("Trash", Role::Trash),
                    role_mailbox("Starred", Role::Starred),
                    NewMailbox {
                        name: "Receipts".into(),
                        role: None,
                        provider_ref: Some("Label_receipts".into()),
                        ..NewMailbox::default()
                    },
                ],
            )
            .await?;
        // Later messages arrived earlier, so newest-first pages list them in ID order.
        let messages: Vec<NewMessage> = (1..=message_count)
            .map(|index| NewMessage {
                received_at: -i64::from(index),
                sender: hotkey_engine::mime::Address {
                    name: Some(format!("Sender {index}")),
                    address: format!("sender{index}@example.test"),
                },
                subject: format!("Subject {index}"),
                body: "Synthetic body".into(),
                unread: true,
                mailboxes: vec![INBOX],
                provider_thread: None,
                location: None,
                rfc_message_id: None,
                reply_headers: ReplyHeaders::default(),
                sender_authenticated: false,
            })
            .collect();
        test.engine.add_messages(account, &messages).await?;
    }
    Ok(test)
}
