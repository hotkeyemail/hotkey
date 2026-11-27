//! Outgoing mail and its delivery states. Every transition is one guarded SQL
//! statement (`... WHERE status = <the state it leaves>`), so concurrent callers,
//! the worker and a restart can never move a message out of a state it is not in.
use sqlx::{Connection, SqliteConnection};

use super::{AccountStore, StoreError, open_writer};

/// How many finished (sent) messages stay listed.
const SENT_KEPT: i64 = 50;

/// A finished message to queue, with what the person wrote.
pub(crate) struct QueuedMessage<'a> {
    pub rfc_message_id: &'a str,
    pub raw: &'a [u8],
    pub draft: &'a StoredDraft,
    pub thread_ref: Option<&'a str>,
    pub send_after: i64,
    pub created_at: i64,
    /// What an undo needs to put the draft back.
    pub restore: DraftRestore<'a>,
    /// The stored draft this message was made from, which leaves the drafts in the
    /// same transaction. `None` when the message was not written as a stored draft.
    pub source_draft: Option<DraftVersion>,
}

/// A stored draft as it was when it was sent: the edit it must still be at.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DraftVersion {
    pub draft_id: i64,
    pub version: i64,
}

/// What an undo or a discard needs to put a sent draft back exactly as it was.
pub(crate) struct DraftRestore<'a> {
    pub message_id: &'a str,
    pub remote_ref: Option<&'a str>,
    pub remote_revision: Option<&'a str>,
    /// Whether the provider's copy matched the draft when it was sent.
    pub pushed: bool,
    pub in_reply_to_id: Option<&'a str>,
    pub references: &'a str,
}

/// A draft put back after an undo or a discard.
pub(crate) struct RestoredDraft {
    pub draft_id: i64,
    pub draft: StoredDraft,
}

/// What the person wrote, given back after an undo, a refusal or a discard.
/// Message content: no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct StoredDraft {
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub body: String,
    pub body_html_v1: Option<String>,
    pub reply_to_message: Option<i64>,
}

/// A message the worker is about to hand to the provider.
pub(crate) struct ClaimedSend {
    pub id: i64,
    pub raw: Vec<u8>,
    pub thread_ref: Option<String>,
}

/// A message whose last attempt has an unknown outcome, to look up in sent mail.
pub(crate) struct UnverifiedSend {
    pub id: i64,
    pub rfc_message_id: String,
}

/// How a delivery attempt or a lookup ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SendResolution {
    Sent {
        reference: Option<String>,
    },
    /// Refused by the provider; nothing was sent.
    Failed,
    /// Certainly not sent; try again later.
    Rescheduled,
    /// Not found in sent mail after an unknown outcome.
    Uncertain {
        checked_at: i64,
    },
}

/// One listed outgoing message.
pub(crate) struct OutgoingRow {
    pub outgoing_id: i64,
    pub status: String,
    pub subject: String,
    pub to_text: String,
    pub send_after: i64,
}

