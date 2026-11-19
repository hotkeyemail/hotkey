//! Keyset pages of a mailbox, newest first.
//!
//! Two ways to read a page, chosen by the mailbox's size, because each is fast
//! exactly where the other is slow:
//!
//! - **Arrival order**, for large mailboxes: walk `messages` newest first through
//!   `messages_by_arrival` and keep the rows in the mailbox, stopping when the page
//!   is full. A page costs about the page when the mailbox holds a good share of
//!   all mail (the Inbox: 0.06 ms at 100,000 messages), but a sparse mailbox makes
//!   the walk pass over almost everything.
//! - **Membership**, for small mailboxes: read the mailbox's members and sort
//!   them. Sorting a few thousand rows is cheap; sorting the whole Inbox for every
//!   page cost 20 ms at 100,000 messages (see docs/storage-design.md).
use sqlx::SqliteConnection;

use super::mailboxes::role_mailboxes;
use super::messages::{SummaryRow, summary_from_row};
use super::{AccountStore, StoreError};
use crate::organize::RoleMailboxes;
use crate::{AccountId, MailboxId, MessageSummary, Page, PageCursor, PagePosition, PageRequest};

/// Up to this many messages, a mailbox is paged by sorting its members.
const SMALL_MAILBOX: i64 = 2_000;

impl AccountStore {
    /// One page of the Inbox, newest first. Empty until the provider has
    /// described its mailboxes.
    pub(crate) async fn inbox_page(
        &self,
        account: AccountId,
        request: PageRequest,
    ) -> Result<Page, StoreError> {
        // One read transaction, so the page, its neighbors and the total come from
        // the same snapshot.
        let mut reader = self.readers.begin().await?;
        let roles = role_mailboxes(&mut reader).await?;
        let page = match roles.inbox {
            Some(inbox) => page_of(&mut reader, &roles, account, inbox, request).await?,
            None => empty_page(),
        };
        reader.commit().await?;
        Ok(page)
    }

    /// One page of any mailbox, newest first, or `None` when it does not exist.
    pub(crate) async fn mailbox_page(
        &self,
        account: AccountId,
        mailbox: MailboxId,
        request: PageRequest,
    ) -> Result<Option<Page>, StoreError> {
        let mut reader = self.readers.begin().await?;
        let mailbox_id = i64::from(mailbox.0);
        let exists = sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM mailboxes WHERE mailbox_id = ?) AS "exists!: bool""#,
            mailbox_id
        )
        .fetch_one(&mut *reader)
        .await?;
        if !exists {
            return Ok(None);
        }
        let roles = role_mailboxes(&mut reader).await?;
        let page = page_of(&mut reader, &roles, account, mailbox, request).await?;
        reader.commit().await?;
        Ok(Some(page))
    }
}

fn empty_page() -> Page {
    Page {
        messages: Vec::new(),
        total: 0,
        older: None,
        newer: None,
    }
}

async fn page_of(
    reader: &mut SqliteConnection,
    roles: &RoleMailboxes,
    account: AccountId,
    mailbox: MailboxId,
    request: PageRequest,
) -> Result<Page, StoreError> {
    let mailbox_id = i64::from(mailbox.0);
    let mailbox_size = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "total!: i64" FROM message_mailboxes WHERE mailbox_id = ?"#,
        mailbox_id
    )
    .fetch_one(&mut *reader)
    .await?;
    // The walk follows the mailbox's size, not the filtered count: a mailbox that is
    // mostly read still has to be walked the way its size calls for.
    let unread_only = request.is_unread_only();
    let total = if unread_only {
        sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "total!: i64"
               FROM message_mailboxes AS member
               JOIN messages ON messages.message_id = member.message_id
               WHERE member.mailbox_id = ? AND messages.unread"#,
            mailbox_id
        )
        .fetch_one(&mut *reader)
        .await?
    } else {
        mailbox_size
    };
    let walk = if mailbox_size <= SMALL_MAILBOX {
        Walk::Membership
    } else {
        Walk::ArrivalOrder
    };
    let pages = MailboxPages {
        account,
        mailbox_id,
        limit: request.limit(),
        unread_only,
        walk,
    };

    let mut position = request.position();
    let mut rows = pages
        .rows(reader, position, pages.limit_with_extra())
        .await?;
    let reached_newest =
        matches!(position, PagePosition::NewerThan(_)) && rows.len() <= pages.page_size();
    if reached_newest {
        // Going back reached the start: show a full first page rather than the
        // few messages newer than the cursor.
        position = PagePosition::Newest;
        rows = pages
            .rows(reader, position, pages.limit_with_extra())
            .await?;
    }
    let mut messages = rows
        .into_iter()
        .map(|row| summary_from_row(row, roles))
        .collect::<Result<Vec<_>, _>>()?;
    let (older, newer) = pages.neighbors(reader, position, &mut messages).await?;
    Ok(Page {
        messages,
        total: u32::try_from(total).map_err(|_| StoreError::Corrupt)?,
        older,
        newer,
    })
}

/// How a page's rows are found; see the module documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Walk {
    ArrivalOrder,
    Membership,
}

/// Keyset pages of one mailbox, newest first.
struct MailboxPages {
    account: AccountId,
    mailbox_id: i64,
    limit: u32,
    /// Only unread messages are part of the list.
    unread_only: bool,
    walk: Walk,
}

impl MailboxPages {
    fn page_size(&self) -> usize {
        usize::try_from(self.limit).unwrap_or(usize::MAX)
    }

