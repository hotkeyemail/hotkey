//! Outgoing mail as the interface sees it: what is waiting, being sent, sent,
//! refused or uncertain, and what the person can do about each.
//!
//! The delivery rules live with the worker (`sync::sending`); these methods only
//! read the queue and apply the person's decisions. Every decision is a guarded
//! transition, so it cannot race the worker into sending something twice.
use std::time::Duration;

use crate::mime::{self, Address, Composition};
use crate::store::{
    AccountStore, DraftRestore, DraftThreading, DraftVersion, QueuedMessage, StoredDraft,
};
use crate::{AccountId, DraftId, Engine, Error, MessageId};

/// How long a sent message waits by default, so the person can undo it.
pub const DEFAULT_UNDO_WINDOW: Duration = Duration::from_secs(10);
/// The longest undo window: a longer one is a scheduled send, which this is not.
pub const MAX_UNDO_WINDOW: Duration = Duration::from_secs(60);
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;

/// An outgoing message's identity, scoped to its account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct OutgoingId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutgoingState {
    /// Waiting for its undo window to end, or to be retried.
    Scheduled,
    /// Being handed to the provider; the outcome is not known yet.
    Sending,
    Sent,
    /// The provider refused it; nothing was sent.
    Failed,
    /// It may or may not have been sent, and sent mail does not show it. Only the
    /// person can decide to send it again or call it sent.
    Uncertain,
}

/// One outgoing message for display. Message content: no `Debug`.
pub struct OutgoingEntry {
    pub id: OutgoingId,
    pub state: OutgoingState,
    pub subject: String,
    /// The To line as the person typed it.
    pub recipients: String,
    /// When the undo window ends, in milliseconds since the Unix epoch.
    pub send_after: i64,
}

impl OutgoingEntry {
    /// Undo is possible until delivery starts.
    pub fn can_undo(&self) -> bool {
        self.state == OutgoingState::Scheduled
    }

    /// Sending again is the person's choice after a refusal or an unknown outcome.
    pub fn can_send_again(&self) -> bool {
        matches!(self.state, OutgoingState::Failed | OutgoingState::Uncertain)
    }
}

/// A draft put back among the drafts by an undo or a discard.
pub struct RestoredDraft {
    pub id: DraftId,
    pub draft: Draft,
}

impl RestoredDraft {
    fn from_stored(restored: crate::store::RestoredDraft) -> Self {
        Self {
            id: DraftId(restored.draft_id),
            draft: Draft::from_stored(restored.draft),
        }
    }
}

/// What the person writes: the composer's content. Message content: no `Debug`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Draft {
    /// Comma-separated recipients, as typed.
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    /// Plain text.
    pub body: String,
    pub body_html_v1: Option<String>,
    /// The message this replies to, if any.
    pub in_reply_to: Option<MessageId>,
}

impl Draft {
    pub(crate) fn from_stored(stored: StoredDraft) -> Self {
        Self {
            to: stored.to,
            cc: stored.cc,
            bcc: stored.bcc,
            subject: stored.subject,
            body: stored.body,
            body_html_v1: stored.body_html_v1,
            in_reply_to: stored
                .reply_to_message
                .and_then(|id| u32::try_from(id).ok())
                .map(MessageId),
        }
    }
}

/// The account's own address as the sender, or `SendUnavailable`.
fn sender_address(address: Option<&str>) -> Result<Address, Error> {
    let address = address.ok_or(Error::SendUnavailable)?;
    let mut parsed = mime::parse_address_list(address).map_err(|_| Error::SendUnavailable)?;
    match (parsed.pop(), parsed.is_empty()) {
        (Some(sender), true) => Ok(sender),
        _ => Err(Error::SendUnavailable),
    }
}

/// The part of an address after the `@`, which Message-IDs are written under.
fn domain_of(address: &Address) -> &str {
    address.address.rsplit('@').next().unwrap_or_default()
}

fn state_from_column(status: &str) -> Result<OutgoingState, Error> {
    match status {
        "scheduled" => Ok(OutgoingState::Scheduled),
        "sending" => Ok(OutgoingState::Sending),
        "sent" => Ok(OutgoingState::Sent),
        "failed" => Ok(OutgoingState::Failed),
        "uncertain" => Ok(OutgoingState::Uncertain),
        _ => Err(Error::SourceUnavailable),
    }
}

/// The draft's recipients, read and checked.
struct Recipients {
    to: Vec<Address>,
    cc: Vec<Address>,
    bcc: Vec<Address>,
}

impl Recipients {
    fn read(draft: &Draft) -> Result<Self, Error> {
        let read =
            |text: &str| mime::parse_address_list(text).map_err(|_| Error::InvalidRecipients);
        let recipients = Self {
            to: read(&draft.to)?,
            cc: read(&draft.cc)?,
            bcc: read(&draft.bcc)?,
        };
        if recipients.to.is_empty() && recipients.cc.is_empty() && recipients.bcc.is_empty() {
            return Err(Error::InvalidRecipients);
        }
        Ok(recipients)
    }
}

