//! The full-text index over stored messages.
use super::mailboxes::role_mailboxes;
use super::messages::{SummaryRow, summary_from_row};
use super::{AccountStore, StoreError, open_writer};
use crate::{MessageSummary, SearchCursor};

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
    pub(crate) async fn search_page(
        &self,
        expression: &str,
        limit: u32,
        unread_only: bool,
        after: Option<SearchCursor>,
    ) -> Result<Vec<MessageSummary>, StoreError> {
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
                   SELECT found.message_id
                   FROM mail_search
                   JOIN messages AS found ON found.message_id = mail_search.rowid
                   WHERE mail_search MATCH ?1
                     AND EXISTS (SELECT 1 FROM message_mailboxes AS member
                                 WHERE member.message_id = found.message_id)
                     AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                     WHERE trashed.message_id = found.message_id
                                       AND trashed.mailbox_id = ?2)
                     AND (?4 = 0 OR found.unread)
                     AND (?5 = 1 OR found.received_at < ?6
                          OR (found.received_at = ?6 AND found.message_id < ?7))
                   ORDER BY found.received_at DESC, found.message_id DESC
                   LIMIT ?3)
               ORDER BY messages.received_at DESC, messages.message_id DESC"#,
            expression,
            trash,
            limit,
            unread_only,
            from_start,
            after_received_at,
            after_message_id
        )
        .fetch_all(&mut *reader)
        .await?;
        rows.into_iter()
            .map(|row| summary_from_row(row, &roles))
            .collect()
    }

    pub(crate) async fn rebuild_search_index(&self) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        sqlx::query!("INSERT INTO mail_search (mail_search) VALUES ('rebuild')")
            .execute(writer)
            .await?;
        self.notify_change();
        Ok(())
    }
}
