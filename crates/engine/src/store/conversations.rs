//! Conversations: a mailbox listed one row per thread, and unread counts.
//!
//! A conversation is a thread seen from one mailbox. Its row is the thread's newest
//! message in that mailbox, so a thread whose newest message is in Sent still shows
//! in the Inbox as long as an earlier message is there.
//!
//! A label lists its descendants too (`a` lists `a/b`), the way Gmail's own search does,
//! and an inbox category lists only the Inbox mail that carries it, so archiving a
//! message takes it out of the category.
//!
//! Rows are found by walking `messages` through `messages_by_arrival`, newest first,
//! like the arrival-order page walk in `paging`. That is quick for the Inbox and
//! other large mailboxes; a sparse mailbox walks past most mail. It has been
//! measured against the storage gate's 100,000-message database; see
//! docs/storage-design.md for the Phase 1 results.
use sqlx::SqliteConnection;

use super::mailboxes::role_mailboxes;
use super::messages::{SummaryRow, summary_from_row};
use super::{AccountStore, StoreError, id_from_column};
use crate::MailboxKind;
use crate::organize::RoleMailboxes;
use crate::{MailboxId, MessageSummary};

/// Which mailbox a conversation list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ListedMailbox {
    /// The mailbox with the Inbox role; an account that has none lists nothing.
    Inbox,
    Specific(MailboxId),
    /// A label by path, which may have no mailbox of its own: its descendants alone
    /// make a folder. Matched ignoring case, as providers treat label names.
    Folder(String),
}

/// The mailboxes a list reads, resolved from [`ListedMailbox`] inside one snapshot.
struct Selection {
    /// A message is listed when it is in any of these.
    members: Vec<i64>,
    /// And, when set, also in this mailbox (the Inbox, for a category).
    within: Option<i64>,
    /// Leave out conversations with a reminder: the Inbox shows them elsewhere.
    hide_reminded: bool,
}

impl Selection {
    fn empty() -> Self {
        Self {
            members: Vec::new(),
            within: None,
            hide_reminded: false,
        }
    }

    /// The members as the JSON array SQLite's `json_each` reads: integers only.
    fn members_json(&self) -> String {
        let ids: Vec<String> = self.members.iter().map(i64::to_string).collect();
        format!("[{}]", ids.join(","))
    }

    /// The mailbox whose provider counts describe this list exactly.
    fn single_mailbox(&self) -> Option<i64> {
        match (self.members.as_slice(), self.within) {
            ([only], None) => Some(*only),
            _ => None,
        }
    }
}

fn starred_selection(starred: MailboxId, roles: &RoleMailboxes) -> Selection {
    Selection {
        members: std::iter::once(starred)
            .chain(roles.colored_stars.iter().copied())
            .map(|mailbox| i64::from(mailbox.0))
            .collect(),
        within: None,
        hide_reminded: false,
    }
}

struct LabelRow {
    mailbox_id: i64,
    name: String,
    role: Option<String>,
    kind: Option<String>,
}

/// Whether `name` is `path` or below it, ignoring case.
fn in_folder(name: &str, path: &str) -> bool {
    let name = name.to_lowercase();
    let path = path.to_lowercase();
    name == path
        || name
            .strip_prefix(&path)
            .is_some_and(|rest| rest.starts_with('/'))
}

