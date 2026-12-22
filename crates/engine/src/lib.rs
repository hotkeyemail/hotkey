//! Framework-independent mail behavior: accounts' local mail storage, queries and
//! organizing commands.
//!
//! The account lifecycle (`hotkey-mail`) decides which accounts exist and opens or
//! removes them here; the engine owns everything about their mail. Queries read
//! local state; synchronization with providers will run off the UI thread rather
//! than putting network I/O in these methods.

pub mod account;
mod attachments;
pub mod budget;
mod calendar;
pub mod conflict;
mod conversations;
mod drafts;
mod file_store;
mod folders;
mod html;
mod incoming_alerts;
mod intent;
mod mailbox;
pub mod mime;
pub mod notification;
mod organize;
mod outbox;
mod outgoing;
mod page;
pub mod provider;
mod raw_message;
mod raw_mime;
mod recipients;
mod registry;
mod reminders;
mod reply;
mod rich_body;
mod search;
mod signals;
mod storage_events;
mod store;
mod sync;
mod threads;
mod unsubscribe;

pub use attachments::{
    Attachment, AttachmentId, AttachmentSource, DEFAULT_ATTACHMENT_CACHE_BYTES, DraftAttachment,
    DraftAttachmentId, EvictionReport, MAX_ATTACHMENT_BYTES, MAX_DRAFT_ATTACHMENT_BYTES,
    MAX_DRAFT_ATTACHMENT_COUNT, MAX_DRAFT_ATTACHMENTS_TOTAL_BYTES, SweepSummary,
};
pub use calendar::{RsvpResponse, ThreadInvite};
pub use conversations::{Conversation, ConversationPage, ConversationScope, MailboxUnreadCount};
pub use drafts::{DraftEntry, DraftId};
pub use incoming_alerts::{IncomingAlert, IncomingAlerts};
pub use intent::{Intelligence, IntentAction, IntentReading, ModelCheck, ThreadIntent};
pub use mailbox::{Category, Mailbox, MailboxId, MailboxKind, NewMailbox, Role, StarColor};
pub use notification::ChannelMode;
pub use organize::{Change, Command, Folder, MessageState, Outcome};
pub use outbox::{OperationId, OperationKind, OperationState, OutboxEntry, OutboxPage};
pub use outgoing::{
    DEFAULT_UNDO_WINDOW, Draft, MAX_UNDO_WINDOW, OutgoingEntry, OutgoingId, OutgoingState,
    RestoredDraft,
};
pub use page::{Page, PageCursor, PagePosition, PageRequest};
pub use registry::{AccountProfile, NeedsAttention, UnsentWork};
pub use reminders::{Reminder, ReminderChange, ReminderCounts};
pub use reply::ReplyMode;
pub use search::{ConversationSearchResults, MAX_SEARCH_RESULTS, SearchScope};
pub use signals::{Signal, SignalKind};
pub use storage_events::{StorageEvent, StorageProblem};
pub use store::database;
pub use sync::{
    AccountStats, SyncActivity, SyncCoverage, SyncEvent, SyncFailure, SyncObserver, SyncSettings,
};
pub use threads::{RecordedChange, ThreadOutcome};

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use store::{AccountStore, StoreError};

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

/// An application-owned thread identity, scoped to an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ThreadId(pub u32);

/// Only capabilities exercised so far; extend alongside real workflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub read_inbox: bool,
    /// Moving messages between mailboxes and changing their read state.
    pub organize: bool,
    /// A message can be in several mailboxes at once (Gmail labels). Without it,
    /// each message is in exactly one mailbox (IMAP folders).
    pub multi_membership: bool,
}

/// Display metadata; provider labels do not select behavior or encode IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: AccountId,
    pub label: String,
    pub provider_label: String,
    pub capabilities: Capabilities,
    /// The account's own address, the sender of outgoing mail.
    pub address: Option<String>,
}

/// A logical message as a reader shows it: one per account, however many server
/// copies it has. Plain text only. Do not log or debug-serialize message content.
#[derive(Clone, PartialEq, Eq)]
pub struct Message {
    pub id: MessageId,
    pub thread_id: ThreadId,
    /// When the message arrived, in milliseconds since the Unix epoch.
    pub received_at: i64,
    /// The `From` mailbox. The address is empty only for messages with no readable
    /// sender, and the name is `None` when the sender gave none.
    pub sender: mime::Address,
    pub subject: String,
    pub body: String,
    /// False while only headers have been downloaded.
    pub body_complete: bool,
    /// The `To` and `Cc` mailboxes. Empty until the body is downloaded, and for
    /// messages stored before recipients were kept.
    pub to: Vec<mime::Address>,
    pub cc: Vec<mime::Address>,
    /// Every mailbox the message is in, in ID order.
    pub mailboxes: Vec<MailboxId>,
    pub state: MessageState,
}

