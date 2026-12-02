//! Messages: storing headers and full messages, completing bodies, and reading
//! one message back.
use std::collections::BTreeSet;

use super::mailboxes::{mailbox_exists, role_mailboxes};
use super::snippet::snippet_of;
use super::{AccountStore, StoreError, WriteTransaction, id_from_column, open_writer};
use crate::mime::{Address, parse_address_list};
use crate::organize::RoleMailboxes;
use crate::{
    Error, MailboxId, Message, MessageId, MessageState, MessageSummary, NewMessage, ThreadId,
};
use sqlx::Connection;

/// A list row: a message without its body.
pub(super) struct SummaryRow {
    pub(super) message_id: i64,
    pub(super) thread_id: i64,
    pub(super) received_at: i64,
    pub(super) sender_name: String,
    pub(super) sender_address: String,
    pub(super) subject: String,
    pub(super) snippet: String,
    pub(super) body_complete: i64,
    pub(super) unread: i64,
    /// Comma-separated mailbox IDs, or `None` when the message is in none.
    pub(super) mailbox_ids: Option<String>,
}

/// One whole message, as the reader needs it.
struct FullRow {
    message_id: i64,
    thread_id: i64,
    received_at: i64,
    sender_name: String,
    sender_address: String,
    subject: String,
    body: String,
    body_complete: i64,
    to_recipients: String,
    cc_recipients: String,
    unread: i64,
    mailbox_ids: Option<String>,
}

fn sender_of(name: String, address: String) -> Address {
    Address {
        name: Some(name).filter(|name| !name.is_empty()),
        address,
    }
}