async fn resolve_selection(
    reader: &mut SqliteConnection,
    listed: &ListedMailbox,
    roles: &RoleMailboxes,
) -> Result<Option<Selection>, StoreError> {
    let labels = sqlx::query_as!(
        LabelRow,
        "SELECT mailbox_id, name, role, kind FROM mailboxes ORDER BY mailbox_id"
    )
    .fetch_all(reader)
    .await?;
    let is_label = |label: &LabelRow| {
        label.role.is_none()
            && matches!(
                MailboxKind::from_column(label.kind.as_deref()),
                MailboxKind::Label
            )
    };
    let selection = match listed {
        ListedMailbox::Inbox => match roles.inbox {
            Some(inbox) => Selection {
                members: vec![i64::from(inbox.0)],
                within: None,
                hide_reminded: true,
            },
            None => Selection::empty(),
        },
        ListedMailbox::Specific(mailbox) => {
            let id = i64::from(mailbox.0);
            let Some(label) = labels.iter().find(|label| label.mailbox_id == id) else {
                return Ok(None);
            };
            match MailboxKind::from_column(label.kind.as_deref()) {
                MailboxKind::Category(_) => match roles.inbox {
                    Some(inbox) => Selection {
                        members: vec![id],
                        within: Some(i64::from(inbox.0)),
                        hide_reminded: true,
                    },
                    None => Selection::empty(),
                },
                _ if roles.inbox == Some(*mailbox) => Selection {
                    members: vec![id],
                    within: None,
                    hide_reminded: true,
                },
                _ if roles.starred == Some(*mailbox) => starred_selection(*mailbox, roles),
                _ if is_label(label) => Selection {
                    members: labels
                        .iter()
                        .filter(|other| is_label(other) && in_folder(&other.name, &label.name))
                        .map(|other| other.mailbox_id)
                        .collect(),
                    within: None,
                    hide_reminded: false,
                },
                _ => Selection {
                    members: vec![id],
                    within: None,
                    hide_reminded: false,
                },
            }
        }
        ListedMailbox::Folder(path) => {
            let members: Vec<i64> = labels
                .iter()
                .filter(|label| is_label(label) && in_folder(&label.name, path))
                .map(|label| label.mailbox_id)
                .collect();
            if members.is_empty() {
                return Ok(None);
            }
            Selection {
                members,
                within: None,
                hide_reminded: false,
            }
        }
    };
    Ok(Some(selection))
}

/// Rows strictly beyond a position in `(arrival time, message ID)` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConversationWalk {
    /// Older than the position, newest first.
    OlderThan { received_at: i64, message_id: i64 },
    /// Newer than the position, oldest first.
    NewerThan { received_at: i64, message_id: i64 },
}

/// A conversation as the store reads it.
pub(crate) struct ConversationRecord {
    /// The thread's newest message in the listed mailbox.
    pub latest: MessageSummary,
    /// Every message of the thread, in any mailbox.
    pub message_count: u32,
    pub unread_count: u32,
}

/// The conversations of one read, and how many the mailbox holds in all.
pub(crate) struct ConversationSlice {
    pub mailbox: Option<MailboxId>,
    pub records: Vec<ConversationRecord>,
    pub total: u32,
}

/// One mailbox's number of conversations with unread mail.
pub(crate) struct MailboxUnread {
    pub mailbox: MailboxId,
    pub conversations: u32,
}

pub(super) struct ConversationRow {
    pub(super) message_id: i64,
    pub(super) thread_id: i64,
    pub(super) received_at: i64,
    pub(super) sender_name: String,
    pub(super) sender_address: String,
    pub(super) subject: String,
    pub(super) snippet: String,
    pub(super) body_complete: i64,
    pub(super) unread: i64,
    pub(super) mailbox_ids: Option<String>,
    pub(super) message_count: i64,
    pub(super) unread_count: i64,
}

