//! Outgoing mail as the interface sees it: what is waiting, being sent, sent,
//! refused or uncertain, and what the person can do about each.
//!
//! The delivery rules live with the worker (`sync::sending`); these methods only
//! read the queue and apply the person's decisions. Every decision is a guarded
//! transition, so it cannot race the worker into sending something twice.
use std::time::Duration;

use crate::mime::{self, Address, Composition};
use crate::store::{QueuedMessage, ReplyContext, StoredDraft};
use crate::{AccountId, Engine, Error, MessageId};

/// How long a sent message waits by default, so the person can undo it.
pub const DEFAULT_UNDO_WINDOW: Duration = Duration::from_secs(10);
/// The longest undo window: a longer one is a scheduled send, which this is not.
const MAX_UNDO_WINDOW: Duration = Duration::from_secs(60);
const MAX_HEADER_BYTES: usize = 16 * 1024;
/// Plain text only for now; attachments are not supported yet.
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
    /// The message this replies to, if any.
    pub in_reply_to: Option<MessageId>,
}

impl Draft {
    fn check_size(&self) -> Result<(), Error> {
        let headers = [&self.to, &self.cc, &self.bcc, &self.subject];
        if headers.iter().any(|header| header.len() > MAX_HEADER_BYTES)
            || self.body.len() > MAX_BODY_BYTES
        {
            return Err(Error::MessageTooLarge);
        }
        Ok(())
    }

    fn stored(&self) -> StoredDraft {
        StoredDraft {
            to: self.to.clone(),
            cc: self.cc.clone(),
            bcc: self.bcc.clone(),
            subject: self.subject.clone(),
            body: self.body.clone(),
            reply_to_message: self.in_reply_to.map(|id| i64::from(id.0)),
        }
    }

    pub(crate) fn from_stored(stored: StoredDraft) -> Self {
        Self {
            to: stored.to,
            cc: stored.cc,
            bcc: stored.bcc,
            subject: stored.subject,
            body: stored.body,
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

/// Where a reply belongs: the headers that thread it and the provider's thread.
struct Threading {
    in_reply_to: Option<String>,
    references: Vec<String>,
    thread_ref: Option<String>,
}

impl Threading {
    fn none() -> Self {
        Self {
            in_reply_to: None,
            references: Vec::new(),
            thread_ref: None,
        }
    }

    /// `References` is the original's references followed by the original itself
    /// (RFC 5322 section 3.6.4).
    fn reply_to(original: ReplyContext) -> Self {
        let mut references: Vec<String> = original
            .thread_references
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        if let Some(message_id) = &original.rfc_message_id {
            references.push(message_id.clone());
        }
        Self {
            in_reply_to: original.rfc_message_id,
            references,
            thread_ref: original.thread_ref,
        }
    }
}

impl Engine {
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
    /// send from; `UnknownAccount`; `SourceUnavailable`.
    pub async fn send(
        &self,
        account: AccountId,
        draft: &Draft,
        undo_window: Duration,
    ) -> Result<OutgoingEntry, Error> {
        let open = self.find_account(account)?;
        let store = open.store_or_unavailable()?;
        let from = sender_address(open.account.address.as_deref())?;
        draft.check_size()?;
        let recipients = Recipients::read(draft)?;
        let threading = match draft.in_reply_to {
            Some(original) => store
                .reply_context(original)
                .await?
                .map_or_else(Threading::none, Threading::reply_to),
            None => Threading::none(),
        };

        let now = crate::sync::now_ms();
        let undo_window = undo_window.min(MAX_UNDO_WINDOW);
        let send_after = now.saturating_add(i64::try_from(undo_window.as_millis()).unwrap_or(0));
        let domain = from.address.rsplit('@').next().unwrap_or_default();
        let rfc_message_id = mime::new_message_id(domain);
        let raw = mime::compose(&Composition {
            from: &from,
            to: &recipients.to,
            cc: &recipients.cc,
            bcc: &recipients.bcc,
            subject: &draft.subject,
            text: &draft.body,
            message_id: &rfc_message_id,
            in_reply_to: threading.in_reply_to.as_deref(),
            references: &threading.references,
            date: now,
        });
        let stored = draft.stored();
        let id = store
            .queue_outgoing(&QueuedMessage {
                rfc_message_id: &rfc_message_id,
                raw: &raw,
                draft: &stored,
                thread_ref: threading.thread_ref.as_deref(),
                send_after,
                created_at: now,
            })
            .await?;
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

    /// Undoes a send while it is still waiting, giving the draft back.
    ///
    /// # Errors
    /// `OperationUnavailable` once delivery has started (it can no longer be
    /// undone) or the message is unknown; `UnknownAccount`; `SourceUnavailable`.
    pub async fn cancel_send(&self, account: AccountId, id: OutgoingId) -> Result<Draft, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        let stored = store.cancel_scheduled(id.0).await?;
        stored
            .map(Draft::from_stored)
            .ok_or(Error::OperationUnavailable)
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

    /// Removes a refused or uncertain message from the queue, giving the draft back.
    ///
    /// # Errors
    /// `OperationUnavailable` unless the message is refused or uncertain;
    /// `UnknownAccount`; `SourceUnavailable`.
    pub async fn discard_outgoing(
        &self,
        account: AccountId,
        id: OutgoingId,
    ) -> Result<Draft, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        let stored = store.discard_unsent(id.0).await?;
        stored
            .map(Draft::from_stored)
            .ok_or(Error::OperationUnavailable)
    }
}