/// A message as a list row shows it: everything but the body, which a list never
/// needs. Do not log or debug-serialize message content.
#[derive(Clone, PartialEq, Eq)]
pub struct MessageSummary {
    pub id: MessageId,
    pub thread_id: ThreadId,
    /// When the message arrived, in milliseconds since the Unix epoch.
    pub received_at: i64,
    pub sender: mime::Address,
    pub subject: String,
    /// A plain-text preview of the body, at most 200 characters; empty until the
    /// body is downloaded.
    pub snippet: String,
    /// False while only headers have been downloaded.
    pub body_complete: bool,
    /// Every mailbox the message is in, in ID order.
    pub mailboxes: Vec<MailboxId>,
    pub state: MessageState,
}

/// Where a message lives on the server: the sync scope (the account for Gmail, a
/// folder for IMAP) and the copy within it. Both are opaque provider references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLocation {
    pub scope: String,
    pub reference: String,
}

/// A message to store, as synchronization (or a test) describes it. The engine
/// assigns its ID. Plain text only; never logged.
#[derive(Clone, PartialEq, Eq)]
pub struct NewMessage {
    pub received_at: i64,
    pub sender: mime::Address,
    pub subject: String,
    pub body: String,
    pub unread: bool,
    pub mailboxes: Vec<MailboxId>,
    /// The provider's thread identity. Without one the message starts its own
    /// thread; header-based threading arrives with MIME parsing.
    pub provider_thread: Option<String>,
    /// A message whose location is already stored is not stored again.
    pub location: Option<RemoteLocation>,
    /// The `Message-ID` header without angle brackets.
    pub rfc_message_id: Option<String>,
    /// Empty until the body is downloaded.
    pub reply_headers: ReplyHeaders,
}

/// What a reply to a message needs from its headers, and the unsubscribe method it offers. Message content: no `Debug`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ReplyHeaders {
    /// Where replies go: the `Reply-To` addresses, else the `From` addresses.
    pub reply_to: Vec<mime::Address>,
    /// The `To` then `Cc` addresses, for "reply all".
    pub recipients: Vec<mime::Address>,
    /// The `To` and `Cc` lists on their own, for the reader.
    pub to: Vec<mime::Address>,
    pub cc: Vec<mime::Address>,
    /// The thread's earlier Message-IDs, oldest first, without angle brackets.
    pub references: Vec<String>,
    /// How the message offers to end a subscription, from its `List-Unsubscribe` headers.
    pub unsubscribe: Option<mime::Unsubscribe>,
}

impl ReplyHeaders {
    fn of(parsed: &mime::ParsedMessage) -> Self {
        Self {
            reply_to: parsed.reply_to.clone(),
            recipients: parsed.recipients.clone(),
            to: parsed.to.clone(),
            cc: parsed.cc.clone(),
            references: parsed.references.clone(),
            unsubscribe: parsed.unsubscribe.clone(),
        }
    }
}

/// Sanitized failures, carrying no message content or provider diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidPage,
    UnknownAccount,
    ReadUnavailable,
    MessageNotFound,
    MailboxNotFound,
    /// The account's local mail storage could not be opened, read or written.
    SourceUnavailable,
    OrganizeUnavailable,
    OperationUnavailable,
    OperationInProgress,
    /// A recipient list could not be read, or a message has no recipient.
    InvalidRecipients,
    /// The account cannot send mail.
    SendUnavailable,
    /// A message's subject, recipients or text exceed what one message may hold.
    MessageTooLarge,
    /// The provider could not be asked right now (offline, signed out, throttled).
    /// Nothing changed; try again.
    ProviderUnavailable,
    /// The label name is empty, too long, already used, or refused by the provider,
    /// or the label is not one the person can change.
    FolderRejected,
    /// The message has no complete raw copy stored (or it is damaged).
    RawCopyUnavailable,
    /// The attachment is not one of the message's.
    AttachmentNotFound,
    /// The attachment is larger than the engine will hold in memory or store.
    AttachmentTooLarge,
    /// The provider no longer has the message the attachment belongs to, so its
    /// bytes cannot be fetched.
    AttachmentUnavailable,
    /// The attachment file store could not be written (for example the disk is
    /// full). Nothing was acknowledged.
    AttachmentStorageUnavailable,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidPage => "the page limit or position is invalid",
            Self::UnknownAccount => "account not found",
            Self::ReadUnavailable => "inbox reading is unavailable for this account",
            Self::MessageNotFound => "message not found",
            Self::MailboxNotFound => "mailbox not found",
            Self::SourceUnavailable => "local mailbox is unavailable",
            Self::OrganizeUnavailable => "organizing messages is unavailable for this account",
            Self::OperationUnavailable => "this operation is no longer available",
            Self::OperationInProgress => "this operation is being confirmed by the provider",
            Self::InvalidRecipients => "a recipient is not a valid address",
            Self::SendUnavailable => "sending is unavailable for this account",
            Self::MessageTooLarge => "the message is too large to send",
            Self::ProviderUnavailable => "the provider could not be reached",
            Self::FolderRejected => "that label name or label cannot be used",
            Self::RawCopyUnavailable => "the message has no complete raw copy stored",
            Self::AttachmentNotFound => "attachment not found",
            Self::AttachmentTooLarge => "the attachment is too large",
            Self::AttachmentUnavailable => "the attachment is no longer available",
            Self::AttachmentStorageUnavailable => "attachment storage is unavailable",
        })
    }
}

