//! Framework-independent local mailbox queries and account selection.
//!
//! This initial read-only seam is not a synchronization/provider protocol API.
//! Queries read local state; future network adapters must synchronize off the UI
//! thread rather than putting network I/O in these methods.

pub mod account;
mod organize;
mod session;
pub mod synthetic;

pub use organize::{Change, Command, Folder, MessageState, Outcome};
pub use session::{DraftPreview, ReplyMode, SessionPreview};

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

/// An application-owned account identity, independent of provider identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AccountId(pub u32);

/// An application-owned message identity, scoped to an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MessageId(pub u32);

/// A message identity is meaningful only alongside its account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MessageTarget {
    pub account_id: AccountId,
    pub message_id: MessageId,
}

/// Only capabilities exercised by this slice; extend alongside real workflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub read_inbox: bool,
    /// Moving messages between folders and changing their read state.
    pub organize: bool,
}

/// Display metadata; provider labels do not select behavior or encode IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: AccountId,
    pub label: String,
    pub provider_label: String,
    pub capabilities: Capabilities,
}

/// Plain text only. Do not log or debug-serialize message content.
#[derive(Clone, PartialEq, Eq)]
pub struct Message {
    pub id: MessageId,
    pub sender: String,
    pub subject: String,
    pub body: String,
    pub state: MessageState,
}

/// A bounded range, validated before it reaches a mailbox implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    offset: u32,
    limit: u32,
}

impl PageRequest {
    pub const MAX_LIMIT: u32 = 100;

    /// # Errors
    /// Returns `InvalidPage` unless the limit is in 1..=100.
    pub fn new(offset: u32, limit: u32) -> Result<Self, Error> {
        if !(1..=Self::MAX_LIMIT).contains(&limit) {
            return Err(Error::InvalidPage);
        }
        Ok(Self { offset, limit })
    }

    pub fn offset(self) -> u32 {
        self.offset
    }

    pub fn limit(self) -> u32 {
        self.limit
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Page {
    pub messages: Vec<Message>,
    pub total: u32,
}

/// Sanitized failures, carrying no message content or provider diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidPage,
    UnknownAccount,
    DuplicateAccount,
    ReadUnavailable,
    MessageNotFound,
    SourceUnavailable,
    PreviewTooLarge,
    SessionUnavailable,
    OrganizeUnavailable,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidPage => "page limit must be between 1 and 100",
            Self::UnknownAccount => "account not found",
            Self::DuplicateAccount => "account already registered",
            Self::ReadUnavailable => "inbox reading is unavailable for this account",
            Self::MessageNotFound => "message not found",
            Self::SourceUnavailable => "local mailbox is unavailable",
            Self::PreviewTooLarge => "temporary preview exceeds its size limit",
            Self::SessionUnavailable => "temporary preview is unavailable",
            Self::OrganizeUnavailable => "organizing messages is unavailable for this account",
        })
    }
}

impl std::error::Error for Error {}

/// The future a [`Mailbox`] returns. Boxed so mailboxes of different types can
/// be registered side by side; the engine depends on no async runtime.
pub type MailboxFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, Error>> + Send + 'a>>;

/// Minimal extension seam for heterogeneous account-local mailbox sources.
///
/// Implementations must return at most `request.limit()` messages, list only
/// messages in [`Folder::Inbox`] from `inbox`, preserve stable account-local IDs,
/// and avoid network I/O. Storage-backed mailboxes must do their I/O
/// asynchronously or off the calling thread; never block the caller. This is not a public plugin
/// API or a finalized interface for Gmail/IMAP synchronization.
///
/// Methods may fail with `SourceUnavailable`; callers must surface failures.
pub trait Mailbox: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    fn inbox(&self, request: PageRequest) -> MailboxFuture<'_, Page>;
    fn message(&self, id: MessageId) -> MailboxFuture<'_, Message>;

    /// Atomically replaces the message's state with `change.apply_to(current)`
    /// and records that change for synchronization, returning the state from
    /// before the change. Record nothing when the state would not change.
    ///
    /// Return `Ok` only once both the state and the pending change are saved;
    /// on failure, neither may be. Callers reach this through
    /// [`Engine::execute`], which checks the `organize` capability first.
    fn record(&self, id: MessageId, change: Change) -> MailboxFuture<'_, MessageState>;
}

struct RegisteredAccount {
    account: Account,
    mailbox: Box<dyn Mailbox>,
}

/// Owns account routing. There is no global "current provider" singleton.
#[derive(Default)]
pub struct Engine {
    accounts: BTreeMap<AccountId, RegisteredAccount>,
    session: Mutex<session::Session>,
}

impl Engine {
    /// Registers one account and its local source without replacing other data.
    ///
    /// # Errors
    /// Returns `DuplicateAccount` if this identity is already registered.
    pub fn register(
        &mut self,
        id: AccountId,
        label: String,
        provider_label: String,
        mailbox: impl Mailbox + 'static,
    ) -> Result<(), Error> {
        use std::collections::btree_map::Entry;
        match self.accounts.entry(id) {
            Entry::Occupied(_) => Err(Error::DuplicateAccount),
            Entry::Vacant(entry) => {
                entry.insert(RegisteredAccount {
                    account: Account {
                        id,
                        label,
                        provider_label,
                        capabilities: mailbox.capabilities(),
                    },
                    mailbox: Box::new(mailbox),
                });
                Ok(())
            }
        }
    }

    pub fn accounts(&self) -> Vec<Account> {
        self.accounts.values().map(|a| a.account.clone()).collect()
    }

    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable`, or a local source failure.
    pub async fn inbox(&self, account: AccountId, request: PageRequest) -> Result<Page, Error> {
        self.readable(account)?.inbox(request).await
    }

    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable`, `MessageNotFound`, or a
    /// local source failure. Message IDs are always resolved within the account.
    pub async fn message(&self, account: AccountId, message: MessageId) -> Result<Message, Error> {
        self.readable(account)?.message(message).await
    }

    fn readable(&self, id: AccountId) -> Result<&dyn Mailbox, Error> {
        let entry = self.accounts.get(&id).ok_or(Error::UnknownAccount)?;
        if !entry.mailbox.capabilities().read_inbox {
            return Err(Error::ReadUnavailable);
        }
        Ok(entry.mailbox.as_ref())
    }
}