/// Where a message being queued came from, and so what an undo puts back.
struct Origin {
    /// The draft's `Message-ID`, kept across an undo so nothing is duplicated.
    draft_message_id: String,
    provider_copy: Option<ProviderCopy>,
    threading: DraftThreading,
    /// The stored draft this was made from, which leaves the drafts as it is queued.
    source: Option<DraftVersion>,
    /// An iCalendar reply sent beside the text.
    calendar: Option<String>,
}

struct ProviderCopy {
    reference: String,
    revision: Option<String>,
    /// Whether it matched the draft when the message was queued.
    matches_draft: bool,
}

impl Engine {
    /// Refuses mail for a connected provider that cannot deliver it, so it is not
    /// queued for ever. With no provider connected (offline, signed out) the
    /// message is queued: the capability is checked again when one connects.
    async fn ensure_can_send(&self, account: AccountId) -> Result<(), Error> {
        let provider = self
            .workers
            .lock()
            .await
            .get(&account)
            .map(|worker| worker.provider());
        match provider {
            Some(provider) if !provider.supports_sending() => Err(Error::SendUnavailable),
            _ => Ok(()),
        }
    }

    /// Queues a message to be sent once `undo_window` has passed, and returns it.
    /// Until then [`Engine::cancel_send`] takes it back. The finished message is
    /// stored before this returns, so it is sent even if the app quits meanwhile.
    ///
    /// A reply is threaded under the message it answers; if that message is gone,
    /// it is sent as a new conversation.
    ///
    /// # Errors
    /// `InvalidRecipients` when a recipient list cannot be read or names nobody;
    /// `MessageTooLarge`; `SendUnavailable` when the account has no address to
    /// send from or whose connected provider cannot send; `UnknownAccount`; `SourceUnavailable`.
    pub async fn send(
        &self,
        account: AccountId,
        draft: &Draft,
        undo_window: Duration,
    ) -> Result<OutgoingEntry, Error> {
        self.send_with(account, draft, None, undo_window).await
    }

    pub(crate) async fn send_with(
        &self,
        account: AccountId,
        draft: &Draft,
        calendar: Option<&str>,
        undo_window: Duration,
    ) -> Result<OutgoingEntry, Error> {
        let open = self.find_account(account)?;
        let store = open.store_or_unavailable()?;
        let from = sender_address(open.account.address.as_deref())?;
        self.ensure_can_send(account).await?;
        let origin = Origin {
            draft_message_id: mime::new_message_id(domain_of(&from)),
            provider_copy: None,
            threading: self.threading_for(&store, draft.in_reply_to).await?,
            source: None,
            calendar: calendar.map(str::to_owned),
        };
        self.queue_message(account, &store, &from, draft, origin, undo_window)
            .await
    }

    /// Sends a stored draft: like [`Engine::send`], and the draft leaves the
    /// drafts as the message is queued. An undo puts it back, with its provider
    /// copy, so nothing is duplicated.
    ///
    /// # Errors
    /// As [`Engine::send`]; `OperationUnavailable` when the draft is gone or was
    /// edited while this was starting.
    pub async fn send_draft(
        &self,
        account: AccountId,
        id: DraftId,
        undo_window: Duration,
    ) -> Result<OutgoingEntry, Error> {
        let open = self.find_account(account)?;
        let store = open.store_or_unavailable()?;
        let from = sender_address(open.account.address.as_deref())?;
        self.ensure_can_send(account).await?;
        let record = store
            .draft_record(id.0)
            .await?
            .ok_or(Error::OperationUnavailable)?;
        let origin = Origin {
            draft_message_id: record.rfc_message_id.clone(),
            provider_copy: record.remote_ref.clone().map(|reference| ProviderCopy {
                reference,
                revision: record.remote_revision.clone(),
                matches_draft: record.is_in_step_with_provider(),
            }),
            threading: record.threading.clone(),
            source: Some(DraftVersion {
                draft_id: record.draft_id,
                version: record.version,
            }),
            calendar: None,
        };
        let draft = Draft::from_stored(record.draft);
        self.queue_message(account, &store, &from, &draft, origin, undo_window)
            .await
    }

