//! The full-text index over stored messages.
use super::mailboxes::role_mailboxes;
use super::messages::{SummaryRow, summary_from_row};
use sqlx::Connection;

use super::{AccountStore, StoreError, open_writer};
use crate::{MessageSummary, SearchCursor, SearchFilters};

/// Messages indexed per step of a rebuild.
const REBUILD_CHUNK: i64 = 2_000;

impl AccountStore {
    /// Messages matching the FTS5 `expression`, newest first, leaving out Trash
    /// and messages with no mailbox (copies the provider no longer has).
    #[cfg(test)]
    pub(crate) async fn search(
        &self,
        expression: &str,
        limit: u32,
        unread_only: bool,
    ) -> Result<Vec<MessageSummary>, StoreError> {
        self.search_page(expression, limit, unread_only, None).await
    }

    /// Like [`AccountStore::search`], continuing with the matches older than `after`.
    #[cfg(test)]
    pub(crate) async fn search_page(
        &self,
        expression: &str,
        limit: u32,
        unread_only: bool,
        after: Option<SearchCursor>,
    ) -> Result<Vec<MessageSummary>, StoreError> {
        self.search_with_filters(
            Some(expression),
            &SearchFilters::default(),
            limit,
            unread_only,
            after,
        )
        .await
    }

    pub(crate) async fn search_with_filters(
        &self,
        expression: Option<&str>,
        filters: &SearchFilters,
        limit: u32,
        unread_only: bool,
        after: Option<SearchCursor>,
    ) -> Result<Vec<MessageSummary>, StoreError> {
        let sender = filters.sender.as_deref();
        let recipient = filters.recipient.as_deref();
        let since = filters.received_after;
        let before = filters.received_before;
        let mailbox = filters.mailbox.map(|id| i64::from(id.0));
        let attachment = i64::from(filters.has_attachment);
        let conversations = i64::from(filters.conversations);
        let mut reader = self.readers.acquire().await?;
        let roles = role_mailboxes(&mut reader).await?;
        // No Trash mailbox yet: no message can be in it. IDs start at 1.
        let trash = roles.trash.map_or(0, |trash| i64::from(trash.0));
        let limit = i64::from(limit);
        let unread_only = i64::from(unread_only);
        // The first page has no position; otherwise only older matches qualify.
        let from_start = i64::from(after.is_none());
        let after_received_at = after.map_or(0, |cursor| cursor.received_at);
        let after_message_id = after.map_or(0, |cursor| i64::from(cursor.message_id.0));
        // Two steps: pick the newest matches by ID alone, then read whole messages
        // for just those. Sorting full rows would drag every match's body, up to
        // tens of kilobytes each, through the sorter before the limit applies:
        // 330 ms against 2,000 matches at 100,000 messages.
        let rows = sqlx::query_as!(
            SummaryRow,
            r#"SELECT messages.message_id AS "message_id!", messages.thread_id,
                      messages.received_at, messages.sender_name,
                      messages.sender_address, messages.subject, messages.snippet,
                      messages.body_complete, messages.unread,
                      (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                       WHERE membership.message_id = messages.message_id)
                          AS "mailbox_ids?: String"
               FROM messages
               WHERE messages.message_id IN (
                   SELECT message_id FROM (
                   SELECT found.message_id, found.received_at,
                          ROW_NUMBER() OVER (PARTITION BY found.thread_id
                              ORDER BY found.received_at DESC, found.message_id DESC) AS rank
                   FROM messages AS found
                   WHERE (?1 IS NULL OR found.message_id IN
                          (SELECT rowid FROM mail_search WHERE mail_search MATCH ?1))
                     AND EXISTS (SELECT 1 FROM message_mailboxes AS member
                                 WHERE member.message_id = found.message_id)
                     AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                     WHERE trashed.message_id = found.message_id
                                       AND trashed.mailbox_id = ?2)
                     AND (?4 = 0 OR found.unread)
                     AND (?8 IS NULL OR instr(lower(found.sender), lower(?8)) > 0)
                     AND (?9 IS NULL OR instr(lower(found.to_recipients), lower(?9)) > 0
                          OR instr(lower(found.cc_recipients), lower(?9)) > 0)
                     AND (?10 IS NULL OR found.received_at >= ?10)
                     AND (?11 IS NULL OR found.received_at < ?11)
                     AND (?12 IS NULL OR EXISTS (SELECT 1 FROM message_mailboxes AS filtered
                          WHERE filtered.message_id = found.message_id AND filtered.mailbox_id = ?12))
                     AND (?13 = 0 OR EXISTS (SELECT 1 FROM message_attachments AS attachment
                          WHERE attachment.message_id = found.message_id AND attachment.inline = 0))
                   )
                   WHERE (?14 = 0 OR rank = 1)
                     AND (?5 = 1 OR received_at < ?6
                          OR (received_at = ?6 AND message_id < ?7))
                   ORDER BY received_at DESC, message_id DESC
                   LIMIT ?3)
               ORDER BY messages.received_at DESC, messages.message_id DESC"#,
            expression,
            trash,
            limit,
            unread_only,
            from_start,
            after_received_at,
            after_message_id,
            sender, recipient, since, before, mailbox, attachment, conversations
        )
        .fetch_all(&mut *reader)
        .await?;
        rows.into_iter()
            .map(|row| summary_from_row(row, &roles))
            .collect()
    }

    /// Recreates the index from the stored messages, a chunk at a time, reporting
    /// `(messages indexed, total)` after each chunk.
    ///
    /// The whole rebuild is one transaction on the writer, so readers keep using the
    /// old index until it commits, nothing writes while the index is half built (an
    /// update would then delete index entries that are not there yet), and a failure
    /// leaves the old index in place.
    pub(crate) async fn rebuild_search_index(
        &self,
        progress: &(dyn Fn(u32, u32) + Send + Sync),
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let total = sqlx::query_scalar!(r#"SELECT COUNT(*) AS "total!: i64" FROM messages"#)
            .fetch_one(&mut *transaction)
            .await?;
        let total = u32::try_from(total).map_err(|_| StoreError::Corrupt)?;
        sqlx::query!("INSERT INTO mail_search (mail_search) VALUES ('delete-all')")
            .execute(&mut *transaction)
            .await?;
        progress(0, total);
        let mut after = 0_i64;
        let mut indexed = 0_u32;
        loop {
            let chunk_end = sqlx::query_scalar!(
                r#"SELECT message_id AS "message_id!" FROM messages
                   WHERE message_id > ? ORDER BY message_id LIMIT 1 OFFSET ?"#,
                after,
                REBUILD_CHUNK - 1
            )
            .fetch_optional(&mut *transaction)
            .await?;
            // The last, short chunk has no row at the offset: take everything left.
            let upto = chunk_end.unwrap_or(i64::MAX);
            let added = sqlx::query!(
                "INSERT INTO mail_search (rowid, sender, subject, body)
                 SELECT message_id, sender, subject, body FROM messages
                 WHERE message_id > ? AND message_id <= ? ORDER BY message_id",
                after,
                upto
            )
            .execute(&mut *transaction)
            .await?;
            indexed =
                indexed.saturating_add(u32::try_from(added.rows_affected()).unwrap_or(u32::MAX));
            progress(indexed.min(total), total);
            match chunk_end {
                Some(end) => after = end,
                None => break,
            }
            // Let other tasks run between chunks of a large mailbox.
            tokio::task::yield_now().await;
        }
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }
}
