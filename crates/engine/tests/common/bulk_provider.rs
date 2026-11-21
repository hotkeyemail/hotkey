//! A scalable synthetic provider for the storage gate: a Gmail-like account whose
//! messages are generated from their number, so a hundred thousand of them cost no
//! memory and every request is constant time. The engine, not this fake, is what
//! the gate measures.
//!
//! Message `n` (1-based; larger is newer) has a deterministic subject, sender and
//! body. Most bodies are a few kilobytes; every 97th is 64 KB, like a long thread
//! or a newsletter. Every 50th mentions an address and an identifier, so search
//! has code-like words to find. More messages can arrive while a sync is running.
#![allow(
    dead_code,
    reason = "each test binary uses a different part of this helper"
)]

use std::sync::atomic::{AtomicU64, Ordering};

use hotkey_engine::provider::{
    Changes, ListedPage, MailProvider, ProviderError, ProviderFuture, RemoteMailbox, RemoteState,
};
use hotkey_engine::{Capabilities, Role};

pub const SCOPE: &str = "all";
const WORDS: [&str; 24] = [
    "quarterly",
    "report",
    "invoice",
    "meeting",
    "schedule",
    "review",
    "deploy",
    "release",
    "customer",
    "contract",
    "budget",
    "feedback",
    "draft",
    "approval",
    "travel",
    "lunch",
    "security",
    "update",
    "roadmap",
    "support",
    "design",
    "launch",
    "payment",
    "reminder",
];

pub struct BulkProvider {
    /// How many messages exist now.
    count: AtomicU64,
}

fn number_of(reference: &str) -> Result<u64, ProviderError> {
    reference
        .strip_prefix('m')
        .and_then(|digits| digits.parse().ok())
        .ok_or(ProviderError::Failed)
}

impl BulkProvider {
    pub fn new(count: u64) -> Self {
        Self {
            count: AtomicU64::new(count),
        }
    }

    pub fn count(&self) -> u64 {
        self.count.load(Ordering::SeqCst)
    }

    /// New mail arrives.
    pub fn deliver(&self, more: u64) {
        self.count.fetch_add(more, Ordering::SeqCst);
    }

    fn word(n: u64, offset: u64) -> &'static str {
        // A cheap deterministic scramble so neighbouring messages differ.
        let mixed = n.wrapping_mul(2_654_435_761).wrapping_add(offset * 40_503);
        WORDS[usize::try_from(mixed % WORDS.len() as u64).unwrap_or(0)]
    }

    fn subject(n: u64) -> String {
        format!("{} {} #{n}", Self::word(n, 1), Self::word(n, 2))
    }

    pub fn raw_message(n: u64) -> Vec<u8> {
        let sender = n % 500;
        let size = if n.is_multiple_of(97) {
            64 * 1024
        } else {
            1024 + usize::try_from(n % 5).unwrap_or(0) * 1024
        };
        let mut body = String::with_capacity(size + 64);
        let mut offset = 3;
        while body.len() < size {
            body.push_str(Self::word(n, offset));
            body.push(' ');
            offset += 1;
            if offset % 12 == 0 {
                body.push_str("\r\n");
            }
        }
        if n.is_multiple_of(50) {
            body.push_str(&format!(
                "\r\nPlease check account_id for user{n}@example.test.\r\n"
            ));
        }
        format!(
            "From: Sender {sender} <sender{sender}@example.test>\r\n\
             Subject: {}\r\n\
             Message-ID: <m{n}@example.test>\r\n\
             \r\n\
             {body}\r\n",
            Self::subject(n)
        )
        .into_bytes()
    }

    fn state(n: u64) -> RemoteState {
        RemoteState {
            reference: format!("m{n}"),
            thread: Some(format!("t{}", n / 3)),
            mailboxes: vec!["INBOX".to_owned()],
            unread: n.is_multiple_of(3),
            received_at: i64::try_from(n).unwrap_or(i64::MAX).saturating_mul(1000),
        }
    }
}

impl MailProvider for BulkProvider {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            read_inbox: true,
            organize: true,
            multi_membership: true,
        }
    }

    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        Box::pin(async {
            let mailbox = |reference: &str, role| RemoteMailbox {
                reference: reference.to_owned(),
                name: reference.to_owned(),
                role,
                ..RemoteMailbox::default()
            };
            Ok(vec![
                mailbox("INBOX", Some(Role::Inbox)),
                mailbox("TRASH", Some(Role::Trash)),
            ])
        })
    }

    fn scopes(&self) -> ProviderFuture<'_, Vec<String>> {
        Box::pin(async { Ok(vec![SCOPE.to_owned()]) })
    }

    /// The cursor is how many messages existed when it was taken.
    fn current_cursor<'a>(&'a self, _scope: &'a str) -> ProviderFuture<'a, String> {
        Box::pin(async { Ok(self.count().to_string()) })
    }

    fn changes_since<'a>(
        &'a self,
        _scope: &'a str,
        cursor: &'a str,
    ) -> ProviderFuture<'a, Changes> {
        Box::pin(async move {
            let since: u64 = cursor.parse().map_err(|_| ProviderError::Failed)?;
            let now = self.count();
            Ok(Changes {
                changed: (since + 1..=now).map(|n| format!("m{n}")).collect(),
                removed: Vec::new(),
                cursor: now.to_string(),
            })
        })
    }

    /// Newest first. The page token is the number of the next message to list, so
    /// mail arriving meanwhile never shifts a page.
    fn list<'a>(
        &'a self,
        _scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, ListedPage> {
        Box::pin(async move {
            let start: u64 = match page {
                Some(token) => token.parse().map_err(|_| ProviderError::Failed)?,
                None => self.count(),
            };
            let limit = u64::from(limit);
            let end = start.saturating_sub(limit);
            let references = (end + 1..=start).rev().map(|n| format!("m{n}")).collect();
            Ok(ListedPage {
                references,
                next_page: (end > 0).then(|| end.to_string()),
            })
        })
    }

    fn states<'a>(
        &'a self,
        _scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteState>> {
        Box::pin(async move {
            references
                .iter()
                .map(|reference| number_of(reference).map(Self::state))
                .collect()
        })
    }

    fn raw<'a>(&'a self, _scope: &'a str, reference: &'a str) -> ProviderFuture<'a, Vec<u8>> {
        Box::pin(async move { Ok(Self::raw_message(number_of(reference)?)) })
    }
}