    async fn queue_message(
        &self,
        account: AccountId,
        store: &AccountStore,
        from: &Address,
        draft: &Draft,
        origin: Origin,
        undo_window: Duration,
    ) -> Result<OutgoingEntry, Error> {
        draft.check_size(MAX_HEADER_BYTES, MAX_BODY_BYTES)?;
        let recipients = Recipients::read(draft)?;
        let references: Vec<String> = origin
            .threading
            .references
            .split_whitespace()
            .map(str::to_owned)
            .collect();

        let now = crate::sync::now_ms();
        let undo_window = undo_window.min(MAX_UNDO_WINDOW);
        let send_after = now.saturating_add(i64::try_from(undo_window.as_millis()).unwrap_or(0));
        let rfc_message_id = mime::new_message_id(domain_of(from));
        // A draft's files go out with the message. A file that cannot be read stops
        // the send: it never goes without something the person attached.
        let files = match origin.source {
            Some(source) => store.draft_files(source.draft_id).await?,
            None => Vec::new(),
        };
        let loaded = crate::attachments::load(store, &files)
            .await
            .map_err(|_| Error::AttachmentStorageUnavailable)?;
        let composed: Vec<mime::ComposedAttachment<'_>> =
            loaded.iter().map(|file| file.composed()).collect();
        let stored = draft.stored()?;
        let composition = Composition {
            from,
            to: &recipients.to,
            cc: &recipients.cc,
            bcc: &recipients.bcc,
            subject: &draft.subject,
            text: &draft.body,
            html: stored.body_html_v1.as_deref(),
            message_id: &rfc_message_id,
            in_reply_to: origin.threading.in_reply_to_id.as_deref(),
            references: &references,
            date: now,
        };
        let raw = match origin.calendar.as_deref() {
            Some(calendar) => mime::compose_calendar_reply(&composition, calendar),
            None => mime::compose_with_attachments(&composition, &composed),
        };
        let copy = origin.provider_copy.as_ref();
        let queued = store
            .queue_outgoing(&QueuedMessage {
                rfc_message_id: &rfc_message_id,
                raw: &raw,
                draft: &stored,
                thread_ref: origin.threading.thread_ref.as_deref(),
                send_after,
                created_at: now,
                restore: DraftRestore {
                    message_id: &origin.draft_message_id,
                    remote_ref: copy.map(|copy| copy.reference.as_str()),
                    remote_revision: copy.and_then(|copy| copy.revision.as_deref()),
                    pushed: copy.is_some_and(|copy| copy.matches_draft),
                    in_reply_to_id: origin.threading.in_reply_to_id.as_deref(),
                    references: &origin.threading.references,
                },
                source_draft: origin.source,
            })
            .await?;
        let id = queued.ok_or(Error::OperationUnavailable)?;
        // The worker sleeps until its next poll; wake it so it times the send.
        self.sync_now(account).await;
        Ok(OutgoingEntry {
            id: OutgoingId(id),
            state: OutgoingState::Scheduled,
            subject: stored.subject,
            recipients: stored.to,
            send_after,
        })
    }

    /// The account's outgoing mail: everything unsent, then recently sent mail,
    /// newest first.
    ///
    /// # Errors
    /// Returns `UnknownAccount` or `SourceUnavailable`.
    pub async fn outgoing(&self, account: AccountId) -> Result<Vec<OutgoingEntry>, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        store
            .outgoing_list()
            .await?
            .into_iter()
            .map(|row| {
                Ok(OutgoingEntry {
                    id: OutgoingId(row.outgoing_id),
                    state: state_from_column(&row.status)?,
                    subject: row.subject,
                    recipients: row.to_text,
                    send_after: row.send_after,
                })
            })
            .collect()
    }

    /// Undoes a send while it is still waiting. The message goes back among the
    /// drafts, as it was, and is returned for the composer.
    ///
    /// # Errors
    /// `OperationUnavailable` once delivery has started (it can no longer be
    /// undone) or the message is unknown; `UnknownAccount`; `SourceUnavailable`.
    pub async fn cancel_send(
        &self,
        account: AccountId,
        id: OutgoingId,
    ) -> Result<RestoredDraft, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        let restored = store.cancel_scheduled(id.0, crate::sync::now_ms()).await?;
        let restored = restored.ok_or(Error::OperationUnavailable)?;
        self.draft_edited(account).await;
        Ok(RestoredDraft::from_stored(restored))
    }

    /// Sends a refused or uncertain message again, now. For an uncertain one this
    /// is the person's explicit choice to risk a duplicate.
    ///
    /// # Errors
    /// `OperationUnavailable` unless the message is refused or uncertain;
    /// `UnknownAccount`; `SourceUnavailable`.
    pub async fn send_again(&self, account: AccountId, id: OutgoingId) -> Result<(), Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        if !store.send_again(id.0, crate::sync::now_ms()).await? {
            return Err(Error::OperationUnavailable);
        }
        self.sync_now(account).await;
        Ok(())
    }

    /// Records the person's word that an uncertain message did go out.
    ///
    /// # Errors
    /// `OperationUnavailable` unless the message is uncertain; `UnknownAccount`;
    /// `SourceUnavailable`.
    pub async fn mark_sent(&self, account: AccountId, id: OutgoingId) -> Result<(), Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        if !store.confirm_sent(id.0).await? {
            return Err(Error::OperationUnavailable);
        }
        Ok(())
    }

    /// Removes a refused or uncertain message from the queue. It goes back among
    /// the drafts, as it was, and is returned for the composer.
    ///
    /// # Errors
    /// `OperationUnavailable` unless the message is refused or uncertain;
    /// `UnknownAccount`; `SourceUnavailable`.
    pub async fn discard_outgoing(
        &self,
        account: AccountId,
        id: OutgoingId,
    ) -> Result<RestoredDraft, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        let restored = store.discard_unsent(id.0, crate::sync::now_ms()).await?;
        let restored = restored.ok_or(Error::OperationUnavailable)?;
        self.draft_edited(account).await;
        Ok(RestoredDraft::from_stored(restored))
    }
}