impl AccountStore {
    /// Up to `limit` conversations beyond `walk`, and the mailbox's conversation
    /// count, from one snapshot. `None` when a specific mailbox does not exist.
    pub(crate) async fn conversations(
        &self,
        listed: &ListedMailbox,
        walk: ConversationWalk,
        unread_only: bool,
        limit: i64,
    ) -> Result<Option<ConversationSlice>, StoreError> {
        let mut reader = self.readers.begin().await?;
        let roles = role_mailboxes(&mut reader).await?;
        let Some(selection) = resolve_selection(&mut reader, listed, &roles).await? else {
            return Ok(None);
        };
        if selection.members.is_empty() {
            return Ok(Some(ConversationSlice {
                mailbox: None,
                records: Vec::new(),
                total: 0,
            }));
        }
        let rows = conversation_rows(&mut reader, &selection, walk, unread_only, limit).await?;
        let total = conversation_total(&mut reader, &selection, unread_only).await?;
        reader.commit().await?;
        let mailbox = selection
            .single_mailbox()
            .map(|id| id_from_column(id).map(MailboxId))
            .transpose()?;

        let records = rows
            .into_iter()
            .map(|row| record_from_row(row, &roles))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(ConversationSlice {
            mailbox,
            records,
            total,
        }))
    }

    /// For each mailbox holding unread mail, the number of conversations with unread
    /// mail in it. Mailboxes without any are left out.
    pub(crate) async fn unread_conversations(&self) -> Result<Vec<MailboxUnread>, StoreError> {
        let mut reader = self.readers.begin().await?;
        let roles = role_mailboxes(&mut reader).await?;
        let rows = sqlx::query!(
            r#"SELECT member.mailbox_id AS "mailbox_id!",
                      COUNT(DISTINCT messages.thread_id) AS "conversations!: i64"
               FROM message_mailboxes AS member
               JOIN messages ON messages.message_id = member.message_id
               WHERE messages.unread
               GROUP BY member.mailbox_id
               ORDER BY member.mailbox_id"#
        )
        .fetch_all(&mut *reader)
        .await?;
        let mut counts = rows
            .into_iter()
            .map(|row| {
                Ok(MailboxUnread {
                    mailbox: MailboxId(id_from_column(row.mailbox_id)?),
                    conversations: u32::try_from(row.conversations)
                        .map_err(|_| StoreError::Corrupt)?,
                })
            })
            .collect::<Result<Vec<_>, StoreError>>()?;
        if let Some(starred) = roles.starred.filter(|_| !roles.colored_stars.is_empty()) {
            let conversations =
                conversation_total(&mut reader, &starred_selection(starred, &roles), true).await?;
            counts.retain(|count| count.mailbox != starred);
            if conversations > 0 {
                counts.push(MailboxUnread {
                    mailbox: starred,
                    conversations,
                });
                counts.sort_by_key(|count| count.mailbox);
            }
        }
        reader.commit().await?;
        Ok(counts)
    }
}

pub(super) fn record_from_row(
    row: ConversationRow,
    roles: &RoleMailboxes,
) -> Result<ConversationRecord, StoreError> {
    let message_count = u32::try_from(row.message_count).map_err(|_| StoreError::Corrupt)?;
    let unread_count = u32::try_from(row.unread_count).map_err(|_| StoreError::Corrupt)?;
    let latest = summary_from_row(
        SummaryRow {
            message_id: row.message_id,
            thread_id: row.thread_id,
            received_at: row.received_at,
            sender_name: row.sender_name,
            sender_address: row.sender_address,
            subject: row.subject,
            snippet: row.snippet,
            body_complete: row.body_complete,
            unread: row.unread,
            mailbox_ids: row.mailbox_ids,
        },
        roles,
    )?;
    Ok(ConversationRecord {
        latest,
        message_count,
        unread_count,
    })
}

async fn conversation_total(
    reader: &mut SqliteConnection,
    selection: &Selection,
    unread_only: bool,
) -> Result<u32, StoreError> {
    let members = selection.members_json();
    let within = selection.within.unwrap_or(0);
    let unread_only = i64::from(unread_only);
    let hide_reminded = i64::from(selection.hide_reminded);
    let total = sqlx::query_scalar!(
        r#"SELECT COUNT(DISTINCT messages.thread_id) AS "total!: i64"
           FROM message_mailboxes AS member
           JOIN messages ON messages.message_id = member.message_id
           WHERE member.mailbox_id IN (SELECT value FROM json_each(?1))
             AND (?3 = 0 OR EXISTS (SELECT 1 FROM message_mailboxes AS within
                                    WHERE within.message_id = member.message_id
                                      AND within.mailbox_id = ?3))
             AND (?2 = 0 OR messages.unread)
             AND (?4 = 0 OR NOT EXISTS (SELECT 1 FROM reminders
                                        WHERE reminders.thread_id = messages.thread_id))"#,
        members,
        unread_only,
        within,
        hide_reminded
    )
    .fetch_one(reader)
    .await?;
    u32::try_from(total).map_err(|_| StoreError::Corrupt)
}