    /// One more row than the page holds, so the caller can tell whether more follow.
    fn limit_with_extra(&self) -> i64 {
        i64::from(self.limit) + 1
    }

    fn cursor_of(&self, message: &MessageSummary) -> PageCursor {
        PageCursor {
            received_at: message.received_at,
            account_id: self.account,
            message_id: message.id,
        }
    }

    /// Up to `limit` rows from `position`. Older pages come newest first; newer
    /// pages come oldest first.
    async fn rows(
        &self,
        reader: &mut SqliteConnection,
        position: PagePosition,
        limit: i64,
    ) -> Result<Vec<SummaryRow>, StoreError> {
        let mailbox_id = self.mailbox_id;
        let unread_only = i64::from(self.unread_only);
        let rows = match (position, self.walk) {
            (PagePosition::Newest | PagePosition::OlderThan(_), walk) => {
                // No message is newer than the largest possible position.
                let (received_at, message_id) = match position {
                    PagePosition::OlderThan(cursor) => {
                        (cursor.received_at, i64::from(cursor.message_id.0))
                    }
                    _ => (i64::MAX, i64::MAX),
                };
                if walk == Walk::ArrivalOrder {
                    sqlx::query_as!(
                        SummaryRow,
                        r#"SELECT messages.message_id AS "message_id!", thread_id, received_at,
                                  sender_name, sender_address, subject, snippet, body_complete,
                                  unread,
                                  (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                                   WHERE membership.message_id = messages.message_id)
                                      AS "mailbox_ids?: String"
                           FROM messages
                           WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                                         WHERE member.message_id = messages.message_id
                                           AND member.mailbox_id = ?)
                             AND (received_at, messages.message_id) < (?, ?)
                             AND (? = 0 OR messages.unread)
                           ORDER BY received_at DESC, messages.message_id DESC
                           LIMIT ?"#,
                        mailbox_id,
                        received_at,
                        message_id,
                        unread_only,
                        limit
                    )
                    .fetch_all(&mut *reader)
                    .await?
                } else {
                    sqlx::query_as!(
                        SummaryRow,
                        r#"SELECT messages.message_id AS "message_id!", thread_id, received_at,
                                  sender_name, sender_address, subject, snippet, body_complete,
                                  unread,
                                  (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                                   WHERE membership.message_id = messages.message_id)
                                      AS "mailbox_ids?: String"
                           FROM message_mailboxes AS member
                           JOIN messages ON messages.message_id = member.message_id
                           WHERE member.mailbox_id = ?
                             AND (received_at, messages.message_id) < (?, ?)
                             AND (? = 0 OR messages.unread)
                           ORDER BY received_at DESC, messages.message_id DESC
                           LIMIT ?"#,
                        mailbox_id,
                        received_at,
                        message_id,
                        unread_only,
                        limit
                    )
                    .fetch_all(&mut *reader)
                    .await?
                }
            }
            (PagePosition::NewerThan(cursor), Walk::ArrivalOrder) => {
                let message_id = i64::from(cursor.message_id.0);
                sqlx::query_as!(
                    SummaryRow,
                    r#"SELECT messages.message_id AS "message_id!", thread_id, received_at,
                              sender_name, sender_address, subject, snippet, body_complete,
                                  unread,
                              (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                               WHERE membership.message_id = messages.message_id)
                                  AS "mailbox_ids?: String"
                       FROM messages
                       WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                                     WHERE member.message_id = messages.message_id
                                       AND member.mailbox_id = ?)
                         AND (received_at, messages.message_id) > (?, ?)
                         AND (? = 0 OR messages.unread)
                       ORDER BY received_at ASC, messages.message_id ASC
                       LIMIT ?"#,
                    mailbox_id,
                    cursor.received_at,
                    message_id,
                    unread_only,
                    limit
                )
                .fetch_all(&mut *reader)
                .await?
            }
            (PagePosition::NewerThan(cursor), Walk::Membership) => {
                let message_id = i64::from(cursor.message_id.0);
                sqlx::query_as!(
                    SummaryRow,
                    r#"SELECT messages.message_id AS "message_id!", thread_id, received_at,
                              sender_name, sender_address, subject, snippet, body_complete,
                                  unread,
                              (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                               WHERE membership.message_id = messages.message_id)
                                  AS "mailbox_ids?: String"
                       FROM message_mailboxes AS member
                       JOIN messages ON messages.message_id = member.message_id
                       WHERE member.mailbox_id = ?
                         AND (received_at, messages.message_id) > (?, ?)
                         AND (? = 0 OR messages.unread)
                       ORDER BY received_at ASC, messages.message_id ASC
                       LIMIT ?"#,
                    mailbox_id,
                    cursor.received_at,
                    message_id,
                    unread_only,
                    limit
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
        messages: &mut Vec<MessageSummary>,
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

        // "Is there anything beyond this edge?" is a one-row page in that direction.
        let (has_older, has_newer) = match position {
            PagePosition::Newest => (has_extra, false),
            PagePosition::OlderThan(_) => {
                let beyond = self
                    .rows(reader, PagePosition::NewerThan(newest), 1)
                    .await?;
                (has_extra, !beyond.is_empty())
            }
            PagePosition::NewerThan(_) => {
                let beyond = self
                    .rows(reader, PagePosition::OlderThan(oldest), 1)
                    .await?;
                (!beyond.is_empty(), has_extra)
            }
        };
        Ok((has_older.then_some(oldest), has_newer.then_some(newest)))
    }
}
