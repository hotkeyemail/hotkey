//! Keyset pages of a mailbox, newest first.
use sqlx::SqliteConnection;

use super::mailboxes::role_mailboxes;
use super::messages::{MessageRow, message_from_row};
use super::{AccountStore, StoreError};
use crate::{AccountId, Message, Page, PageCursor, PagePosition, PageRequest};

// Every page query walks `messages` in arrival order through `messages_by_arrival`
// and checks mailbox membership row by row, so a page costs the page, not the
// mailbox. The obvious join drives from the mailbox's membership instead and sorts
// all of it for every page: 20 ms at 100,000 messages instead of 0.06 ms, and
// growing with the mailbox. Keep the EXISTS form when editing these queries.
impl AccountStore {
    /// One page of the Inbox, newest first.
    pub(crate) async fn inbox_page(
        &self,
        account: AccountId,
        request: PageRequest,
    ) -> Result<Page, StoreError> {
        // One read transaction, so the page, its neighbors and the total come from
        // the same snapshot.
        let mut reader = self.readers.begin().await?;
        let roles = role_mailboxes(&mut reader).await?;
        let Some(inbox) = roles.inbox else {
            // No Inbox yet: the provider has not described its mailboxes.
            return Ok(Page {
                messages: Vec::new(),
                total: 0,
                older: None,
                newer: None,
            });
        };
        let mailbox = MailboxPages {
            account,
            mailbox_id: i64::from(inbox.0),
            limit: request.limit(),
        };

        let mut position = request.position();
        let mut rows = mailbox.rows(&mut reader, position).await?;
        let reached_newest =
            matches!(position, PagePosition::NewerThan(_)) && rows.len() <= mailbox.page_size();
        if reached_newest {
            // Going back reached the start: show a full first page rather than the
            // few messages newer than the cursor.
            position = PagePosition::Newest;
            rows = mailbox.rows(&mut reader, position).await?;
        }
        let total = mailbox.total(&mut reader).await?;
        let mut messages = rows
            .into_iter()
            .map(|row| message_from_row(row, &roles))
            .collect::<Result<Vec<_>, _>>()?;
        let (older, newer) = mailbox
            .neighbors(&mut reader, position, &mut messages)
            .await?;
        reader.commit().await?;

        Ok(Page {
            messages,
            total: u32::try_from(total).map_err(|_| StoreError::Corrupt)?,
            older,
            newer,
        })
    }
}

/// Keyset pages of one mailbox, newest first.
struct MailboxPages {
    account: AccountId,
    mailbox_id: i64,
    limit: u32,
}

impl MailboxPages {
    fn page_size(&self) -> usize {
        usize::try_from(self.limit).unwrap_or(usize::MAX)
    }

    fn cursor_of(&self, message: &Message) -> PageCursor {
        PageCursor {
            received_at: message.received_at,
            account_id: self.account,
            message_id: message.id,
        }
    }