// The two walks differ only in comparison and order, which a prepared statement cannot
// parameterize. The "newest message in the mailbox" test and the unread filter are
// the same text in both. A message is "in the mailbox" when it is in any mailbox of
// the JSON array `?1` and, if `?6` is set, also in that mailbox. Keep each thread lookup outside its membership EXISTS:
// a join lets SQLite start at every mailbox member for every candidate row,
// instead of searching messages_by_thread and checking just those messages.
async fn conversation_rows(
    reader: &mut SqliteConnection,
    selection: &Selection,
    walk: ConversationWalk,
    unread_only: bool,
    limit: i64,
) -> Result<Vec<ConversationRow>, StoreError> {
    let members = selection.members_json();
    let within = selection.within.unwrap_or(0);
    let unread_only = i64::from(unread_only);
    let hide_reminded = i64::from(selection.hide_reminded);
    let rows = match walk {
        ConversationWalk::OlderThan {
            received_at,
            message_id,
        } => {
            sqlx::query_as!(
                ConversationRow,
                r#"SELECT messages.message_id AS "message_id!", messages.thread_id, received_at,
                          sender_name, sender_address, subject, snippet, body_complete, unread,
                          (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                           WHERE membership.message_id = messages.message_id)
                              AS "mailbox_ids?: String",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id)
                              AS "message_count!: i64",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id AND sibling.unread)
                              AS "unread_count!: i64"
                   FROM messages
                   WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                                 WHERE member.message_id = messages.message_id
                                   AND member.mailbox_id IN (SELECT value FROM json_each(?1))
                                   AND (?6 = 0 OR EXISTS (SELECT 1 FROM message_mailboxes AS member_within
                                        WHERE member_within.message_id = member.message_id
                                          AND member_within.mailbox_id = ?6)))
                     AND NOT EXISTS (
                         SELECT 1 FROM messages AS newer
                         WHERE newer.thread_id = messages.thread_id
                           AND EXISTS (SELECT 1 FROM message_mailboxes AS newer_member
                                       WHERE newer_member.message_id = newer.message_id
                                         AND newer_member.mailbox_id IN (SELECT value FROM json_each(?1))
                                   AND (?6 = 0 OR EXISTS (SELECT 1 FROM message_mailboxes AS newer_member_within
                                        WHERE newer_member_within.message_id = newer_member.message_id
                                          AND newer_member_within.mailbox_id = ?6)))
                           AND (newer.received_at, newer.message_id)
                               > (messages.received_at, messages.message_id))
                     AND (messages.received_at, messages.message_id) < (?2, ?3)
                     AND (?4 = 0 OR EXISTS (
                         SELECT 1 FROM messages AS sibling
                         WHERE sibling.thread_id = messages.thread_id AND sibling.unread
                           AND EXISTS (SELECT 1 FROM message_mailboxes AS sibling_member
                                       WHERE sibling_member.message_id = sibling.message_id
                                         AND sibling_member.mailbox_id IN (SELECT value FROM json_each(?1))
                                   AND (?6 = 0 OR EXISTS (SELECT 1 FROM message_mailboxes AS sibling_member_within
                                        WHERE sibling_member_within.message_id = sibling_member.message_id
                                          AND sibling_member_within.mailbox_id = ?6)))))
                     AND (?7 = 0 OR NOT EXISTS (SELECT 1 FROM reminders
                                                WHERE reminders.thread_id = messages.thread_id))
                   ORDER BY messages.received_at DESC, messages.message_id DESC
                   LIMIT ?5"#,
                members,
                received_at,
                message_id,
                unread_only,
                limit,
                within,
                hide_reminded
            )
            .fetch_all(reader)
            .await?
        }
        ConversationWalk::NewerThan {
            received_at,
            message_id,
        } => {
            sqlx::query_as!(
                ConversationRow,
                r#"SELECT messages.message_id AS "message_id!", messages.thread_id, received_at,
                          sender_name, sender_address, subject, snippet, body_complete, unread,
                          (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                           WHERE membership.message_id = messages.message_id)
                              AS "mailbox_ids?: String",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id)
                              AS "message_count!: i64",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id AND sibling.unread)
                              AS "unread_count!: i64"
                   FROM messages
                   WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                                 WHERE member.message_id = messages.message_id
                                   AND member.mailbox_id IN (SELECT value FROM json_each(?1))
                                   AND (?6 = 0 OR EXISTS (SELECT 1 FROM message_mailboxes AS member_within
                                        WHERE member_within.message_id = member.message_id
                                          AND member_within.mailbox_id = ?6)))
                     AND NOT EXISTS (
                         SELECT 1 FROM messages AS newer
                         WHERE newer.thread_id = messages.thread_id
                           AND EXISTS (SELECT 1 FROM message_mailboxes AS newer_member
                                       WHERE newer_member.message_id = newer.message_id
                                         AND newer_member.mailbox_id IN (SELECT value FROM json_each(?1))
                                   AND (?6 = 0 OR EXISTS (SELECT 1 FROM message_mailboxes AS newer_member_within
                                        WHERE newer_member_within.message_id = newer_member.message_id
                                          AND newer_member_within.mailbox_id = ?6)))
                           AND (newer.received_at, newer.message_id)
                               > (messages.received_at, messages.message_id))
                     AND (messages.received_at, messages.message_id) > (?2, ?3)
                     AND (?4 = 0 OR EXISTS (
                         SELECT 1 FROM messages AS sibling
                         WHERE sibling.thread_id = messages.thread_id AND sibling.unread
                           AND EXISTS (SELECT 1 FROM message_mailboxes AS sibling_member
                                       WHERE sibling_member.message_id = sibling.message_id
                                         AND sibling_member.mailbox_id IN (SELECT value FROM json_each(?1))
                                   AND (?6 = 0 OR EXISTS (SELECT 1 FROM message_mailboxes AS sibling_member_within
                                        WHERE sibling_member_within.message_id = sibling_member.message_id
                                          AND sibling_member_within.mailbox_id = ?6)))))
                     AND (?7 = 0 OR NOT EXISTS (SELECT 1 FROM reminders
                                                WHERE reminders.thread_id = messages.thread_id))
                   ORDER BY messages.received_at ASC, messages.message_id ASC
                   LIMIT ?5"#,
                members,
                received_at,
                message_id,
                unread_only,
                limit,
                within,
                hide_reminded
            )
            .fetch_all(reader)
            .await?
        }
    };
    Ok(rows)
}

pub(super) async fn conversation_record_of_thread(
    reader: &mut SqliteConnection,
    thread: i64,
    roles: &RoleMailboxes,
) -> Result<Option<ConversationRecord>, StoreError> {
    let row = sqlx::query_as!(
        ConversationRow,
        r#"SELECT messages.message_id AS "message_id!", messages.thread_id, received_at,
                  sender_name, sender_address, subject, snippet, body_complete, unread,
                  (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                   WHERE membership.message_id = messages.message_id)
                      AS "mailbox_ids?: String",
                  (SELECT COUNT(*) FROM messages AS sibling
                   WHERE sibling.thread_id = messages.thread_id)
                      AS "message_count!: i64",
                  (SELECT COUNT(*) FROM messages AS sibling
                   WHERE sibling.thread_id = messages.thread_id AND sibling.unread)
                      AS "unread_count!: i64"
           FROM messages
           WHERE messages.thread_id = ?
           ORDER BY messages.received_at DESC, messages.message_id DESC
           LIMIT 1"#,
        thread
    )
    .fetch_optional(reader)
    .await?;
    row.map(|row| record_from_row(row, roles)).transpose()
}