impl std::error::Error for Error {}

impl From<StoreError> for Error {
    fn from(_: StoreError) -> Self {
        Self::SourceUnavailable
    }
}

/// An account the engine has open. `store` is `None` when its database could not
/// be opened; the account stays listed so the failure is visible, and every mail
/// operation on it fails with `SourceUnavailable`.
struct OpenAccount {
    account: Account,
    store: Option<Arc<AccountStore>>,
    /// Why `store` is `None`.
    problem: Option<StorageProblem>,
}

/// Owns the open accounts and their mail. There is no global "current account".
pub struct Engine {
    /// Each account's mail lives in `accounts_directory/<account id>/`.
    accounts_directory: PathBuf,
    /// Held only to look up or replace entries, never across an await.
    accounts: RwLock<BTreeMap<AccountId, Arc<OpenAccount>>>,
    /// Serializes opening and removing accounts, which await file and database work.
    membership: tokio::sync::Mutex<()>,
    /// Running synchronization workers, at most one per account.
    workers: tokio::sync::Mutex<BTreeMap<AccountId, sync::Worker>>,
    /// Each open account's stored-mail analysis, which needs no provider.
    signal_tasks: tokio::sync::Mutex<BTreeMap<AccountId, signals::BackfillTask>>,
    /// The on-device model, when configured, and its one running request.
    intent: std::sync::Mutex<intent::IntentState>,
    /// The settings last given to [`Engine::update_sync_settings`]; workers started
    /// afterwards use them instead of the ones their caller read at launch.
    updated_sync_settings: std::sync::Mutex<Option<SyncSettings>>,
    mail_revisions: tokio::sync::watch::Sender<BTreeMap<AccountId, u64>>,
    /// The size budget, in bytes, for downloaded attachments that may be evicted.
    attachment_cache_limit: std::sync::atomic::AtomicU64,
    storage_events: tokio::sync::broadcast::Sender<StorageEvent>,
}

impl Engine {
    /// An engine with no open accounts, keeping account mail under
    /// `accounts_directory`. Use an application-owned directory.
    pub fn new(accounts_directory: PathBuf) -> Self {
        let (mail_revisions, _) = tokio::sync::watch::channel(BTreeMap::new());
        Self {
            accounts_directory,
            accounts: RwLock::default(),
            membership: tokio::sync::Mutex::default(),
            workers: tokio::sync::Mutex::default(),
            signal_tasks: tokio::sync::Mutex::default(),
            intent: std::sync::Mutex::default(),
            updated_sync_settings: std::sync::Mutex::default(),
            mail_revisions,
            attachment_cache_limit: std::sync::atomic::AtomicU64::new(
                DEFAULT_ATTACHMENT_CACHE_BYTES,
            ),
            storage_events: tokio::sync::broadcast::channel(64).0,
        }
    }

    /// Latest account revisions. Slow listeners observe the latest map and can
    /// refetch changed account snapshots without receiving any message content.
    pub fn subscribe_mail_changes(&self) -> tokio::sync::watch::Receiver<BTreeMap<AccountId, u64>> {
        self.mail_revisions.subscribe()
    }

    pub fn accounts(&self) -> Vec<Account> {
        match self.accounts.read() {
            Ok(accounts) => accounts.values().map(|open| open.account.clone()).collect(),
            // A poisoned lock means a panic while replacing an entry; report no
            // accounts rather than possibly inconsistent ones.
            Err(_) => Vec::new(),
        }
    }

    /// One page of the account's Inbox, newest first.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable`, `InvalidPage` for a cursor
    /// from another account, or `SourceUnavailable`.
    pub async fn inbox(&self, account: AccountId, request: PageRequest) -> Result<Page, Error> {
        if request
            .cursor_account()
            .is_some_and(|cursor| cursor != account)
        {
            return Err(Error::InvalidPage);
        }
        let store = self.readable(account)?;
        Ok(store.inbox_page(account, request).await?)
    }

