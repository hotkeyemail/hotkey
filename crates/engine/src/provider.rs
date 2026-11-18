//! The contract every provider adapter implements (docs/email-engine-design.md,
//! "Provider adapter contract"). Adapters only translate; the engine owns the
//! synchronization loop, cursor-expiry recovery, retries and storage.
//!
//! Every reference here (scope, mailbox, message, thread, cursor, page) is an
//! opaque string owned by the adapter. The engine stores and returns them but
//! never interprets them.
use std::future::Future;
use std::pin::Pin;

use crate::{Capabilities, Role};

/// The future an adapter returns. Boxed so adapters in other crates can be held
/// as trait objects.
pub type ProviderFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ProviderError>> + Send + 'a>>;

/// Why a provider request failed. Carries no provider diagnostics, which may
/// contain addresses or tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderError {
    /// Network trouble, rate limiting or a server error: retry later.
    Temporary,
    /// The provider rejected the account's credentials: reconnect required.
    AuthorizationRejected,
    /// The change cursor is too old; the scope must be read again from scratch.
    CursorExpired,
    /// The message disappeared between listing and fetching it.
    MessageMissing,
    /// A persisted listing token is no longer valid. Restart that listing.
    PageExpired,
    /// The request cannot succeed as made. Retrying it unchanged will not help.
    Failed,
}

impl std::fmt::Display for ProviderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Temporary => "the provider is temporarily unavailable",
            Self::AuthorizationRejected => "the provider rejected the account's credentials",
            Self::CursorExpired => "the provider no longer has changes that old",
            Self::MessageMissing => "the message no longer exists on the provider",
            Self::PageExpired => "the provider no longer recognizes the page token",
            Self::Failed => "the provider request failed",
        })
    }
}

impl std::error::Error for ProviderError {}

/// A mailbox as the provider describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteMailbox {
    pub reference: String,
    pub name: String,
    pub role: Option<Role>,
}

/// What the provider says about a message without its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteState {
    pub reference: String,
    /// The provider's thread, if it has threads.
    pub thread: Option<String>,
    /// References of the mailboxes the message is in.
    pub mailboxes: Vec<String>,
    pub unread: bool,
    /// When the provider received it, in milliseconds since the Unix epoch.
    pub received_at: i64,
}

/// One page of message references, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedPage {
    pub references: Vec<String>,
    /// Where the next (older) page starts; `None` after the last page.
    pub next_page: Option<String>,
}

/// A page of priority conversations and all message references they contain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorityPage {
    pub references: Vec<String>,
    /// Number of conversations represented by this page, not message count.
    pub conversations: u32,
    pub next_page: Option<String>,
}

/// What changed in a scope since a cursor.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Changes {
    /// Messages that are new or whose mailboxes or read state changed.
    pub changed: Vec<String>,
    /// Messages no longer in the scope.
    pub removed: Vec<String>,
    /// The cursor to ask from next time.
    pub cursor: String,
}

/// A bounded page of changes. The final page's cursor is committed only after
/// every page has been applied; a failed pass safely replays earlier pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangesPage {
    pub changes: Changes,
    pub next_page: Option<String>,
}

/// An idempotent change to one provider-side fact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteDelta {
    AddMailbox(String),
    RemoveMailbox(String),
    SetUnread(bool),
}

/// A batch of organizing changes on one logical message.
pub struct RemoteOperation {
    pub locations: Vec<crate::RemoteLocation>,
    pub deltas: Vec<RemoteDelta>,
}

/// Provider confirmation for an organizing batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyResult {
    Applied,
    /// The operation replaced server copies, for example by moving folders.
    Relocated(Vec<crate::RemoteLocation>),
    Obsolete,
    Rejected,
}

/// A finished message handed to the provider for delivery.
#[derive(Debug, Clone, Copy)]
pub struct Outgoing<'a> {
    /// The complete RFC 5322 message, including a `Bcc` header when there are
    /// blind recipients: providers that deliver from the raw message (Gmail) read
    /// and strip it.
    pub raw: &'a [u8],
    /// The provider's thread to file a reply in, when the replied-to message has one.
    pub thread: Option<&'a str>,
}

