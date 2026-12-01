//! Behavioral obligations and test evidence: docs/provider-adapter-contract.md.
//!
//! The contract every provider adapter implements (docs/email-engine-design.md,
//! "Provider adapter contract"). Adapters only translate; the engine owns the
//! synchronization loop, cursor-expiry recovery, retries and storage.
//!
//! Every reference here (scope, mailbox, message, thread, cursor, page) is an
//! opaque string owned by the adapter. The engine stores and returns them but
//! never interprets them.
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::budget::Lane;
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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteMailbox {
    pub reference: String,
    pub name: String,
    pub role: Option<Role>,
    pub kind: crate::MailboxKind,
    /// The provider's color for the label, as `#rrggbb`.
    pub color: Option<String>,
}

/// Provider counts name their unit: folder message counts are never presented
/// as conversation counts. Missing conversation counts use local values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteMailboxCounts {
    pub messages: u32,
    pub messages_unread: u32,
    pub conversations: Option<u32>,
    pub conversations_unread: Option<u32>,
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

/// State and optional headers fetched together. Content is deliberately not Debug.
pub struct RemoteHead {
    pub state: RemoteState,
    pub headers: Option<Vec<u8>>,
    pub snippet: Option<String>,
}

/// State and raw RFC 5322 content fetched together.
pub struct RemoteFull {
    pub state: RemoteState,
    pub raw: Vec<u8>,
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

/// Server copies replaced while a folder provider moves mail out of a deleted folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRelocation {
    pub previous: crate::RemoteLocation,
    pub locations: Vec<crate::RemoteLocation>,
}

/// A label provider has no relocations; a folder provider reports every moved copy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderDeletion {
    pub relocated: Vec<FolderRelocation>,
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
    /// The provider accepted the message for delivery. `location` identifies its
    /// stored copy in sent mail, when the provider reports one.
    Accepted {
        location: Option<crate::RemoteLocation>,
    },
    /// The provider refused the message and did not send it, for example for an
    /// invalid recipient or a size limit. Sending it again unchanged will fail again.
    Refused,
    /// The request certainly never reached delivery, for example because no access
    /// token was available or the provider rejected the credentials up front. Safe
    /// to try again later.
    NotSent,
}

/// Which attachment of a message to fetch, as the engine stored it from the message's
/// structure. Attachment names are sender content: no `Debug`.
#[derive(Clone, Copy)]
pub struct AttachmentRequest<'a> {
    /// The part's number within the message (document order), as
    /// [`crate::mime::AttachmentInfo::part`] reports it.
    pub part: u32,
    pub file_name: &'a str,
    pub content_type: &'a str,
    /// The decoded size the message structure declares.
    pub size: u64,
    /// The most bytes the engine will accept. An adapter must not return more, and
    /// should refuse before downloading when the declared size is over it.
    pub limit: u64,
}

/// A draft's copy on the provider.
///
/// `revision` changes whenever the stored content changes (Gmail replaces a
/// draft's message on every update, so its message id is the revision). The engine
/// compares it with the one it last saw to notice edits made in another client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDraft {
    /// The draft's identity, stable across updates.
    pub reference: String,
    pub revision: String,
}

/// A draft's content to store on the provider.
#[derive(Debug, Clone, Copy)]
pub struct DraftSave<'a> {
    /// The complete RFC 5322 message, with a `Bcc` header when there are blind
    /// recipients.
    pub raw: &'a [u8],
    /// The provider's thread the draft replies within.
    pub thread: Option<&'a str>,
    /// The draft's current copy to replace. `None` creates a new draft.
    pub replaces: Option<&'a str>,
}

/// What became of a draft save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftSaveOutcome {
    Saved(RemoteDraft),
    /// The copy to replace no longer exists (deleted or sent elsewhere); nothing
    /// was stored. The engine decides whether to create a new draft.
    Gone,
}

/// A draft read back from the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDraftContent {
    pub draft: RemoteDraft,
    /// The complete RFC 5322 message.
    pub raw: Vec<u8>,
    pub thread: Option<String>,
}