    /// One page of any of the account's mailboxes (Sent, Trash, a label), newest
    /// first.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable`, `MailboxNotFound`,
    /// `InvalidPage` for a cursor from another account, or `SourceUnavailable`.
    pub async fn mailbox_page(
        &self,
        account: AccountId,
        mailbox: MailboxId,
        request: PageRequest,
    ) -> Result<Page, Error> {
        if request
            .cursor_account()
            .is_some_and(|cursor| cursor != account)
        {
            return Err(Error::InvalidPage);
        }
        let store = self.readable(account)?;
        store
            .mailbox_page(account, mailbox, request)
            .await?
            .ok_or(Error::MailboxNotFound)
    }

    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable`, `MessageNotFound`, or
    /// `SourceUnavailable`. Message IDs are always resolved within the account.
    pub async fn message(&self, account: AccountId, message: MessageId) -> Result<Message, Error> {
        let store = self.readable(account)?;
        store.message(message).await?.ok_or(Error::MessageNotFound)
    }

    /// Asks for a message's missing body now: the message goes to the front of the
    /// download queue and the account's worker wakes up (which also ends any
    /// back-off after a failed download). A message whose body is already stored is
    /// left alone. The download is not finished when this returns; the body shows up
    /// like any synchronized change.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable`, `MessageNotFound` when the
    /// message does not exist, or `SourceUnavailable`.
    pub async fn request_body(&self, account: AccountId, message: MessageId) -> Result<(), Error> {
        let store = self.readable(account)?;
        if store.request_body(message).await? {
            self.wake_for_body(account).await;
            return Ok(());
        }
        // Either the body is stored already, or there is no such message.
        if store.message_exists(message).await? {
            Ok(())
        } else {
            Err(Error::MessageNotFound)
        }
    }

    /// The account's mailboxes, in ID order.
    ///
    /// # Errors
    /// Returns `UnknownAccount` or `SourceUnavailable`.
    pub async fn mailboxes(&self, account: AccountId) -> Result<Vec<Mailbox>, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        Ok(store.mailboxes().await?)
    }

    /// Stores mailboxes, returning their IDs in input order. A mailbox with the
    /// same provider reference or role as a stored one is that mailbox; its name is
    /// updated. This is synchronization's way in, and how tests seed mailboxes.
    ///
    /// # Errors
    /// Returns `UnknownAccount` or `SourceUnavailable`; then nothing was stored.
    pub async fn add_mailboxes(
        &self,
        account: AccountId,
        mailboxes: &[NewMailbox],
    ) -> Result<Vec<MailboxId>, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        Ok(store.add_mailboxes(mailboxes).await?)
    }

    /// Stores messages, returning their IDs in input order. A message whose server
    /// location is already stored is not stored again; its existing ID is
    /// returned and its content and state are kept. This is synchronization's way
    /// in, and how tests seed mail.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `MailboxNotFound` or `SourceUnavailable`; then
    /// nothing was stored.
    pub async fn add_messages(
        &self,
        account: AccountId,
        messages: &[NewMessage],
    ) -> Result<Vec<MessageId>, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        store.add_messages(messages).await
    }

    fn find_account(&self, id: AccountId) -> Result<Arc<OpenAccount>, Error> {
        let accounts = self.accounts.read().map_err(|_| Error::SourceUnavailable)?;
        accounts.get(&id).cloned().ok_or(Error::UnknownAccount)
    }

    /// Every account whose mail can be read, or none when the accounts cannot be listed.
    fn readable_stores(&self) -> Vec<(AccountId, Arc<AccountStore>)> {
        self.try_readable_stores().unwrap_or_default()
    }

    /// Every account whose mail can be read, or `SourceUnavailable` when the accounts
    /// cannot be listed.
    fn try_readable_stores(&self) -> Result<Vec<(AccountId, Arc<AccountStore>)>, Error> {
        let accounts = self.accounts.read().map_err(|_| Error::SourceUnavailable)?;
        Ok(accounts
            .values()
            .filter(|open| open.account.capabilities.read_inbox)
            .filter_map(|open| Some((open.account.id, open.store.clone()?)))
            .collect())
    }

    fn readable(&self, id: AccountId) -> Result<Arc<AccountStore>, Error> {
        let open = self.find_account(id)?;
        if !open.account.capabilities.read_inbox {
            return Err(Error::ReadUnavailable);
        }
        open.store_or_unavailable()
    }
}

impl OpenAccount {
    fn store_or_unavailable(&self) -> Result<Arc<AccountStore>, Error> {
        self.store.clone().ok_or(Error::SourceUnavailable)
    }
}