/// Reads a stored address list. Stored lists were written by the engine, so they
/// always read back; an unreadable one is shown as no recipients.
fn recipients_of(column: &str) -> Vec<Address> {
    parse_address_list(column).unwrap_or_default()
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

pub(super) fn summary_from_row(
    row: SummaryRow,
    roles: &RoleMailboxes,
) -> Result<MessageSummary, StoreError> {
    let mailboxes = mailbox_ids_from_column(row.mailbox_ids.as_deref())?;
    Ok(MessageSummary {
        id: MessageId(id_from_column(row.message_id)?),
        thread_id: ThreadId(id_from_column(row.thread_id)?),
        received_at: row.received_at,
        sender: sender_of(row.sender_name, row.sender_address),
        subject: row.subject,
        snippet: row.snippet,
        body_complete: row.body_complete != 0,
        state: state_of(&mailboxes, row.unread, roles),
        mailboxes: mailboxes.into_iter().collect(),
    })
}

fn message_from_row(row: FullRow, roles: &RoleMailboxes) -> Result<Message, StoreError> {
    let mailboxes = mailbox_ids_from_column(row.mailbox_ids.as_deref())?;
    Ok(Message {
        id: MessageId(id_from_column(row.message_id)?),
        thread_id: ThreadId(id_from_column(row.thread_id)?),
        received_at: row.received_at,
        sender: sender_of(row.sender_name, row.sender_address),
        subject: row.subject,
        body: row.body,
        body_complete: row.body_complete != 0,
        to: recipients_of(&row.to_recipients),
        cc: recipients_of(&row.cc_recipients),
        state: state_of(&mailboxes, row.unread, roles),
        mailboxes: mailboxes.into_iter().collect(),
    })
}

fn state_of(mailboxes: &BTreeSet<MailboxId>, unread: i64, roles: &RoleMailboxes) -> MessageState {
    MessageState {
        starred: roles.is_starred(mailboxes),
        folder: roles.folder_of(mailboxes),
        unread: unread != 0,
    }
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
            FullRow,
            r#"SELECT message_id AS "message_id!", thread_id, received_at, sender_name,
                      sender_address, subject, body, body_complete, to_recipients,
                      cc_recipients, unread,
                      (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                       WHERE membership.message_id = messages.message_id) AS "mailbox_ids?: String"
               FROM messages WHERE message_id = ?"#,
            message_id
        )
        .fetch_optional(&mut *reader)
        .await?;
        row.map(|row| message_from_row(row, &roles)).transpose()
    }

    /// Every message of a thread, oldest first; none when the thread does not exist.
    pub(crate) async fn thread_messages(
        &self,
        thread: ThreadId,
    ) -> Result<Vec<Message>, StoreError> {
        let thread_id = i64::from(thread.0);
        let mut reader = self.readers.begin().await?;
        let roles = role_mailboxes(&mut reader).await?;
        let rows = sqlx::query_as!(
            FullRow,
            r#"SELECT message_id AS "message_id!", thread_id, received_at, sender_name,
                      sender_address, subject, body, body_complete, to_recipients,
                      cc_recipients, unread,
                      (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                       WHERE membership.message_id = messages.message_id) AS "mailbox_ids?: String"
               FROM messages WHERE thread_id = ?
               ORDER BY received_at, message_id"#,
            thread_id
        )
        .fetch_all(&mut *reader)
        .await?;
        reader.commit().await?;
        rows.into_iter()
            .map(|row| message_from_row(row, &roles))
            .collect()
    }

    pub(crate) async fn message_exists(&self, id: MessageId) -> Result<bool, StoreError> {
        let exists =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM messages WHERE message_id = ?)")
                .bind(i64::from(id.0))
                .fetch_one(&self.readers)
                .await?;
        Ok(exists)
    }

    /// Puts a message whose body is missing at the front of the download queue.
    /// Returns whether the message exists and still lacks its body.
    pub(crate) async fn request_body(&self, id: MessageId) -> Result<bool, StoreError> {
        let message_id = i64::from(id.0);
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let requested = sqlx::query!(
            "UPDATE messages SET body_requested = 1
             WHERE message_id = ? AND body_complete = 0",
            message_id
        )
        .execute(writer)
        .await?;
        Ok(requested.rows_affected() > 0)
    }

    /// What replying to or forwarding a message needs, or `None` when it is gone.
    pub(crate) async fn reply_context(
        &self,
        id: MessageId,
    ) -> Result<Option<ReplyContext>, StoreError> {
        let message_id = i64::from(id.0);
        Ok(sqlx::query_as!(
            ReplyContext,
            r#"SELECT messages.sender_name, messages.sender_address, messages.subject,
                      messages.body,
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
    pub(crate) async fn add_header(
        &self,
        message: &NewMessage,
        snippet: Option<&str>,
    ) -> Result<(), Error> {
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
        let id = add_message(&mut transaction, message, BodyState::HeaderOnly).await?;
        if let Some(snippet) = snippet {
            let snippet = snippet_of(snippet);
            sqlx::query("UPDATE messages SET snippet = ? WHERE message_id = ?")
                .bind(snippet)
                .bind(id)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }

    /// Fills in the body of a header-only message with a download of the whole
    /// message, and keeps the raw copy and attachments with it, in one transaction.
    pub(crate) async fn complete_body(
        &self,
        scope: &str,
        reference: &str,
        parsed: &crate::mime::ParsedMessage,
        raw: &crate::raw_mime::RawCopy,
    ) -> Result<(), StoreError> {
        let reply = StoredReplyHeaders::of(&crate::ReplyHeaders::of(parsed));
        let search_line = sender_search_line(&parsed.sender);
        let sender_name = parsed.sender.name.as_deref().unwrap_or_default();
        let snippet = snippet_of(&parsed.body);
        let signals = crate::signals::extract(&parsed.subject, &parsed.body);
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let message_id = sqlx::query_scalar!(
            "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
            scope,
            reference
        )
        .fetch_optional(&mut *transaction)
        .await?;
        // The copy may have been removed while its body was downloading.
        let Some(message_id) = message_id else {
            return Ok(());
        };
        sqlx::query!(
            "UPDATE messages
             SET sender = ?, sender_name = ?, sender_address = ?, subject = ?, body = ?,
                 snippet = ?, rfc_message_id = ?, body_complete = 1, body_requested = 0,
                 reply_to = ?, reply_recipients = ?, thread_references = ?,
                 to_recipients = ?, cc_recipients = ?, unsubscribe_kind = ?,
                 unsubscribe_target = ?, unsubscribe_subject = ?
             WHERE message_id = ?",
            search_line,
            sender_name,
            parsed.sender.address,
            parsed.subject,
            parsed.body,
            snippet,
            parsed.message_id,
            reply.reply_to,
            reply.recipients,
            reply.references,
            reply.to,
            reply.cc,
            reply.unsubscribe.kind,
            reply.unsubscribe.target,
            reply.unsubscribe.subject,
            message_id
        )
        .execute(&mut *transaction)
        .await?;
        super::signals::record(&mut transaction, message_id, &signals).await?;
        let thread = sqlx::query!(
            "SELECT messages.thread_id, threads.provider_ref FROM messages
             JOIN threads ON threads.thread_id = messages.thread_id WHERE message_id = ?",
            message_id
        )
        .fetch_one(&mut *transaction)
        .await?;
        if thread.provider_ref.is_none() {
            let resolved = super::header_threads::resolve(
                &mut transaction,
                thread.thread_id,
                parsed.message_id.as_deref(),
                &parsed.references,
            )
            .await?;
            sqlx::query!(
                "UPDATE messages SET thread_id = ? WHERE message_id = ?",
                resolved,
                message_id
            )
            .execute(&mut *transaction)
            .await?;
        }
        super::raw::save_download(
            &mut transaction,
            message_id,
            &super::raw::Download {
                raw,
                attachments: &parsed.attachments,
                invite: parsed.invite.as_ref(),
            },
        )
        .await?;
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }
}

/// A stored message as a reply or forward sees it. Message content: no `Debug`.
pub(crate) struct ReplyContext {
    pub sender_name: String,
    pub sender_address: String,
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
    unsubscribe: super::unsubscribe::StoredUnsubscribe,
    reply_to: String,
    recipients: String,
    references: String,
    to: String,
    cc: String,
}

impl StoredReplyHeaders {
    fn of(headers: &crate::ReplyHeaders) -> Self {
        Self {
            unsubscribe: super::unsubscribe::StoredUnsubscribe::of(headers.unsubscribe.as_ref()),
            reply_to: crate::mime::format_address_list(&headers.reply_to),
            recipients: crate::mime::format_address_list(&headers.recipients),
            // Parsed identifiers never contain whitespace, so a space separates them.
            references: headers.references.join(" "),
            to: crate::mime::format_address_list(&headers.to),
            cc: crate::mime::format_address_list(&headers.cc),
        }
    }
}

/// The sender as one searchable line, `Name · address`, or whichever part exists.
/// The search index covers this column; readers use the separate name and address.
fn sender_search_line(sender: &Address) -> String {
    match sender.name.as_deref() {
        Some(name) if !sender.address.is_empty() && name != sender.address => {
            format!("{name} · {}", sender.address)
        }
        Some(name) => name.to_owned(),
        None => sender.address.clone(),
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

    // Cross-folder deduplication: if message has RFC Message-ID, check for existing
    // message with same Message-ID and matching fingerprint.
    if let Some(rfc_message_id) = &message.rfc_message_id {
        let fingerprint = compute_fingerprint(message);
        if let Some(existing_id) = find_existing_message(transaction, rfc_message_id, &fingerprint).await? {
            // Found matching message: add this location and mailboxes to it
            add_location_and_mailboxes(transaction, existing_id, message).await?;
            return Ok(existing_id);
        }
    }

    for &mailbox in &message.mailboxes {
        if !mailbox_exists(transaction, mailbox).await? {
            return Err(Error::MailboxNotFound);
        }
    }
    let mut thread_id = thread_for(transaction, message.provider_thread.as_deref()).await?;
    if message.provider_thread.is_none() {
        thread_id = super::header_threads::resolve(
            transaction,
            thread_id,
            message.rfc_message_id.as_deref(),
            &message.reply_headers.references,
        )
        .await?;
    }
    let unread = i64::from(message.unread);
    let body_complete = body.as_column();
    let reply = StoredReplyHeaders::of(&message.reply_headers);
    let search_line = sender_search_line(&message.sender);
    let sender_name = message.sender.name.as_deref().unwrap_or_default();
    let snippet = snippet_of(&message.body);
    let message_id = sqlx::query_scalar!(
        r#"INSERT INTO messages
               (thread_id, received_at, sender, sender_name, sender_address, subject, body,
                snippet, unread, rfc_message_id, body_complete, reply_to, reply_recipients,
                thread_references, to_recipients, cc_recipients, unsubscribe_kind,
                unsubscribe_target, unsubscribe_subject)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
           RETURNING message_id AS "message_id!""#,
        thread_id,
        message.received_at,
        search_line,
        sender_name,
        message.sender.address,
        message.subject,
        message.body,
        snippet,
        unread,
        message.rfc_message_id,
        body_complete,
        reply.reply_to,
        reply.recipients,
        reply.references,
        reply.to,
        reply.cc,
        reply.unsubscribe.kind,
        reply.unsubscribe.target,
        reply.unsubscribe.subject
    )
    .fetch_one(&mut **transaction)
    .await?;
    if body == BodyState::Complete {
        let signals = crate::signals::extract(&message.subject, &message.body);
        super::signals::record(transaction, message_id, &signals).await?;
    }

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

/// Computes a fingerprint of the message content for cross-folder deduplication.
/// This is a hash of sender, subject, body, and date that should be identical
/// for the same message delivered to different folders.
fn compute_fingerprint(message: &NewMessage) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    message.sender.address.hash(&mut hasher);
    message.sender.name.hash(&mut hasher);
    message.subject.hash(&mut hasher);
    message.body.hash(&mut hasher);
    message.received_at.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

/// Finds an existing message with the same RFC Message-ID and fingerprint.
async fn find_existing_message(
    transaction: &mut WriteTransaction<'_>,
    rfc_message_id: &str,
    fingerprint: &str,
) -> Result<Option<i64>, Error> {
    let existing = sqlx::query_scalar!(
        "SELECT message_id FROM messages WHERE rfc_message_id = ? AND fingerprint = ?",
        rfc_message_id,
        fingerprint
    )
    .fetch_optional(&mut **transaction)
    .await?;
    Ok(existing)
}

/// Adds a new location and mailboxes to an existing message.
async fn add_location_and_mailboxes(
    transaction: &mut WriteTransaction<'_>,
    message_id: i64,
    message: &NewMessage,
) -> Result<(), Error> {
    // Add mailboxes
    let membership: BTreeSet<MailboxId> = message.mailboxes.iter().copied().collect();
    for mailbox in membership {
        let mailbox_id = i64::from(mailbox.0);
        sqlx::query!(
            "INSERT OR IGNORE INTO message_mailboxes (message_id, mailbox_id) VALUES (?, ?)",
            message_id,
            mailbox_id
        )
        .execute(&mut **transaction)
        .await?;
    }

    // Add location
    if let Some(location) = &message.location {
        sqlx::query!(
            "INSERT OR IGNORE INTO message_locations (message_id, scope, reference) VALUES (?, ?, ?)",
            message_id,
            location.scope,
            location.reference
        )
        .execute(&mut **transaction)
        .await?;
    }

    Ok(())
}