impl AccountStore {
    /// Stores a finished message for delivery after `send_after`. When it was made
    /// from a stored draft, that draft leaves the drafts in the same transaction.
    /// `None` when the draft was edited or removed in the meantime, so nothing was
    /// queued.
    pub(crate) async fn queue_outgoing(
        &self,
        message: &QueuedMessage<'_>,
    ) -> Result<Option<i64>, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        if let Some(source) = message.source_draft {
            let current = sqlx::query_scalar!(
                "SELECT draft_id FROM drafts WHERE draft_id = ? AND version = ?",
                source.draft_id,
                source.version
            )
            .fetch_optional(&mut *transaction)
            .await?;
            if current.is_none() {
                return Ok(None);
            }
        }
        let draft = message.draft;
        let restore = &message.restore;
        let draft_pushed = i64::from(restore.pushed);
        let id = sqlx::query_scalar!(
            r#"INSERT INTO outgoing_messages
                   (rfc_message_id, raw, to_text, cc_text, bcc_text, subject, body, body_html_v1,
                    reply_to_message, thread_ref, send_after, created_at, status,
                    draft_message_id, draft_remote_ref, draft_remote_revision, draft_pushed,
                    in_reply_to_id, references_text)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'scheduled', ?, ?, ?, ?, ?, ?)
               RETURNING outgoing_id AS "outgoing_id!""#,
            message.rfc_message_id,
            message.raw,
            draft.to,
            draft.cc,
            draft.bcc,
            draft.subject,
            draft.body,
            draft.body_html_v1,
            draft.reply_to_message,
            message.thread_ref,
            message.send_after,
            message.created_at,
            restore.message_id,
            restore.remote_ref,
            restore.remote_revision,
            draft_pushed,
            restore.in_reply_to_id,
            restore.references
        )
        .fetch_one(&mut *transaction)
        .await?;
        if let Some(source) = message.source_draft {
            // The draft's files move to the message: protected from eviction until
            // it is sent, and given back to the draft by an undo.
            sqlx::query!(
                "INSERT INTO outgoing_attachments
                     (outgoing_id, position, file_hash, file_name, content_type, size)
                 SELECT ?, draft_attachment_id, file_hash, file_name, content_type, size
                 FROM draft_attachments WHERE draft_id = ?",
                id,
                source.draft_id
            )
            .execute(&mut *transaction)
            .await?;
            sqlx::query!("DELETE FROM drafts WHERE draft_id = ?", source.draft_id)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        self.notify_change();
        Ok(Some(id))
    }

    /// Unfinished messages, then the most recently sent, newest first.
    pub(crate) async fn outgoing_list(&self) -> Result<Vec<OutgoingRow>, StoreError> {
        Ok(sqlx::query_as!(
            OutgoingRow,
            r#"SELECT outgoing_id AS "outgoing_id!", status, subject, to_text, send_after
               FROM outgoing_messages
               WHERE status <> 'sent'
                  OR outgoing_id IN (SELECT outgoing_id FROM outgoing_messages
                                     WHERE status = 'sent'
                                     ORDER BY outgoing_id DESC LIMIT ?)
               ORDER BY outgoing_id DESC"#,
            SENT_KEPT
        )
        .fetch_all(&self.readers)
        .await?)
    }

    /// Takes a message out of the queue while it is still waiting and puts it back
    /// among the drafts. `None` once delivery has started or it is finished.
    pub(crate) async fn cancel_scheduled(
        &self,
        id: i64,
        now: i64,
    ) -> Result<Option<RestoredDraft>, StoreError> {
        self.restore_as_draft(id, "scheduled", "scheduled", now)
            .await
    }

    /// Discards a refused or uncertain message, putting it back among the drafts.
    pub(crate) async fn discard_unsent(
        &self,
        id: i64,
        now: i64,
    ) -> Result<Option<RestoredDraft>, StoreError> {
        self.restore_as_draft(id, "failed", "uncertain", now).await
    }

    /// Removes the message from the queue and stores what the person wrote as a
    /// draft again, in one transaction: undoing never loses the text, even if the
    /// app quits at that moment.
    async fn restore_as_draft(
        &self,
        id: i64,
        allowed: &str,
        also_allowed: &str,
        now: i64,
    ) -> Result<Option<RestoredDraft>, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let removed = sqlx::query!(
            r#"DELETE FROM outgoing_messages
               WHERE outgoing_id = ? AND status IN (?, ?)
               RETURNING to_text, cc_text, bcc_text, subject, body, body_html_v1, reply_to_message,
                         thread_ref, draft_message_id, draft_remote_ref,
                         draft_remote_revision, draft_pushed, in_reply_to_id, references_text"#,
            id,
            allowed,
            also_allowed
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(removed) = removed else {
            return Ok(None);
        };
        let draft_id = sqlx::query_scalar!(
            r#"INSERT INTO drafts
                   (rfc_message_id, to_text, cc_text, bcc_text, subject, body, body_html_v1,
                    reply_to_message, in_reply_to_id, references_text, thread_ref,
                    created_at, updated_at, version, pushed_version, remote_ref,
                    remote_revision)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, ?)
               RETURNING draft_id AS "draft_id!""#,
            removed.draft_message_id,
            removed.to_text,
            removed.cc_text,
            removed.bcc_text,
            removed.subject,
            removed.body,
            removed.body_html_v1,
            removed.reply_to_message,
            removed.in_reply_to_id,
            removed.references_text,
            removed.thread_ref,
            now,
            now,
            removed.draft_pushed,
            removed.draft_remote_ref,
            removed.draft_remote_revision
        )
        .fetch_one(&mut *transaction)
        .await?;
        sqlx::query!(
            "INSERT INTO draft_attachments (draft_id, file_hash, file_name, content_type, size)
             SELECT ?, file_hash, file_name, content_type, size
             FROM outgoing_attachments WHERE outgoing_id = ? ORDER BY position",
            draft_id,
            id
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!("DELETE FROM outgoing_attachments WHERE outgoing_id = ?", id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        self.notify_change();
        Ok(Some(RestoredDraft {
            draft_id,
            draft: StoredDraft {
                to: removed.to_text,
                cc: removed.cc_text,
                bcc: removed.bcc_text,
                subject: removed.subject,
                body: removed.body,
                body_html_v1: removed.body_html_v1,
                reply_to_message: removed.reply_to_message,
            },
        }))
    }

    /// Marks the next due message as being sent and returns it. The mark is
    /// committed before the provider is called, so a crash during the attempt
    /// leaves it to be verified rather than sent again.
    pub(crate) async fn claim_due_send(&self, now: i64) -> Result<Option<ClaimedSend>, StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let claimed = sqlx::query_as!(
            ClaimedSend,
            r#"UPDATE outgoing_messages SET status = 'sending'
               WHERE outgoing_id = (SELECT outgoing_id FROM outgoing_messages
                                    WHERE status = 'scheduled' AND send_after <= ?
                                    ORDER BY send_after, outgoing_id LIMIT 1)
               RETURNING outgoing_id AS "id!", raw AS "raw!", thread_ref"#,
            now
        )
        .fetch_optional(writer)
        .await?;
        if claimed.is_some() {
            self.notify_change();
        }
        Ok(claimed)
    }

    /// Messages whose attempt has an unknown outcome: interrupted by a crash or an
    /// unclear reply.
    pub(crate) async fn unverified_sends(&self) -> Result<Vec<UnverifiedSend>, StoreError> {
        Ok(sqlx::query_as!(
            UnverifiedSend,
            r#"SELECT outgoing_id AS "id!", rfc_message_id FROM outgoing_messages
               WHERE status = 'sending' ORDER BY outgoing_id"#
        )
        .fetch_all(&self.readers)
        .await?)
    }

    /// Uncertain messages worth looking for again: a provider's search can lag a
    /// message it just accepted. Each is checked at most once per `interval`,
    /// for `window` after it was written.
    pub(crate) async fn uncertain_to_recheck(
        &self,
        now: i64,
        interval: i64,
        window: i64,
    ) -> Result<Vec<UnverifiedSend>, StoreError> {
        let checked_before = now.saturating_sub(interval);
        let created_after = now.saturating_sub(window);
        Ok(sqlx::query_as!(
            UnverifiedSend,
            r#"SELECT outgoing_id AS "id!", rfc_message_id FROM outgoing_messages
               WHERE status = 'uncertain' AND created_at > ?
                 AND (checked_at IS NULL OR checked_at < ?)
               ORDER BY outgoing_id"#,
            created_after,
            checked_before
        )
        .fetch_all(&self.readers)
        .await?)
    }

    /// Records how an attempt or lookup ended. Only a message in `from` moves, so
    /// a late result for a message the person already resolved changes nothing.
    pub(crate) async fn resolve_send(
        &self,
        id: i64,
        from: &str,
        resolution: &SendResolution,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let (status, reference, checked_at) = match resolution {
            SendResolution::Sent { reference } => ("sent", reference.as_deref(), None),
            SendResolution::Failed => ("failed", None, None),
            SendResolution::Rescheduled => ("scheduled", None, None),
            SendResolution::Uncertain { checked_at } => ("uncertain", None, Some(*checked_at)),
        };
        let moved = sqlx::query!(
            "UPDATE outgoing_messages
             SET status = ?, sent_reference = COALESCE(?, sent_reference),
                 checked_at = COALESCE(?, checked_at)
             WHERE outgoing_id = ? AND status = ?",
            status,
            reference,
            checked_at,
            id,
            from
        )
        .execute(&mut *writer)
        .await?;
        if status == "sent" && moved.rows_affected() > 0 {
            schedule_draft_deletion(writer, id).await?;
            release_attachments(writer, id).await?;
        }
        if status == "sent" {
            sqlx::query!(
                "DELETE FROM outgoing_messages
                 WHERE status = 'sent' AND outgoing_id NOT IN
                     (SELECT outgoing_id FROM outgoing_messages WHERE status = 'sent'
                      ORDER BY outgoing_id DESC LIMIT ?)",
                SENT_KEPT
            )
            .execute(&mut *writer)
            .await?;
        }
        if moved.rows_affected() > 0 {
            self.notify_change();
        }
        Ok(())
    }

    /// Queues a refused or uncertain message again, now, as the person asked.
    pub(crate) async fn send_again(&self, id: i64, now: i64) -> Result<bool, StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let moved = sqlx::query!(
            "UPDATE outgoing_messages SET status = 'scheduled', send_after = ?
             WHERE outgoing_id = ? AND status IN ('failed', 'uncertain')",
            now,
            id
        )
        .execute(writer)
        .await?;
        let moved = moved.rows_affected() > 0;
        if moved {
            self.notify_change();
        }
        Ok(moved)
    }

    /// The person says an uncertain message did go out.
    pub(crate) async fn confirm_sent(&self, id: i64) -> Result<bool, StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let moved = sqlx::query!(
            "UPDATE outgoing_messages SET status = 'sent'
             WHERE outgoing_id = ? AND status = 'uncertain'",
            id
        )
        .execute(&mut *writer)
        .await?;
        let moved = moved.rows_affected() > 0;
        if moved {
            schedule_draft_deletion(writer, id).await?;
            release_attachments(writer, id).await?;
            self.notify_change();
        }
        Ok(moved)
    }

    /// When the earliest waiting message becomes due, if any.
    pub(crate) async fn next_send_after(&self) -> Result<Option<i64>, StoreError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT MIN(send_after) AS "next?: i64" FROM outgoing_messages
               WHERE status = 'scheduled'"#
        )
        .fetch_one(&self.readers)
        .await?)
    }

    /// How many messages have this delivery state ('failed' or 'uncertain'). Runtime
    /// SQL because the state is a parameter; it is never user input.
    pub(crate) async fn outgoing_count_in_state(&self, state: &str) -> Result<u32, StoreError> {
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM outgoing_messages WHERE status = ?")
                .bind(state)
                .fetch_one(&self.readers)
                .await?;
        u32::try_from(count).map_err(|_| StoreError::Corrupt)
    }

    /// Unsent messages: waiting, in flight, refused or uncertain.
    pub(crate) async fn unsent_message_count(&self) -> Result<u32, StoreError> {
        let count = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "count!: i64" FROM outgoing_messages WHERE status <> 'sent'"#
        )
        .fetch_one(&self.readers)
        .await?;
        u32::try_from(count).map_err(|_| StoreError::Corrupt)
    }
}

/// Once a message is sent its files no longer need protecting: they are no longer
/// part of unsent mail, and the next eviction may delete them.
async fn release_attachments(
    writer: &mut SqliteConnection,
    outgoing_id: i64,
) -> Result<(), StoreError> {
    sqlx::query!(
        "DELETE FROM outgoing_attachments WHERE outgoing_id = ?",
        outgoing_id
    )
    .execute(writer)
    .await?;
    Ok(())
}

/// Once a message made from a draft is sent, the provider's copy of that draft is
/// no longer wanted. Recorded here so it is deleted even if the app quits first.
async fn schedule_draft_deletion(
    writer: &mut SqliteConnection,
    outgoing_id: i64,
) -> Result<(), StoreError> {
    sqlx::query!(
        "INSERT OR IGNORE INTO draft_deletions (remote_ref)
         SELECT draft_remote_ref FROM outgoing_messages
         WHERE outgoing_id = ? AND draft_remote_ref IS NOT NULL",
        outgoing_id
    )
    .execute(writer)
    .await?;
    Ok(())
}