/// What one lane of the request budget has done since the adapter was created.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LaneMetrics {
    pub requests: u32,
    /// Estimated from the documented method costs, not a billing receipt.
    pub quota_units: u32,
    /// Time this lane's requests spent waiting for the account's request budget.
    pub budget_wait_ms: u32,
}

/// Aggregate request measurements since this adapter was created. No provider data.
#[derive(Debug, Default, Clone, Copy)]
pub struct RequestMetrics {
    pub requests: u32,
    /// Estimated from the documented method costs, not a billing receipt.
    pub quota_units: u32,
    pub throttled: u32,
    pub backoff_ms: u32,
    /// Time requests spent waiting for the account's request budget.
    pub budget_wait_ms: u32,
    /// The requests and budget wait of each lane, indexed by
    /// [`Lane::index`](crate::budget::Lane::index). Adapters without lanes leave zeros.
    pub lanes: [LaneMetrics; 3],
    /// Upper bounds from a fixed latency histogram.
    pub latency_p50_ms: u32,
    pub latency_p95_ms: u32,
}

/// A provider adapter for one account.
pub trait MailProvider: Send + Sync {
    fn capabilities(&self) -> Capabilities;

    /// Counters since this account adapter started; unsupported adapters return zero.
    fn request_metrics(&self) -> RequestMetrics {
        RequestMetrics::default()
    }

    /// Records actual worker time spent waiting after temporary failures.
    fn record_backoff(&self, _elapsed: std::time::Duration) {}

    /// A handle to the same account whose reads belong to `lane`, so a provider that
    /// meters requests can serve the person's work before downloading history.
    /// Writes (organizing, sending, drafts, labels) are always foreground work
    /// whatever the handle. `None` means the provider does not distinguish lanes
    /// and the caller keeps using this one.
    fn with_lane(&self, _lane: Lane) -> Option<Arc<dyn MailProvider>> {
        None
    }

    /// Limits this account to `percent` (1 to 100) of the provider's request
    /// allowance. The engine raises it while the first mail downloads and lowers it
    /// afterwards. Providers that do not meter requests ignore it.
    fn set_request_budget(&self, _percent: u8) {}