/// What became of a delivery attempt. An `Err` from [`MailProvider::send`] means
/// the outcome is unknown: the message may or may not have been sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendOutcome {
    /// The provider accepted the message for delivery. `reference` is its stored
    /// copy in the scope's sent mail, when the provider reports one.
    Accepted { reference: Option<String> },
    /// The provider refused the message and did not send it, for example for an
    /// invalid recipient or a size limit. Sending it again unchanged will fail again.
    Refused,
    /// The request certainly never reached delivery, for example because no access
    /// token was available or the provider rejected the credentials up front. Safe
    /// to try again later.
    NotSent,
}

/// A provider adapter for one account.
pub trait MailProvider: Send + Sync {
    fn capabilities(&self) -> Capabilities;

    /// Whether the adapter can push organizing changes. Read-only adapters
    /// keep the queue locally until a write adapter is available.
    fn supports_organizing_push(&self) -> bool {
        false
    }

    /// Applies the batch idempotently. Temporary responses must be safe to
    /// replay after interruption, including when the first attempt succeeded.
    fn apply<'a>(&'a self, _operation: &'a RemoteOperation) -> ProviderFuture<'a, ApplyResult> {
        Box::pin(async { Ok(ApplyResult::Rejected) })
    }

    /// Whether the adapter can deliver outgoing mail.
    fn supports_sending(&self) -> bool {
        false
    }

    /// Delivers one message. Must not retry internally after the request may have
    /// reached the provider: the engine decides, using [`MailProvider::find_sent`],
    /// because sending twice cannot be undone.
    fn send<'a>(&'a self, _message: Outgoing<'a>) -> ProviderFuture<'a, SendOutcome> {
        Box::pin(async { Ok(SendOutcome::NotSent) })
    }

    /// Whether the account's sent mail holds a message with this `Message-ID`
    /// (without angle brackets). Used after an attempt with an unknown outcome.
    fn find_sent<'a>(&'a self, _rfc_message_id: &'a str) -> ProviderFuture<'a, bool> {
        Box::pin(async { Err(ProviderError::Failed) })
    }

    /// Every mailbox, with the fixed roles mapped.
    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>>;

    /// The sync scopes: one for the whole account (Gmail) or one per folder
    /// (IMAP), most important first.
    fn scopes(&self) -> ProviderFuture<'_, Vec<String>>;

    /// The scope's current change cursor. Taken before listing, so changes made
    /// while listing are picked up by the next `changes_since`.
    fn current_cursor<'a>(&'a self, scope: &'a str) -> ProviderFuture<'a, String>;

    /// Changes since `cursor`, or `CursorExpired`.
    fn changes_since<'a>(&'a self, scope: &'a str, cursor: &'a str) -> ProviderFuture<'a, Changes>;

    /// Read one page of changes. Adapters without paged history can use the
    /// default single-page implementation.
    fn changes_page<'a>(
        &'a self,
        scope: &'a str,
        cursor: &'a str,
        page: Option<&'a str>,
    ) -> ProviderFuture<'a, ChangesPage> {
        Box::pin(async move {
            if page.is_some() {
                return Err(ProviderError::Failed);
            }
            Ok(ChangesPage {
                changes: self.changes_since(scope, cursor).await?,
                next_page: None,
            })
        })
    }

    /// One page of the scope's messages, newest first, starting at `page` (the
    /// newest when `None`).
    fn list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, ListedPage>;

    /// An optional Inbox-first initial listing. `None` means the ordinary scope
    /// listing already provides the provider's preferred initial order.
    fn priority_list<'a>(
        &'a self,
        _scope: &'a str,
        _page: Option<&'a str>,
        _limit: u32,
    ) -> ProviderFuture<'a, Option<PriorityPage>> {
        Box::pin(async { Ok(None) })
    }

    /// A bounded page from the recent window, or `None` when unsupported.
    /// `since` is a stable Unix timestamp in milliseconds for the entire scan.
    fn recent_list<'a>(
        &'a self,
        _scope: &'a str,
        _since: i64,
        _page: Option<&'a str>,
        _limit: u32,
    ) -> ProviderFuture<'a, Option<ListedPage>> {
        Box::pin(async { Ok(None) })
    }

    /// RFC 5322 headers without a body, or `None` when the adapter cannot fetch
    /// headers separately. The engine falls back to fetching the full message.
    fn headers<'a>(
        &'a self,
        _scope: &'a str,
        _reference: &'a str,
    ) -> ProviderFuture<'a, Option<Vec<u8>>> {
        Box::pin(async { Ok(None) })
    }

    /// States of the given messages. Messages that no longer exist are omitted.
    fn states<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteState>>;

    /// The raw RFC 5322 message.
    fn raw<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, Vec<u8>>;
}
