//! Drafts: what the person is writing, kept durably and in step with the provider
//! (the delivery rules are in `sync::drafts`).
//!
//! Saving a draft returns only once it is stored locally, so the interface may
//! tell the person it is saved. Edits reach the provider a few seconds later.
use crate::mime;
use crate::store::{AccountStore, DraftThreading, StoredDraft};
use crate::{AccountId, Draft, Engine, Error, MessageId};

/// A stored draft's identity, scoped to its account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DraftId(pub i64);

/// One stored draft for a list. Message content: no `Debug`.
pub struct DraftEntry {
    pub id: DraftId,
    pub subject: String,
    /// The To line as typed.
    pub recipients: String,
    /// When it was last edited, in milliseconds since the Unix epoch.
    pub updated_at: i64,
    /// Whether the provider holds the draft as last edited. Accounts whose
    /// provider cannot store drafts never are.
    pub on_provider: bool,
}

/// The longest header field or body a draft may hold, as for a sent message.
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;

impl Engine {
    /// Saves a draft, creating it when `id` is `None`, and returns its ID. Nothing
    /// is checked beyond size: a draft may be half written.
    ///
    /// # Errors
    /// `MessageTooLarge`; `OperationUnavailable` when `id` names a draft that was
    /// sent or discarded meanwhile; `UnknownAccount`; `SourceUnavailable`.
    pub async fn save_draft(
        &self,
        account: AccountId,
        id: Option<DraftId>,
        draft: &Draft,
    ) -> Result<DraftId, Error> {
        let open = self.find_account(account)?;
        let store = open.store_or_unavailable()?;
        draft.check_size(MAX_HEADER_BYTES, MAX_BODY_BYTES)?;
        let stored = draft.stored()?;
        let now = crate::sync::now_ms();

        let saved = match id {
            Some(id) => {
                // A reply keeps the threading it was started with; only a change of
                // the message replied to recomputes it.
                let threading = match draft.in_reply_to {
                    Some(original) => Some(self.threading_for(&store, Some(original)).await?),
                    None => None,
                };
                let updated = store
                    .update_draft(id.0, &stored, threading.as_ref(), now)
                    .await?;
                if !updated {
                    return Err(Error::OperationUnavailable);
                }
                id
            }
            None => {
                let threading = self.threading_for(&store, draft.in_reply_to).await?;
                let domain = open
                    .account
                    .address
                    .as_deref()
                    .and_then(|address| address.rsplit('@').next())
                    .unwrap_or_default();
                let message_id = mime::new_message_id(domain);
                let created = store
                    .create_draft(&message_id, &stored, &threading, now)
                    .await?;
                DraftId(created)
            }
        };
        self.draft_edited(account).await;
        Ok(saved)
    }

    /// The account's drafts, most recently edited first.
    ///
    /// # Errors
    /// `UnknownAccount` or `SourceUnavailable`.
    pub async fn drafts(&self, account: AccountId) -> Result<Vec<DraftEntry>, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        Ok(store
            .draft_summaries()
            .await?
            .into_iter()
            .map(|summary| DraftEntry {
                id: DraftId(summary.draft_id),
                subject: summary.subject,
                recipients: summary.to_text,
                updated_at: summary.updated_at,
                on_provider: summary.in_step_with_provider && summary.has_provider_copy,
            })
            .collect())
    }

    /// One draft, for the composer.
    ///
    /// # Errors
    /// `OperationUnavailable` when the draft is gone; `UnknownAccount`;
    /// `SourceUnavailable`.
    pub async fn draft(&self, account: AccountId, id: DraftId) -> Result<Draft, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        let record = store
            .draft_record(id.0)
            .await?
            .ok_or(Error::OperationUnavailable)?;
        Ok(Draft::from_stored(record.draft))
    }

    /// Throws a draft away, and has the provider's copy deleted.
    ///
    /// # Errors
    /// `OperationUnavailable` when the draft is gone; `UnknownAccount`;
    /// `SourceUnavailable`.
    pub async fn discard_draft_by_id(&self, account: AccountId, id: DraftId) -> Result<(), Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        if !store.discard_draft(id.0).await? {
            return Err(Error::OperationUnavailable);
        }
        self.draft_edited(account).await;
        Ok(())
    }

    /// The threading of a reply to `original`: `References` is the original's
    /// references followed by the original itself (RFC 5322 section 3.6.4). A
    /// message that is gone, or none, gives a new conversation.
    pub(crate) async fn threading_for(
        &self,
        store: &AccountStore,
        original: Option<MessageId>,
    ) -> Result<DraftThreading, Error> {
        let Some(original) = original else {
            return Ok(DraftThreading::default());
        };
        let Some(context) = store.reply_context(original).await? else {
            return Ok(DraftThreading::default());
        };
        let mut references: Vec<&str> = context.thread_references.split_whitespace().collect();
        if let Some(message_id) = &context.rfc_message_id {
            references.push(message_id);
        }
        Ok(DraftThreading {
            in_reply_to_id: context.rfc_message_id.clone(),
            references: references.join(" "),
            thread_ref: context.thread_ref,
        })
    }
}

impl Draft {
    pub(crate) fn check_size(&self, max_header: usize, max_body: usize) -> Result<(), Error> {
        let headers = [&self.to, &self.cc, &self.bcc, &self.subject];
        if headers.iter().any(|header| header.len() > max_header)
            || self.body.len() > max_body
            || self
                .body_html_v1
                .as_ref()
                .is_some_and(|html| !crate::rich_body::within_limits(html))
        {
            return Err(Error::MessageTooLarge);
        }
        Ok(())
    }

    pub(crate) fn stored(&self) -> Result<StoredDraft, Error> {
        Ok(StoredDraft {
            to: self.to.clone(),
            cc: self.cc.clone(),
            bcc: self.bcc.clone(),
            subject: self.subject.clone(),
            body: self.body.clone(),
            body_html_v1: self
                .body_html_v1
                .as_deref()
                .map(crate::rich_body::draft_html)
                .transpose()?
                .flatten(),
            reply_to_message: self.in_reply_to.map(|id| i64::from(id.0)),
        })
    }
}