    /// Opens a change-notification channel for the account, or `None` when the
    /// provider has none (the worker then only polls). Called again, with
    /// backoff, after a channel fails.
    fn open_notification_channel(
        &self,
    ) -> ProviderFuture<'_, Option<Box<dyn crate::notification::NotificationChannel>>> {
        Box::pin(async { Ok(None) })
    }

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

    /// Whether the adapter can store drafts on the provider. Without it, drafts
    /// stay on this device.
    fn supports_drafts(&self) -> bool {
        false
    }

    /// Creates a draft, or replaces `draft.replaces`. A transport failure must be
    /// reported as an error even if the provider may have stored the draft: the
    /// engine then looks for it by `Message-ID` before creating another.
    fn save_draft<'a>(&'a self, _draft: DraftSave<'a>) -> ProviderFuture<'a, DraftSaveOutcome> {
        Box::pin(async { Err(ProviderError::Failed) })
    }

    /// Deletes a draft. A draft that is already gone is a success.
    fn delete_draft<'a>(&'a self, _reference: &'a str) -> ProviderFuture<'a, ()> {
        Box::pin(async { Err(ProviderError::Failed) })
    }

    /// Every draft on the provider, with its current revision. Cheap enough to
    /// call on every pass (Gmail: `drafts.list`, ids only).
    fn list_drafts(&self) -> ProviderFuture<'_, Vec<RemoteDraft>> {
        Box::pin(async { Err(ProviderError::Failed) })
    }

    /// One draft with its content, or `None` when it is gone.
    fn read_draft<'a>(
        &'a self,
        _reference: &'a str,
    ) -> ProviderFuture<'a, Option<RemoteDraftContent>> {
        Box::pin(async { Err(ProviderError::Failed) })
    }

    /// Whether the adapter can create, rename and delete custom labels or folders
    /// (mailboxes without a fixed role), preserving mail when a folder is removed.
    fn supports_folder_management(&self) -> bool {
        false
    }

    /// Creates a label and returns it with the provider's reference. A name the
    /// provider refuses (empty, taken, reserved) is `Failed`.
    fn create_folder<'a>(&'a self, _name: &'a str) -> ProviderFuture<'a, RemoteMailbox> {
        Box::pin(async { Err(ProviderError::Failed) })
    }

    /// Renames a label and returns it with its current reference. Applying the same
    /// name again is a success.
    fn rename_folder<'a>(
        &'a self,
        _reference: &'a str,
        _name: &'a str,
    ) -> ProviderFuture<'a, RemoteMailbox> {
        Box::pin(async { Err(ProviderError::Failed) })
    }

    /// Moves a folder's current mail to the Archive and reports every moved copy.
    /// Called before [`MailProvider::delete_folder`] so a deletion that fails
    /// after moving mail still leaves a receipt for what moved. Label adapters
    /// return nothing; an absent folder is also nothing.
    fn drain_folder<'a>(
        &'a self,
        _reference: &'a str,
    ) -> ProviderFuture<'a, Vec<FolderRelocation>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Deletes a folder without deleting mail. Label adapters return no relocations;
    /// folder adapters move mail to Archive and report every replaced server copy.
    /// An already absent folder is a success with no relocations.
    fn delete_folder<'a>(&'a self, _reference: &'a str) -> ProviderFuture<'a, FolderDeletion> {
        Box::pin(async { Err(ProviderError::Failed) })
    }

    /// Every mailbox, with the fixed roles mapped.
    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>>;

    /// Optional counts for one mailbox; inability to report counts is a fallback,
    /// not an empty mailbox.
    fn mailbox_counts<'a>(
        &'a self,
        _reference: &'a str,
    ) -> ProviderFuture<'a, Option<RemoteMailboxCounts>> {
        Box::pin(async { Ok(None) })
    }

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

    /// Optional Inbox-only header listing for the first batch. Separate from the
    /// complete-conversation first screen and from the ordinary history listing.
    fn inbox_list<'a>(
        &'a self,
        _scope: &'a str,
        _page: Option<&'a str>,
        _limit: u32,
    ) -> ProviderFuture<'a, Option<ListedPage>> {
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

    /// Fetches metadata together. Adapters can avoid separate state/header calls.
    fn heads<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteHead>> {
        Box::pin(async move {
            let mut heads = Vec::new();
            for state in self.states(scope, references).await? {
                let headers = match self.headers(scope, &state.reference).await {
                    Ok(headers) => headers,
                    Err(ProviderError::MessageMissing) => continue,
                    Err(error) => return Err(error),
                };
                heads.push(RemoteHead {
                    state,
                    headers,
                    snippet: None,
                });
            }
            Ok(heads)
        })
    }

    /// Fetches content and its state from the same provider response when supported.
    fn full<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, RemoteFull> {
        Box::pin(async move {
            let state = self
                .states(scope, &[reference.to_owned()])
                .await?
                .into_iter()
                .next()
                .ok_or(ProviderError::MessageMissing)?;
            Ok(RemoteFull {
                state,
                raw: self.raw(scope, reference).await?,
            })
        })
    }

    /// The decoded bytes of one attachment, fetched for the person (a foreground
    /// request). Adapters with a cheaper way than the whole message override this;
    /// the default reads the raw message and cuts the part out of it.
    ///
    /// `MessageMissing` when the message is gone; `Failed` when it has no such
    /// attachment or the attachment is over the limit.
    fn attachment<'a>(
        &'a self,
        scope: &'a str,
        reference: &'a str,
        request: AttachmentRequest<'a>,
    ) -> ProviderFuture<'a, Vec<u8>> {
        Box::pin(async move {
            let raw = self.raw(scope, reference).await?;
            let limit = usize::try_from(request.limit).unwrap_or(usize::MAX);
            crate::mime::extract_attachment(&raw, request.part, limit).ok_or(ProviderError::Failed)
        })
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
