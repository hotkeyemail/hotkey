//! Messages: storing headers and full messages, completing bodies, and reading
//! one message back.
use std::collections::BTreeSet;

use super::mailboxes::{mailbox_exists, role_mailboxes};
use super::{AccountStore, StoreError, WriteTransaction, id_from_column, open_writer};
use crate::organize::RoleMailboxes;
use crate::{Error, MailboxId, Message, MessageId, MessageState, NewMessage, ThreadId};
use sqlx::Connection;

pub(super) struct MessageRow {
    pub(super) message_id: i64,
    pub(super) thread_id: i64,
    pub(super) received_at: i64,
    pub(super) sender: String,
    pub(super) subject: String,
    pub(super) body: String,
    pub(super) body_complete: i64,
    pub(super) unread: i64,
    /// Comma-separated mailbox IDs, or `None` when the message is in none.
    pub(super) mailbox_ids: Option<String>,
}

fn mailbox_ids_from_column(column: Option<&str>) -> Result<BTreeSet<MailboxId>, StoreError> {
    let Some(column) = column else {
        return Ok(BTreeSet::new());
    };
    column
        .split(',')
        .map(|id| {
            id.parse::<u32>()
                .map(MailboxId)
                .map_err(|_| StoreError::Corrupt)
        })
        .collect()
}

pub(super) fn message_from_row(
    row: MessageRow,
    roles: &RoleMailboxes,
) -> Result<Message, StoreError> {
    let mailboxes = mailbox_ids_from_column(row.mailbox_ids.as_deref())?;
    Ok(Message {
        id: MessageId(id_from_column(row.message_id)?),
        thread_id: ThreadId(id_from_column(row.thread_id)?),
        received_at: row.received_at,
        sender: row.sender,
        subject: row.subject,
        body: row.body,
        body_complete: row.body_complete != 0,
        state: MessageState {
            starred: roles.is_starred(&mailboxes),
            folder: roles.folder_of(&mailboxes),
            unread: row.unread != 0,
        },
        mailboxes: mailboxes.into_iter().collect(),
    })
}

/// The ID of the thread with `provider_ref`, creating it when new. Without a
/// provider reference the message starts a thread of its own.
async fn thread_for(
    transaction: &mut WriteTransaction<'_>,
    provider_ref: Option<&str>,
) -> Result<i64, StoreError> {
    if let Some(provider_ref) = provider_ref {
        let existing = sqlx::query_scalar!(
            "SELECT thread_id FROM threads WHERE provider_ref = ?",
            provider_ref
        )
        .fetch_optional(&mut **transaction)
        .await?;
        if let Some(thread_id) = existing {
            return Ok(thread_id);
        }
    }
    let created = sqlx::query_scalar!(
        r#"INSERT INTO threads (provider_ref) VALUES (?) RETURNING thread_id AS "thread_id!""#,
        provider_ref
    )
    .fetch_one(&mut **transaction)
    .await?;
    Ok(created)
}

impl AccountStore {
    /// Stores messages in one transaction, returning their IDs in input order. A
    /// message whose location is already stored keeps its content and state.
    pub(crate) async fn add_messages(
        &self,
        messages: &[NewMessage],
    ) -> Result<Vec<MessageId>, Error> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let mut ids = Vec::with_capacity(messages.len());
        for message in messages {
            let id = add_message(&mut transaction, message, BodyState::Complete).await?;
            ids.push(MessageId(id_from_column(id)?));
        }
        transaction.commit().await?;
        if !messages.is_empty() {
            self.notify_change();
        }
        Ok(ids)
    }

    pub(crate) async fn message(&self, id: MessageId) -> Result<Option<Message>, StoreError> {
        let message_id = i64::from(id.0);
        let mut reader = self.readers.acquire().await?;
        let roles = role_mailboxes(&mut reader).await?;
        let row = sqlx::query_as!(
            MessageRow,
            r#"SELECT message_id AS "message_id!", thread_id, received_at, sender, subject,
                      body, body_complete, unread,
                      (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                       WHERE membership.message_id = messages.message_id) AS "mailbox_ids?: String"
               FROM messages WHERE message_id = ?"#,
            message_id
        )
        .fetch_optional(&mut *reader)
        .await?;
        row.map(|row| message_from_row(row, &roles)).transpose()
    }

    /// What replying to or forwarding a message needs, or `None` when it is gone.
    pub(crate) async fn reply_context(
        &self,
        id: MessageId,
    ) -> Result<Option<ReplyContext>, StoreError> {
        let message_id = i64::from(id.0);
        Ok(sqlx::query_as!(
            ReplyContext,
            r#"SELECT messages.sender, messages.subject, messages.body,
                      messages.rfc_message_id, messages.reply_to, messages.reply_recipients,
                      messages.thread_references, threads.provider_ref AS thread_ref
               FROM messages JOIN threads ON threads.thread_id = messages.thread_id
               WHERE messages.message_id = ?"#,
            message_id
        )
        .fetch_optional(&self.readers)
        .await?)
    }

    /// Inserts a header-only message atomically with its incomplete marker.
    pub(crate) async fn add_header(&self, message: &NewMessage) -> Result<(), Error> {
        let location = message.location.as_ref().ok_or(Error::SourceUnavailable)?;
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let existing = sqlx::query_scalar!(
            "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
            location.scope,
            location.reference
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if existing.is_some() {
            return Ok(());
        }
        add_message(&mut transaction, message, BodyState::HeaderOnly).await?;
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }

    pub(crate) async fn complete_body(
        &self,
        scope: &str,
        reference: &str,
        parsed: &crate::mime::ParsedMessage,
    ) -> Result<(), StoreError> {
        let reply = StoredReplyHeaders::of(&crate::ReplyHeaders::of(parsed));
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let completed = sqlx::query!(
            "UPDATE messages
             SET sender = ?, subject = ?, body = ?, rfc_message_id = ?, body_complete = 1,
                 reply_to = ?, reply_recipients = ?, thread_references = ?
             WHERE message_id = (SELECT message_id FROM message_locations
                                 WHERE scope = ? AND reference = ?)",
            parsed.sender,
            parsed.subject,
            parsed.body,
            parsed.message_id,
            reply.reply_to,
            reply.recipients,
            reply.references,
            scope,
            reference
        )
        .execute(writer)
        .await?;
        // The copy may have been removed while its body was downloading.
        if completed.rows_affected() > 0 {
            self.notify_change();
        }
        Ok(())
    }
}