    /// Up to one more row than the page holds, so the caller can tell whether more
    /// follow. Older pages come newest first; newer pages come oldest first.
    async fn rows(
        &self,
        reader: &mut SqliteConnection,
        position: PagePosition,
    ) -> Result<Vec<MessageRow>, StoreError> {
        let fetch = i64::from(self.limit) + 1;
        let mailbox_id = self.mailbox_id;
        let rows = match position {
            PagePosition::Newest | PagePosition::OlderThan(_) => {
                // No message is newer than the largest possible position.
                let (received_at, message_id) = match position {
                    PagePosition::OlderThan(cursor) => {
                        (cursor.received_at, i64::from(cursor.message_id.0))
                    }
                    _ => (i64::MAX, i64::MAX),
                };
                sqlx::query_as!(
                    MessageRow,
                    r#"SELECT messages.message_id AS "message_id!", thread_id, received_at,
                              sender, subject, body, body_complete, unread,
                              (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                               WHERE membership.message_id = messages.message_id)
                                  AS "mailbox_ids?: String"
                       FROM messages
                       WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                                     WHERE member.message_id = messages.message_id
                                       AND member.mailbox_id = ?)
                         AND (received_at, messages.message_id) < (?, ?)
                       ORDER BY received_at DESC, messages.message_id DESC
                       LIMIT ?"#,
                    mailbox_id,
                    received_at,
                    message_id,
                    fetch
                )
                .fetch_all(&mut *reader)
                .await?
            }
            PagePosition::NewerThan(cursor) => {
                let message_id = i64::from(cursor.message_id.0);
                sqlx::query_as!(
                    MessageRow,
                    r#"SELECT messages.message_id AS "message_id!", thread_id, received_at,
                              sender, subject, body, body_complete, unread,
                              (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                               WHERE membership.message_id = messages.message_id)
                                  AS "mailbox_ids?: String"
                       FROM messages
                       WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                                     WHERE member.message_id = messages.message_id
                                       AND member.mailbox_id = ?)
                         AND (received_at, messages.message_id) > (?, ?)
                       ORDER BY received_at ASC, messages.message_id ASC
                       LIMIT ?"#,
                    mailbox_id,
                    cursor.received_at,
                    message_id,
                    fetch
                )
                .fetch_all(&mut *reader)
                .await?
            }
        };
        Ok(rows)
    }

    /// Trims `messages` to the page, puts them newest first, and returns the
    /// cursors to the older and newer pages, if any.
    async fn neighbors(
        &self,
        reader: &mut SqliteConnection,
        position: PagePosition,
        messages: &mut Vec<Message>,
    ) -> Result<(Option<PageCursor>, Option<PageCursor>), StoreError> {
        let has_extra = messages.len() > self.page_size();
        messages.truncate(self.page_size());
        if matches!(position, PagePosition::NewerThan(_)) {
            messages.reverse();
        }
        let (Some(newest), Some(oldest)) = (messages.first(), messages.last()) else {
            return Ok((None, None));
        };
        let newest = self.cursor_of(newest);
        let oldest = self.cursor_of(oldest);

        let (has_older, has_newer) = match position {
            PagePosition::Newest => (has_extra, false),
            PagePosition::OlderThan(_) => (has_extra, self.any_newer_than(reader, newest).await?),
            PagePosition::NewerThan(_) => (self.any_older_than(reader, oldest).await?, has_extra),
        };
        Ok((has_older.then_some(oldest), has_newer.then_some(newest)))
    }

    async fn any_newer_than(
        &self,
        reader: &mut SqliteConnection,
        cursor: PageCursor,
    ) -> Result<bool, StoreError> {
        let message_id = i64::from(cursor.message_id.0);
        let found = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM messages
                   WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                                 WHERE member.message_id = messages.message_id
                                   AND member.mailbox_id = ?)
                     AND (received_at, messages.message_id) > (?, ?)
               ) AS "found!: bool""#,
            self.mailbox_id,
            cursor.received_at,
            message_id
        )
        .fetch_one(&mut *reader)
        .await?;
        Ok(found)
    }

    async fn any_older_than(
        &self,
        reader: &mut SqliteConnection,
        cursor: PageCursor,
    ) -> Result<bool, StoreError> {
        let message_id = i64::from(cursor.message_id.0);
        let found = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM messages
                   WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                                 WHERE member.message_id = messages.message_id
                                   AND member.mailbox_id = ?)
                     AND (received_at, messages.message_id) < (?, ?)
               ) AS "found!: bool""#,
            self.mailbox_id,
            cursor.received_at,
            message_id
        )
        .fetch_one(&mut *reader)
        .await?;
        Ok(found)
    }

    async fn total(&self, reader: &mut SqliteConnection) -> Result<i64, StoreError> {
        let total = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "total!: i64" FROM message_mailboxes WHERE mailbox_id = ?"#,
            self.mailbox_id
        )
        .fetch_one(&mut *reader)
        .await?;
        Ok(total)
    }
}
