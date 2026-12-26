//! An engine over real, disposable SQLite databases, seeded with synthetic mail.
#![allow(
    dead_code,
    reason = "each test binary uses a different part of this helper"
)]

pub mod bulk_provider;
pub mod fake_provider;
pub mod lane_probe;
pub mod sim_gmail;

use std::error::Error as StdError;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use hotkey_engine::{
    AccountId, AccountProfile, Capabilities, ConversationScope, Engine, Error, MailboxId, Message,
    MessageId, MessageTarget, NewMailbox, NewMessage, PagePosition, PageRequest, ReplyHeaders,
    Role,
};

pub type TestResult = Result<(), Box<dyn StdError>>;

/// Everything on, as a Gmail account has it: labels, so several mailboxes each.
pub const FULL_ACCESS: Capabilities = Capabilities {
    read_inbox: true,
    organize: true,
    multi_membership: true,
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
        address: Some("me@example.test".into()),
    }
}

/// Synthetic message number `index` for `account_label`, unread in `mailboxes`.
/// Later indexes arrived earlier, so newest-first lists show them in index order.
pub fn synthetic_message(index: u32, account_label: &str, mailboxes: &[MailboxId]) -> NewMessage {
    NewMessage {
        received_at: -i64::from(index),
        sender: hotkey_engine::mime::Address {
            name: Some(format!("Sender {index}")),
            address: format!(
                "sender{index}@{}.example.test",
                account_label.to_lowercase()
            ),
        },
        subject: format!("Subject {index}"),
        body: "Synthetic body, never real mail.".into(),
        unread: true,
        mailboxes: mailboxes.to_vec(),
        provider_thread: None,
        location: None,
        rfc_message_id: None,
        reply_headers: ReplyHeaders::default(),
    }
}

/// The Inbox and Trash labels of a Gmail-like account.
pub fn label_mailboxes() -> Vec<NewMailbox> {
    vec![
        NewMailbox {
            name: "Inbox".into(),
            role: Some(Role::Inbox),
            provider_ref: Some("INBOX".into()),
            ..NewMailbox::default()
        },
        NewMailbox {
            name: "Trash".into(),
            role: Some(Role::Trash),
            provider_ref: Some("TRASH".into()),
            ..NewMailbox::default()
        },
    ]
}

/// Every message in the account's Inbox, for tests about single messages.
///
/// They are read as the app reads them: every page of the conversation list, then each
/// conversation. They keep the list's order, with the newest message of a conversation
/// first. The list leaves out reminded conversations, so this does too.
///
/// # Errors
/// Returns the engine's error when the list, a conversation or the mailboxes cannot be read.
pub async fn inbox_messages(engine: &Engine, account: AccountId) -> Result<Vec<Message>, Error> {
    let scope = ConversationScope::Mailbox {
        account,
        mailbox: None,
    };
    let mut messages = Vec::new();
    let mut position = PagePosition::Newest;
    loop {
        let request = PageRequest::new(position, PageRequest::MAX_LIMIT)?;
        let page = engine.conversation_page(scope, request).await?;
        for conversation in &page.conversations {
            let thread = engine.thread(account, conversation.thread_id).await?;
            messages.extend(thread.into_iter().rev());
        }
        match page.older {
            Some(older) => position = PagePosition::OlderThan(older),
            None => break,
        }
    }
    let mailboxes = engine.mailboxes(account).await?;
    let inbox = mailboxes
        .iter()
        .find(|mailbox| mailbox.role == Some(Role::Inbox))
        .map(|mailbox| mailbox.id);
    messages.retain(|message| inbox.is_some_and(|inbox| message.mailboxes.contains(&inbox)));
    Ok(messages)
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

    /// Opens account `id` with full access, Inbox and Trash, and `message_count`
    /// synthetic Inbox messages. Their IDs are `1..=message_count`, and the Inbox
    /// lists them in ID order.
    pub async fn with_account(
        self,
        id: u32,
        label: &str,
        message_count: u32,
    ) -> Result<Self, Box<dyn StdError>> {
        self.engine
            .open_account(AccountId(id), profile(label, FULL_ACCESS))
            .await?;
        let mailboxes = self
            .engine
            .add_mailboxes(AccountId(id), &label_mailboxes())
            .await?;
        let inbox = mailboxes[0];
        let messages: Vec<NewMessage> = (1..=message_count)
            .map(|index| synthetic_message(index, label, &[inbox]))
            .collect();
        let ids = self.engine.add_messages(AccountId(id), &messages).await?;
        let expected: Vec<MessageId> = (1..=message_count).map(MessageId).collect();
        assert_eq!(ids, expected, "a fresh account numbers messages from 1");
        Ok(self)
    }
}

impl Drop for TestEngine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.accounts_directory);
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with 76-character lines, for building attachments in raw messages.
pub fn base64_lines(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 4 / 3 + bytes.len() / 57 * 2 + 4);
    let mut column = 0;
    for chunk in bytes.chunks(3) {
        let triple = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let value =
            (u32::from(triple[0]) << 16) | (u32::from(triple[1]) << 8) | u32::from(triple[2]);
        for position in 0..4 {
            if position <= chunk.len() {
                let index = usize::try_from((value >> (18 - 6 * position)) & 63).unwrap_or(0);
                text.push(char::from(BASE64[index]));
            } else {
                text.push('=');
            }
        }
        column += 4;
        if column == 76 {
            text.push_str("\r\n");
            column = 0;
        }
    }
    text
}

/// A raw message with a text part and one attachment.
pub fn message_with_attachment(subject: &str, file_name: &str, content: &[u8]) -> Vec<u8> {
    format!(
        "From: Fixture Sender <sender@example.test>\r\n\
Subject: {subject}\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"BOUNDARY\"\r\n\
\r\n\
--BOUNDARY\r\n\
Content-Type: text/plain\r\n\
\r\n\
Body of {subject}.\r\n\
--BOUNDARY\r\n\
Content-Type: application/octet-stream\r\n\
Content-Disposition: attachment; filename=\"{file_name}\"\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
{}\r\n\
--BOUNDARY--\r\n",
        base64_lines(content)
    )
    .into_bytes()
}