/// A stored message as a reply or forward sees it. Message content: no `Debug`.
pub(crate) struct ReplyContext {
    pub sender: String,
    pub subject: String,
    pub body: String,
    pub rfc_message_id: Option<String>,
    /// An address list as typed (see migration 0010).
    pub reply_to: String,
    pub reply_recipients: String,
    /// Message-IDs separated by spaces, oldest first.
    pub thread_references: String,
    /// The provider's thread, to file a reply in.
    pub thread_ref: Option<String>,
}

/// Reply headers in their column form (see migration 0010).
struct StoredReplyHeaders {
    reply_to: String,
    recipients: String,
    references: String,
}

impl StoredReplyHeaders {
    fn of(headers: &crate::ReplyHeaders) -> Self {
        Self {
            reply_to: crate::mime::format_address_list(&headers.reply_to),
            recipients: crate::mime::format_address_list(&headers.recipients),
            // Parsed identifiers never contain whitespace, so a space separates them.
            references: headers.references.join(" "),
        }
    }
}

/// Whether a stored message has been downloaded in full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BodyState {
    /// Headers only: sync still has to download the body.
    HeaderOnly,
    Complete,
}

impl BodyState {
    fn as_column(self) -> i64 {
        i64::from(self == Self::Complete)
    }
}

/// Stores one message unless its location is already known, returning its ID.
pub(super) async fn add_message(
    transaction: &mut WriteTransaction<'_>,
    message: &NewMessage,
    body: BodyState,
) -> Result<i64, Error> {
    if let Some(location) = &message.location {
        let known = sqlx::query_scalar!(
            "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
            location.scope,
            location.reference
        )
        .fetch_optional(&mut **transaction)
        .await?;
        if let Some(message_id) = known {
            return Ok(message_id);
        }
    }

    for &mailbox in &message.mailboxes {
        if !mailbox_exists(transaction, mailbox).await? {
            return Err(Error::MailboxNotFound);
        }
    }
    let thread_id = thread_for(transaction, message.provider_thread.as_deref()).await?;
    let unread = i64::from(message.unread);
    let body_complete = body.as_column();
    let reply = StoredReplyHeaders::of(&message.reply_headers);
    let message_id = sqlx::query_scalar!(
        r#"INSERT INTO messages
               (thread_id, received_at, sender, subject, body, unread, rfc_message_id,
                body_complete, reply_to, reply_recipients, thread_references)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
           RETURNING message_id AS "message_id!""#,
        thread_id,
        message.received_at,
        message.sender,
        message.subject,
        message.body,
        unread,
        message.rfc_message_id,
        body_complete,
        reply.reply_to,
        reply.recipients,
        reply.references
    )
    .fetch_one(&mut **transaction)
    .await?;

    let membership: BTreeSet<MailboxId> = message.mailboxes.iter().copied().collect();
    for mailbox in membership {
        let mailbox_id = i64::from(mailbox.0);
        sqlx::query!(
            "INSERT INTO message_mailboxes (message_id, mailbox_id) VALUES (?, ?)",
            message_id,
            mailbox_id
        )
        .execute(&mut **transaction)
        .await?;
    }
    if let Some(location) = &message.location {
        sqlx::query!(
            "INSERT INTO message_locations (message_id, scope, reference) VALUES (?, ?, ?)",
            message_id,
            location.scope,
            location.reference
        )
        .execute(&mut **transaction)
        .await?;
    }
    Ok(message_id)
}
