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
//! Paging, totals and per-mailbox unread counts read from the `mailbox_conversations`
//! projection (migration 0031) rather than scanning `messages` or `message_mailboxes`,
//! then hydrate only the winning page's message rows by primary key.
use std::collections::BTreeMap;

use sqlx::SqliteConnection;

use super::mailboxes::role_mailboxes;
use super::messages::{SummaryRow, summary_from_row};
use super::{AccountStore, StoreError, id_from_column, ids_json};
use crate::MailboxKind;
use crate::organize::RoleMailboxes;
use crate::{MailboxId, MessageSummary};

/// Below this unread total, a multi-mailbox unread page drives from the partial
/// unread index rather than walking every member mailbox in arrival order.
const SPARSE_UNION_UNREAD_LIMIT: u32 = 2_000;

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

/// What a mailbox's conversations are counted from: the mailboxes read and the
/// conversations left out.
///
/// The list, its total, the unread badge and the provider's figures all read the same
/// `Selection`, so they cannot disagree about what a list hides.
pub(super) enum Selection {
    Empty,
    /// One mailbox read directly from `mailbox_conversations`.
    Single {
        mailbox_id: i64,
        /// Leave out conversations with a reminder: the Inbox shows them elsewhere.
        hide_reminded: bool,
    },
    /// Two or more mailboxes merged per thread (nested labels or starred + colored stars).
    Union {
        members: Vec<i64>,
    },
    /// An inbox category intersected per message with the Inbox, hiding reminded threads.
    Category {
        category_id: i64,
        inbox_id: i64,
    },
}

impl Selection {
    fn from_members(members: Vec<i64>) -> Self {
        match members.as_slice() {
            [] => Self::Empty,
            [only] => Self::Single {
                mailbox_id: *only,
                hide_reminded: false,
            },
            _ => Self::Union { members },
        }
    }

    /// What `mailbox` lists by itself, leaving aside the labels nested under it.
    fn of_mailbox(mailbox: MailboxId, kind: MailboxKind, roles: &RoleMailboxes) -> Self {
        let mailbox_id = i64::from(mailbox.0);
        match kind {
            MailboxKind::Category(_) => match roles.inbox {
                Some(inbox) => Self::Category {
                    category_id: mailbox_id,
                    inbox_id: i64::from(inbox.0),
                },
                None => Self::Empty,
            },
            MailboxKind::Label
            | MailboxKind::Star(_)
            | MailboxKind::Important
            | MailboxKind::Chat
                if roles.starred == Some(mailbox) =>
            {
                starred_selection(mailbox, roles)
            }
            MailboxKind::Label
            | MailboxKind::Star(_)
            | MailboxKind::Important
            | MailboxKind::Chat => Self::Single {
                mailbox_id,
                hide_reminded: roles.inbox == Some(mailbox),
            },
        }
    }
}

fn starred_selection(starred: MailboxId, roles: &RoleMailboxes) -> Selection {
    let members: Vec<i64> = std::iter::once(starred)
        .chain(roles.colored_stars.iter().copied())
        .map(|mailbox| i64::from(mailbox.0))
        .collect();
    Selection::from_members(members)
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

async fn label_rows(reader: &mut SqliteConnection) -> Result<Vec<LabelRow>, StoreError> {
    Ok(sqlx::query_as!(
        LabelRow,
        "SELECT mailbox_id, name, role, kind FROM mailboxes ORDER BY mailbox_id"
    )
    .fetch_all(reader)
    .await?)
}

async fn resolve_selection(
    reader: &mut SqliteConnection,
    listed: &ListedMailbox,
    roles: &RoleMailboxes,
) -> Result<Option<Selection>, StoreError> {
    let labels = label_rows(reader).await?;
    let is_label = |label: &LabelRow| {
        label.role.is_none()
            && matches!(
                MailboxKind::from_column(label.kind.as_deref()),
                MailboxKind::Label
            )
    };
    let labels_in = |path: &str| -> Vec<i64> {
        labels
            .iter()
            .filter(|label| is_label(label) && in_folder(&label.name, path))
            .map(|label| label.mailbox_id)
            .collect()
    };
    let specific = |mailbox: MailboxId| {
        let label = labels
            .iter()
            .find(|label| label.mailbox_id == i64::from(mailbox.0))?;
        Some(if is_label(label) {
            Selection::from_members(labels_in(&label.name))
        } else {
            let kind = MailboxKind::from_column(label.kind.as_deref());
            Selection::of_mailbox(mailbox, kind, roles)
        })
    };
    Ok(match listed {
        ListedMailbox::Inbox => roles.inbox.map_or(Some(Selection::Empty), specific),
        ListedMailbox::Specific(mailbox) => specific(*mailbox),
        ListedMailbox::Folder(path) => {
            let members = labels_in(path);
            (!members.is_empty()).then(|| Selection::from_members(members))
        }
    })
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

/// The conversations of one read, and how many the mailbox holds in all, counting the
/// ones only the provider has while older mail is still downloading.
pub(crate) struct ConversationSlice {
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

struct RankedMessage {
    received_at: i64,
    message_id: i64,
}

impl AccountStore {
    /// Up to `limit` conversations beyond `walk` from one snapshot, and the mailbox's
    /// conversation count. `None` when a specific mailbox does not exist.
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
        if matches!(selection, Selection::Empty) {
            reader.commit().await?;
            return Ok(Some(ConversationSlice {
                records: Vec::new(),
                total: 0,
            }));
        }
        let total = conversation_total(&mut reader, &selection, unread_only).await?;
        let rows = if total == 0 || limit <= 0 {
            Vec::new()
        } else {
            conversation_rows(&mut reader, &selection, walk, unread_only, limit, total).await?
        };
        reader.commit().await?;
        let total = self
            .provider_total(&selection, unread_only)
            .await?
            .unwrap_or(total);

        let records = rows
            .into_iter()
            .map(|row| record_from_row(row, &roles))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(ConversationSlice { records, total }))
    }

    /// For each mailbox with unread conversations, how many its unread list holds. A
    /// label counts its own mail only, not the labels nested under it.
    pub(crate) async fn unread_conversations(&self) -> Result<Vec<MailboxUnread>, StoreError> {
        let mut reader = self.readers.begin().await?;
        let roles = role_mailboxes(&mut reader).await?;
        let mut selections = Vec::new();
        for label in label_rows(&mut reader).await? {
            let mailbox = MailboxId(id_from_column(label.mailbox_id)?);
            let kind = MailboxKind::from_column(label.kind.as_deref());
            selections.push((mailbox, Selection::of_mailbox(mailbox, kind, &roles)));
        }
        let rows = sqlx::query!(
            r#"SELECT mailbox_id AS "mailbox_id!",
                      COUNT(*) AS "conversations!: i64"
               FROM mailbox_conversations
               WHERE unread_count > 0
               GROUP BY mailbox_id
               ORDER BY mailbox_id"#
        )
        .fetch_all(&mut *reader)
        .await?;
        let mut counts = BTreeMap::new();
        for row in rows {
            let conversations =
                u32::try_from(row.conversations).map_err(|_| StoreError::Corrupt)?;
            counts.insert(MailboxId(id_from_column(row.mailbox_id)?), conversations);
        }
        // The grouped read is already right for a mailbox that lists all of its own
        // conversations, however many labels there are. Only the Inbox, Starred with
        // colored stars and the categories list something else.
        for (mailbox, selection) in &selections {
            match selection {
                Selection::Single {
                    hide_reminded: false,
                    ..
                } => {}
                Selection::Empty
                | Selection::Single {
                    hide_reminded: true,
                    ..
                }
                | Selection::Union { .. }
                | Selection::Category { .. } => {
                    let total = conversation_total(&mut reader, selection, true).await?;
                    counts.insert(*mailbox, total);
                }
            }
        }
        reader.commit().await?;
        counts.extend(self.provider_unread_totals(&selections).await?);
        Ok(counts
            .into_iter()
            .filter(|&(_, conversations)| conversations > 0)
            .map(|(mailbox, conversations)| MailboxUnread {
                mailbox,
                conversations,
            })
            .collect())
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
    // Separate unread-only queries spell `unread_count > 0` directly so SQLite
    // matches the partial covering index `mailbox_conversations_unread_by_arrival`.
    let total = match selection {
        Selection::Empty => 0,
        Selection::Single {
            mailbox_id,
            hide_reminded,
        } => match (unread_only, *hide_reminded) {
            (false, false) => {
                sqlx::query_scalar!(
                    r#"SELECT COUNT(*) AS "total!: i64"
                       FROM mailbox_conversations
                       WHERE mailbox_id = ?"#,
                    mailbox_id
                )
                .fetch_one(reader)
                .await?
            }
            (false, true) => {
                // Subtracting the reminded subset iterates only `reminders` instead
                // of probing `reminders` once per conversation in a large Inbox.
                sqlx::query_scalar!(
                    r#"SELECT (SELECT COUNT(*) FROM mailbox_conversations WHERE mailbox_id = ?1)
                            - (SELECT COUNT(*) FROM reminders AS r
                               WHERE EXISTS (SELECT 1 FROM mailbox_conversations AS mc
                                             WHERE mc.mailbox_id = ?1
                                               AND mc.thread_id = r.thread_id))
                           AS "total!: i64""#,
                    mailbox_id
                )
                .fetch_one(reader)
                .await?
            }
            (true, false) => {
                sqlx::query_scalar!(
                    r#"SELECT COUNT(*) AS "total!: i64"
                       FROM mailbox_conversations
                       WHERE mailbox_id = ? AND unread_count > 0"#,
                    mailbox_id
                )
                .fetch_one(reader)
                .await?
            }
            (true, true) => {
                sqlx::query_scalar!(
                    r#"SELECT (SELECT COUNT(*) FROM mailbox_conversations
                               WHERE mailbox_id = ?1 AND unread_count > 0)
                            - (SELECT COUNT(*) FROM reminders AS r
                               WHERE EXISTS (SELECT 1 FROM mailbox_conversations AS mc
                                             WHERE mc.mailbox_id = ?1
                                               AND mc.thread_id = r.thread_id
                                               AND mc.unread_count > 0))
                           AS "total!: i64""#,
                    mailbox_id
                )
                .fetch_one(reader)
                .await?
            }
        },
        Selection::Union { members } => {
            let members_json = ids_json(members);
            if unread_only {
                sqlx::query_scalar!(
                    r#"SELECT COUNT(DISTINCT thread_id) AS "total!: i64"
                       FROM mailbox_conversations
                       WHERE mailbox_id IN (SELECT value FROM json_each(?))
                         AND unread_count > 0"#,
                    members_json
                )
                .fetch_one(reader)
                .await?
            } else {
                sqlx::query_scalar!(
                    r#"SELECT COUNT(DISTINCT thread_id) AS "total!: i64"
                       FROM mailbox_conversations
                       WHERE mailbox_id IN (SELECT value FROM json_each(?))"#,
                    members_json
                )
                .fetch_one(reader)
                .await?
            }
        }
        Selection::Category {
            category_id,
            inbox_id,
        } => {
            if unread_only {
                sqlx::query_scalar!(
                    r#"SELECT COUNT(*) AS "total!: i64"
                       FROM mailbox_conversations AS mc_c
                       JOIN mailbox_conversations AS mc_i
                         ON mc_i.mailbox_id = ?2 AND mc_i.thread_id = mc_c.thread_id
                       WHERE mc_c.mailbox_id = ?1
                         AND mc_c.unread_count > 0
                         AND mc_i.unread_count > 0
                         AND NOT EXISTS (SELECT 1 FROM reminders
                                         WHERE reminders.thread_id = mc_c.thread_id)
                         AND (
                             mc_c.latest_unread_message_id = mc_i.latest_unread_message_id
                             OR (mc_c.latest_message_id = mc_i.latest_message_id
                                 AND (mc_c.unread_count = mc_c.message_count
                                      OR mc_i.unread_count = mc_i.message_count))
                             OR EXISTS (
                                 SELECT 1 FROM messages AS m INDEXED BY messages_by_thread
                                 JOIN message_mailboxes AS mm_c
                                   ON mm_c.message_id = m.message_id AND mm_c.mailbox_id = ?1
                                 JOIN message_mailboxes AS mm_i
                                   ON mm_i.message_id = m.message_id AND mm_i.mailbox_id = ?2
                                 WHERE m.thread_id = mc_c.thread_id AND m.unread
                             )
                         )"#,
                    category_id,
                    inbox_id
                )
                .fetch_one(reader)
                .await?
            } else {
                sqlx::query_scalar!(
                    r#"SELECT COUNT(*) AS "total!: i64"
                       FROM mailbox_conversations AS mc_c
                       JOIN mailbox_conversations AS mc_i
                         ON mc_i.mailbox_id = ?2 AND mc_i.thread_id = mc_c.thread_id
                       WHERE mc_c.mailbox_id = ?1
                         AND NOT EXISTS (SELECT 1 FROM reminders
                                         WHERE reminders.thread_id = mc_c.thread_id)
                         AND (mc_c.latest_message_id = mc_i.latest_message_id OR EXISTS (
                             SELECT 1 FROM messages AS m INDEXED BY messages_by_thread
                             JOIN message_mailboxes AS mm_c
                               ON mm_c.message_id = m.message_id AND mm_c.mailbox_id = ?1
                             JOIN message_mailboxes AS mm_i
                               ON mm_i.message_id = m.message_id AND mm_i.mailbox_id = ?2
                             WHERE m.thread_id = mc_c.thread_id
                         ))"#,
                    category_id,
                    inbox_id
                )
                .fetch_one(reader)
                .await?
            }
        }
    };
    u32::try_from(total).map_err(|_| StoreError::Corrupt)
}

async fn conversation_rows(
    reader: &mut SqliteConnection,
    selection: &Selection,
    walk: ConversationWalk,
    unread_only: bool,
    limit: i64,
    total: u32,
) -> Result<Vec<ConversationRow>, StoreError> {
    match selection {
        Selection::Empty => Ok(Vec::new()),
        Selection::Single {
            mailbox_id,
            hide_reminded,
        } => {
            single_mailbox_rows(
                reader,
                *mailbox_id,
                *hide_reminded,
                walk,
                unread_only,
                limit,
            )
            .await
        }
        Selection::Union { members } => {
            union_mailbox_rows(reader, members, walk, unread_only, limit, total).await
        }
        Selection::Category {
            category_id,
            inbox_id,
        } => category_rows(reader, *category_id, *inbox_id, walk, unread_only, limit).await,
    }
}

async fn single_mailbox_rows(
    reader: &mut SqliteConnection,
    mailbox_id: i64,
    hide_reminded: bool,
    walk: ConversationWalk,
    unread_only: bool,
    limit: i64,
) -> Result<Vec<ConversationRow>, StoreError> {
    let hide_reminded = i64::from(hide_reminded);
    let rows = match (walk, unread_only) {
        (
            ConversationWalk::OlderThan {
                received_at,
                message_id,
            },
            false,
        ) => {
            sqlx::query_as!(
                ConversationRow,
                r#"WITH page AS (
                       SELECT mc.latest_message_id AS message_id,
                              mc.latest_received_at AS received_at
                       FROM mailbox_conversations AS mc
                       WHERE mc.mailbox_id = ?1
                         AND (mc.latest_received_at, mc.latest_message_id) < (?2, ?3)
                         AND (?5 = 0 OR NOT EXISTS (SELECT 1 FROM reminders
                                                    WHERE reminders.thread_id = mc.thread_id))
                       ORDER BY mc.latest_received_at DESC, mc.latest_message_id DESC
                       LIMIT ?4
                   )
                   SELECT messages.message_id AS "message_id!", messages.thread_id,
                          messages.received_at, messages.sender_name, messages.sender_address,
                          messages.subject, messages.snippet, messages.body_complete,
                          messages.unread,
                          (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                           WHERE membership.message_id = messages.message_id)
                              AS "mailbox_ids?: String",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id)
                              AS "message_count!: i64",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id AND sibling.unread)
                              AS "unread_count!: i64"
                   FROM page
                   JOIN messages ON messages.message_id = page.message_id
                   ORDER BY page.received_at DESC, page.message_id DESC"#,
                mailbox_id,
                received_at,
                message_id,
                limit,
                hide_reminded
            )
            .fetch_all(reader)
            .await?
        }
        (
            ConversationWalk::OlderThan {
                received_at,
                message_id,
            },
            true,
        ) => {
            sqlx::query_as!(
                ConversationRow,
                r#"WITH page AS (
                       SELECT mc.latest_message_id AS message_id,
                              mc.latest_received_at AS received_at
                       FROM mailbox_conversations AS mc
                       WHERE mc.mailbox_id = ?1
                         AND mc.unread_count > 0
                         AND (mc.latest_received_at, mc.latest_message_id) < (?2, ?3)
                         AND (?5 = 0 OR NOT EXISTS (SELECT 1 FROM reminders
                                                    WHERE reminders.thread_id = mc.thread_id))
                       ORDER BY mc.latest_received_at DESC, mc.latest_message_id DESC
                       LIMIT ?4
                   )
                   SELECT messages.message_id AS "message_id!", messages.thread_id,
                          messages.received_at, messages.sender_name, messages.sender_address,
                          messages.subject, messages.snippet, messages.body_complete,
                          messages.unread,
                          (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                           WHERE membership.message_id = messages.message_id)
                              AS "mailbox_ids?: String",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id)
                              AS "message_count!: i64",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id AND sibling.unread)
                              AS "unread_count!: i64"
                   FROM page
                   JOIN messages ON messages.message_id = page.message_id
                   ORDER BY page.received_at DESC, page.message_id DESC"#,
                mailbox_id,
                received_at,
                message_id,
                limit,
                hide_reminded
            )
            .fetch_all(reader)
            .await?
        }
        (
            ConversationWalk::NewerThan {
                received_at,
                message_id,
            },
            false,
        ) => {
            sqlx::query_as!(
                ConversationRow,
                r#"WITH page AS (
                       SELECT mc.latest_message_id AS message_id,
                              mc.latest_received_at AS received_at
                       FROM mailbox_conversations AS mc
                       WHERE mc.mailbox_id = ?1
                         AND (mc.latest_received_at, mc.latest_message_id) > (?2, ?3)
                         AND (?5 = 0 OR NOT EXISTS (SELECT 1 FROM reminders
                                                    WHERE reminders.thread_id = mc.thread_id))
                       ORDER BY mc.latest_received_at ASC, mc.latest_message_id ASC
                       LIMIT ?4
                   )
                   SELECT messages.message_id AS "message_id!", messages.thread_id,
                          messages.received_at, messages.sender_name, messages.sender_address,
                          messages.subject, messages.snippet, messages.body_complete,
                          messages.unread,
                          (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                           WHERE membership.message_id = messages.message_id)
                              AS "mailbox_ids?: String",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id)
                              AS "message_count!: i64",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id AND sibling.unread)
                              AS "unread_count!: i64"
                   FROM page
                   JOIN messages ON messages.message_id = page.message_id
                   ORDER BY page.received_at ASC, page.message_id ASC"#,
                mailbox_id,
                received_at,
                message_id,
                limit,
                hide_reminded
            )
            .fetch_all(reader)
            .await?
        }
        (
            ConversationWalk::NewerThan {
                received_at,
                message_id,
            },
            true,
        ) => {
            sqlx::query_as!(
                ConversationRow,
                r#"WITH page AS (
                       SELECT mc.latest_message_id AS message_id,
                              mc.latest_received_at AS received_at
                       FROM mailbox_conversations AS mc
                       WHERE mc.mailbox_id = ?1
                         AND mc.unread_count > 0
                         AND (mc.latest_received_at, mc.latest_message_id) > (?2, ?3)
                         AND (?5 = 0 OR NOT EXISTS (SELECT 1 FROM reminders
                                                    WHERE reminders.thread_id = mc.thread_id))
                       ORDER BY mc.latest_received_at ASC, mc.latest_message_id ASC
                       LIMIT ?4
                   )
                   SELECT messages.message_id AS "message_id!", messages.thread_id,
                          messages.received_at, messages.sender_name, messages.sender_address,
                          messages.subject, messages.snippet, messages.body_complete,
                          messages.unread,
                          (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                           WHERE membership.message_id = messages.message_id)
                              AS "mailbox_ids?: String",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id)
                              AS "message_count!: i64",
                          (SELECT COUNT(*) FROM messages AS sibling
                           WHERE sibling.thread_id = messages.thread_id AND sibling.unread)
                              AS "unread_count!: i64"
                   FROM page
                   JOIN messages ON messages.message_id = page.message_id
                   ORDER BY page.received_at ASC, page.message_id ASC"#,
                mailbox_id,
                received_at,
                message_id,
                limit,
                hide_reminded
            )
            .fetch_all(reader)
            .await?
        }
    };
    Ok(rows)
}

async fn union_mailbox_rows(
    reader: &mut SqliteConnection,
    members: &[i64],
    walk: ConversationWalk,
    unread_only: bool,
    limit: i64,
    total: u32,
) -> Result<Vec<ConversationRow>, StoreError> {
    let members_json = ids_json(members);
    let ranked = if unread_only && total <= SPARSE_UNION_UNREAD_LIMIT {
        sparse_union_unread_messages(reader, &members_json, walk, limit).await?
    } else {
        // Every thread has a unique winning mailbox in `members` (maximizing
        // `(latest_received_at, latest_message_id, mailbox_id)`), so taking up to
        // `limit` winners from each member mailbox in index order is guaranteed to
        // contain the union's top `limit` without scanning whole mailboxes.
        let unread_flag = i64::from(unread_only);
        let mut candidates = Vec::new();
        for &mailbox_id in members {
            let chunk = match walk {
                ConversationWalk::OlderThan {
                    received_at,
                    message_id,
                } => {
                    sqlx::query_as!(
                        RankedMessage,
                        r#"SELECT mc.latest_received_at AS "received_at!",
                                  mc.latest_message_id AS "message_id!"
                           FROM mailbox_conversations AS mc
                           WHERE mc.mailbox_id = ?1
                             AND (mc.latest_received_at, mc.latest_message_id) < (?2, ?3)
                             AND NOT EXISTS (
                                 SELECT 1 FROM mailbox_conversations AS newer
                                 WHERE newer.mailbox_id IN (SELECT value FROM json_each(?5))
                                   AND newer.thread_id = mc.thread_id
                                   AND (newer.latest_received_at, newer.latest_message_id, newer.mailbox_id)
                                       > (mc.latest_received_at, mc.latest_message_id, mc.mailbox_id)
                             )
                             AND (?6 = 0 OR EXISTS (
                                 SELECT 1 FROM mailbox_conversations AS unread_mc
                                 WHERE unread_mc.mailbox_id IN (SELECT value FROM json_each(?5))
                                   AND unread_mc.thread_id = mc.thread_id
                                   AND unread_mc.unread_count > 0
                             ))
                           ORDER BY mc.latest_received_at DESC, mc.latest_message_id DESC
                           LIMIT ?4"#,
                        mailbox_id,
                        received_at,
                        message_id,
                        limit,
                        members_json,
                        unread_flag
                    )
                    .fetch_all(&mut *reader)
                    .await?
                }
                ConversationWalk::NewerThan {
                    received_at,
                    message_id,
                } => {
                    sqlx::query_as!(
                        RankedMessage,
                        r#"SELECT mc.latest_received_at AS "received_at!",
                                  mc.latest_message_id AS "message_id!"
                           FROM mailbox_conversations AS mc
                           WHERE mc.mailbox_id = ?1
                             AND (mc.latest_received_at, mc.latest_message_id) > (?2, ?3)
                             AND NOT EXISTS (
                                 SELECT 1 FROM mailbox_conversations AS newer
                                 WHERE newer.mailbox_id IN (SELECT value FROM json_each(?5))
                                   AND newer.thread_id = mc.thread_id
                                   AND (newer.latest_received_at, newer.latest_message_id, newer.mailbox_id)
                                       > (mc.latest_received_at, mc.latest_message_id, mc.mailbox_id)
                             )
                             AND (?6 = 0 OR EXISTS (
                                 SELECT 1 FROM mailbox_conversations AS unread_mc
                                 WHERE unread_mc.mailbox_id IN (SELECT value FROM json_each(?5))
                                   AND unread_mc.thread_id = mc.thread_id
                                   AND unread_mc.unread_count > 0
                             ))
                           ORDER BY mc.latest_received_at ASC, mc.latest_message_id ASC
                           LIMIT ?4"#,
                        mailbox_id,
                        received_at,
                        message_id,
                        limit,
                        members_json,
                        unread_flag
                    )
                    .fetch_all(&mut *reader)
                    .await?
                }
            };
            candidates.extend(chunk);
        }
        match walk {
            ConversationWalk::OlderThan { .. } => {
                candidates.sort_by_key(|row| std::cmp::Reverse((row.received_at, row.message_id)));
            }
            ConversationWalk::NewerThan { .. } => {
                candidates.sort_by_key(|row| (row.received_at, row.message_id));
            }
        }
        let max_rows = usize::try_from(limit).unwrap_or(usize::MAX);
        candidates.truncate(max_rows);
        candidates
    };
    hydrate_conversation_rows(reader, &ranked, walk).await
}

async fn sparse_union_unread_messages(
    reader: &mut SqliteConnection,
    members_json: &str,
    walk: ConversationWalk,
    limit: i64,
) -> Result<Vec<RankedMessage>, StoreError> {
    // Drive from the partial unread index, then look up each unread thread's newest
    // message across all `members` (even if that newest message itself is read).
    let rows = match walk {
        ConversationWalk::OlderThan {
            received_at,
            message_id,
        } => {
            sqlx::query_as!(
                RankedMessage,
                r#"WITH unread_threads AS (
                       SELECT DISTINCT thread_id
                       FROM mailbox_conversations
                       WHERE mailbox_id IN (SELECT value FROM json_each(?1))
                         AND unread_count > 0
                   ),
                   ranked AS (
                       SELECT mc.latest_received_at AS received_at,
                              mc.latest_message_id AS message_id,
                              ROW_NUMBER() OVER (
                                  PARTITION BY mc.thread_id
                                  ORDER BY mc.latest_received_at DESC,
                                           mc.latest_message_id DESC,
                                           mc.mailbox_id DESC
                              ) AS rn
                       FROM unread_threads AS u
                       JOIN mailbox_conversations AS mc
                         ON mc.thread_id = u.thread_id
                        AND mc.mailbox_id IN (SELECT value FROM json_each(?1))
                   )
                   SELECT received_at AS "received_at!", message_id AS "message_id!"
                   FROM ranked
                   WHERE rn = 1
                     AND (received_at, message_id) < (?2, ?3)
                   ORDER BY received_at DESC, message_id DESC
                   LIMIT ?4"#,
                members_json,
                received_at,
                message_id,
                limit
            )
            .fetch_all(reader)
            .await?
        }
        ConversationWalk::NewerThan {
            received_at,
            message_id,
        } => {
            sqlx::query_as!(
                RankedMessage,
                r#"WITH unread_threads AS (
                       SELECT DISTINCT thread_id
                       FROM mailbox_conversations
                       WHERE mailbox_id IN (SELECT value FROM json_each(?1))
                         AND unread_count > 0
                   ),
                   ranked AS (
                       SELECT mc.latest_received_at AS received_at,
                              mc.latest_message_id AS message_id,
                              ROW_NUMBER() OVER (
                                  PARTITION BY mc.thread_id
                                  ORDER BY mc.latest_received_at DESC,
                                           mc.latest_message_id DESC,
                                           mc.mailbox_id DESC
                              ) AS rn
                       FROM unread_threads AS u
                       JOIN mailbox_conversations AS mc
                         ON mc.thread_id = u.thread_id
                        AND mc.mailbox_id IN (SELECT value FROM json_each(?1))
                   )
                   SELECT received_at AS "received_at!", message_id AS "message_id!"
                   FROM ranked
                   WHERE rn = 1
                     AND (received_at, message_id) > (?2, ?3)
                   ORDER BY received_at ASC, message_id ASC
                   LIMIT ?4"#,
                members_json,
                received_at,
                message_id,
                limit
            )
            .fetch_all(reader)
            .await?
        }
    };
    Ok(rows)
}

struct CategoryBatchRow {
    thread_id: i64,
    cat_received_at: i64,
    cat_message_id: i64,
    cat_latest_unread_message_id: Option<i64>,
    cat_message_count: i64,
    cat_unread_count: i64,
    inbox_message_id: i64,
    inbox_latest_unread_message_id: Option<i64>,
    inbox_message_count: i64,
    inbox_unread_count: i64,
}

async fn category_batch_older(
    reader: &mut SqliteConnection,
    category_id: i64,
    inbox_id: i64,
    scan_ts: i64,
    scan_id: i64,
    unread_only: bool,
    batch_size: i64,
) -> Result<Vec<CategoryBatchRow>, StoreError> {
    if unread_only {
        Ok(sqlx::query_as!(
            CategoryBatchRow,
            r#"SELECT mc_c.thread_id AS "thread_id!",
                      mc_c.latest_received_at AS "cat_received_at!",
                      mc_c.latest_message_id AS "cat_message_id!",
                      mc_c.latest_unread_message_id AS "cat_latest_unread_message_id?",
                      mc_c.message_count AS "cat_message_count!",
                      mc_c.unread_count AS "cat_unread_count!",
                      mc_i.latest_message_id AS "inbox_message_id!",
                      mc_i.latest_unread_message_id AS "inbox_latest_unread_message_id?",
                      mc_i.message_count AS "inbox_message_count!",
                      mc_i.unread_count AS "inbox_unread_count!"
               FROM mailbox_conversations AS mc_c
               INDEXED BY mailbox_conversations_unread_by_arrival
               JOIN mailbox_conversations AS mc_i
                 ON mc_i.mailbox_id = ?2 AND mc_i.thread_id = mc_c.thread_id
               WHERE mc_c.mailbox_id = ?1
                 AND mc_c.unread_count > 0
                 AND mc_i.unread_count > 0
                 AND (mc_c.latest_received_at, mc_c.latest_message_id) < (?3, ?4)
                 AND NOT EXISTS (SELECT 1 FROM reminders
                                 WHERE reminders.thread_id = mc_c.thread_id)
               ORDER BY mc_c.latest_received_at DESC, mc_c.latest_message_id DESC
               LIMIT ?5"#,
            category_id,
            inbox_id,
            scan_ts,
            scan_id,
            batch_size
        )
        .fetch_all(reader)
        .await?)
    } else {
        Ok(sqlx::query_as!(
            CategoryBatchRow,
            r#"SELECT mc_c.thread_id AS "thread_id!",
                      mc_c.latest_received_at AS "cat_received_at!",
                      mc_c.latest_message_id AS "cat_message_id!",
                      mc_c.latest_unread_message_id AS "cat_latest_unread_message_id?",
                      mc_c.message_count AS "cat_message_count!",
                      mc_c.unread_count AS "cat_unread_count!",
                      mc_i.latest_message_id AS "inbox_message_id!",
                      mc_i.latest_unread_message_id AS "inbox_latest_unread_message_id?",
                      mc_i.message_count AS "inbox_message_count!",
                      mc_i.unread_count AS "inbox_unread_count!"
               FROM mailbox_conversations AS mc_c
               INDEXED BY mailbox_conversations_by_arrival
               JOIN mailbox_conversations AS mc_i
                 ON mc_i.mailbox_id = ?2 AND mc_i.thread_id = mc_c.thread_id
               WHERE mc_c.mailbox_id = ?1
                 AND (mc_c.latest_received_at, mc_c.latest_message_id) < (?3, ?4)
                 AND NOT EXISTS (SELECT 1 FROM reminders
                                 WHERE reminders.thread_id = mc_c.thread_id)
               ORDER BY mc_c.latest_received_at DESC, mc_c.latest_message_id DESC
               LIMIT ?5"#,
            category_id,
            inbox_id,
            scan_ts,
            scan_id,
            batch_size
        )
        .fetch_all(reader)
        .await?)
    }
}

/// Split threads whose newest category message sits at or newer than the page
/// cursor, so their true `category ∩ inbox` message could still land older than
/// the cursor.
async fn category_split_threads_at_or_above(
    reader: &mut SqliteConnection,
    category_id: i64,
    inbox_id: i64,
    cur_ts: i64,
    cur_id: i64,
    unread_only: bool,
) -> Result<Vec<i64>, StoreError> {
    let unread_flag = i64::from(unread_only);
    Ok(sqlx::query_scalar!(
        r#"SELECT mc_c.thread_id AS "thread_id!"
           FROM mailbox_conversations AS mc_c
           INDEXED BY mailbox_conversations_by_arrival
           JOIN mailbox_conversations AS mc_i
             ON mc_i.mailbox_id = ?2 AND mc_i.thread_id = mc_c.thread_id
           WHERE mc_c.mailbox_id = ?1
             AND (mc_c.latest_received_at, mc_c.latest_message_id) >= (?3, ?4)
             AND mc_c.latest_message_id != mc_i.latest_message_id
             AND (?5 = 0 OR (mc_c.unread_count > 0 AND mc_i.unread_count > 0))
             AND NOT EXISTS (SELECT 1 FROM reminders
                             WHERE reminders.thread_id = mc_c.thread_id)"#,
        category_id,
        inbox_id,
        cur_ts,
        cur_id,
        unread_flag
    )
    .fetch_all(reader)
    .await?)
}

async fn category_thread_has_unread(
    reader: &mut SqliteConnection,
    thread_id: i64,
    category_id: i64,
    inbox_id: i64,
) -> Result<bool, StoreError> {
    let found = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM messages AS u INDEXED BY messages_by_thread
               JOIN message_mailboxes AS mm_c
                 ON mm_c.message_id = u.message_id AND mm_c.mailbox_id = ?2
               JOIN message_mailboxes AS mm_i
                 ON mm_i.message_id = u.message_id AND mm_i.mailbox_id = ?3
               WHERE u.thread_id = ?1 AND u.unread
           ) AS "found!: i64""#,
        thread_id,
        category_id,
        inbox_id
    )
    .fetch_one(reader)
    .await?;
    Ok(found != 0)
}

async fn category_thread_latest(
    reader: &mut SqliteConnection,
    thread_id: i64,
    category_id: i64,
    inbox_id: i64,
    unread_only: bool,
) -> Result<Option<RankedMessage>, StoreError> {
    if unread_only && !category_thread_has_unread(reader, thread_id, category_id, inbox_id).await? {
        return Ok(None);
    }
    Ok(sqlx::query_as!(
        RankedMessage,
        r#"SELECT m.received_at AS "received_at!", m.message_id AS "message_id!"
           FROM messages AS m INDEXED BY messages_by_thread
           JOIN message_mailboxes AS mm_c
             ON mm_c.message_id = m.message_id AND mm_c.mailbox_id = ?2
           JOIN message_mailboxes AS mm_i
             ON mm_i.message_id = m.message_id AND mm_i.mailbox_id = ?3
           WHERE m.thread_id = ?1
           ORDER BY m.received_at DESC, m.message_id DESC
           LIMIT 1"#,
        thread_id,
        category_id,
        inbox_id
    )
    .fetch_optional(reader)
    .await?)
}

/// Walks `mailbox_conversations` in descending arrival order for a category,
/// stopping as soon as `limit` resolved conversations sit at or above the
/// remaining scan floor. Non-split threads never touch `messages` unless both
/// Inbox and category have mixed read/unread counts.
async fn category_ranked_older(
    reader: &mut SqliteConnection,
    category_id: i64,
    inbox_id: i64,
    cur_ts: i64,
    cur_id: i64,
    unread_only: bool,
    limit: i64,
) -> Result<Vec<RankedMessage>, StoreError> {
    let target = usize::try_from(limit).map_err(|_| StoreError::Corrupt)?;
    let mut candidates = Vec::with_capacity(target.saturating_mul(2));

    if cur_ts < i64::MAX || cur_id < i64::MAX {
        let split_above = category_split_threads_at_or_above(
            reader,
            category_id,
            inbox_id,
            cur_ts,
            cur_id,
            unread_only,
        )
        .await?;
        for thread_id in split_above {
            if let Some(found) =
                category_thread_latest(reader, thread_id, category_id, inbox_id, unread_only)
                    .await?
                && (found.received_at, found.message_id) < (cur_ts, cur_id)
            {
                candidates.push(found);
            }
        }
    }

    let (mut scan_ts, mut scan_id) = (cur_ts, cur_id);
    let mut batch_size = limit.saturating_mul(2).max(64);
    loop {
        let batch = category_batch_older(
            reader,
            category_id,
            inbox_id,
            scan_ts,
            scan_id,
            unread_only,
            batch_size,
        )
        .await?;
        let batch_limit = usize::try_from(batch_size).map_err(|_| StoreError::Corrupt)?;
        let exhausted = batch.len() < batch_limit;
        let Some(last) = batch.last() else {
            break;
        };
        let floor = (last.cat_received_at, last.cat_message_id);

        for row in batch {
            if row.cat_message_id == row.inbox_message_id {
                let qualifies = !unread_only
                    || (row.cat_latest_unread_message_id.is_some()
                        && row.cat_latest_unread_message_id == row.inbox_latest_unread_message_id)
                    || row.cat_unread_count == row.cat_message_count
                    || row.inbox_unread_count == row.inbox_message_count
                    || category_thread_has_unread(reader, row.thread_id, category_id, inbox_id)
                        .await?;
                if qualifies {
                    candidates.push(RankedMessage {
                        received_at: row.cat_received_at,
                        message_id: row.cat_message_id,
                    });
                }
            } else if let Some(found) =
                category_thread_latest(reader, row.thread_id, category_id, inbox_id, unread_only)
                    .await?
                && (found.received_at, found.message_id) < (cur_ts, cur_id)
            {
                candidates.push(found);
            }
        }

        candidates.sort_by_key(|row| std::cmp::Reverse((row.received_at, row.message_id)));
        let ready = candidates
            .iter()
            .take(target)
            .filter(|row| (row.received_at, row.message_id) >= floor)
            .count();
        if exhausted || ready >= target {
            break;
        }
        (scan_ts, scan_id) = floor;
        batch_size = batch_size.saturating_mul(2).min(1_024);
    }

    candidates.sort_by_key(|row| std::cmp::Reverse((row.received_at, row.message_id)));
    candidates.truncate(target);
    Ok(candidates)
}

async fn category_rows(
    reader: &mut SqliteConnection,
    category_id: i64,
    inbox_id: i64,
    walk: ConversationWalk,
    unread_only: bool,
    limit: i64,
) -> Result<Vec<ConversationRow>, StoreError> {
    let ranked = match walk {
        ConversationWalk::OlderThan {
            received_at,
            message_id,
        } => {
            category_ranked_older(
                reader,
                category_id,
                inbox_id,
                received_at,
                message_id,
                unread_only,
                limit,
            )
            .await?
        }
        ConversationWalk::NewerThan {
            received_at,
            message_id,
        } => {
            let unread_flag = i64::from(unread_only);
            sqlx::query_as!(
                RankedMessage,
                r#"WITH matched AS (
                       SELECT CASE
                                  WHEN mc_c.latest_message_id = mc_i.latest_message_id
                                  THEN mc_c.latest_received_at
                                  ELSE (
                                      SELECT m.received_at
                                      FROM messages AS m INDEXED BY messages_by_thread
                                      JOIN message_mailboxes AS mm_c
                                        ON mm_c.message_id = m.message_id AND mm_c.mailbox_id = ?1
                                      JOIN message_mailboxes AS mm_i
                                        ON mm_i.message_id = m.message_id AND mm_i.mailbox_id = ?2
                                      WHERE m.thread_id = mc_c.thread_id
                                      ORDER BY m.received_at DESC, m.message_id DESC
                                      LIMIT 1
                                  )
                              END AS received_at,
                              CASE
                                  WHEN mc_c.latest_message_id = mc_i.latest_message_id
                                  THEN mc_c.latest_message_id
                                  ELSE (
                                      SELECT m.message_id
                                      FROM messages AS m INDEXED BY messages_by_thread
                                      JOIN message_mailboxes AS mm_c
                                        ON mm_c.message_id = m.message_id AND mm_c.mailbox_id = ?1
                                      JOIN message_mailboxes AS mm_i
                                        ON mm_i.message_id = m.message_id AND mm_i.mailbox_id = ?2
                                      WHERE m.thread_id = mc_c.thread_id
                                      ORDER BY m.received_at DESC, m.message_id DESC
                                      LIMIT 1
                                  )
                              END AS message_id
                       FROM mailbox_conversations AS mc_c
                       JOIN mailbox_conversations AS mc_i
                         ON mc_i.mailbox_id = ?2 AND mc_i.thread_id = mc_c.thread_id
                       WHERE mc_c.mailbox_id = ?1
                         AND (mc_c.latest_received_at, mc_c.latest_message_id) > (?3, ?4)
                         AND (mc_i.latest_received_at, mc_i.latest_message_id) > (?3, ?4)
                         AND NOT EXISTS (SELECT 1 FROM reminders
                                         WHERE reminders.thread_id = mc_c.thread_id)
                         AND (
                             ?6 = 0
                             OR (
                                 mc_c.unread_count > 0
                                 AND mc_i.unread_count > 0
                                 AND (
                                     mc_c.latest_unread_message_id = mc_i.latest_unread_message_id
                                     OR (mc_c.latest_message_id = mc_i.latest_message_id
                                         AND (mc_c.unread_count = mc_c.message_count
                                              OR mc_i.unread_count = mc_i.message_count))
                                     OR EXISTS (
                                         SELECT 1 FROM messages AS u INDEXED BY messages_by_thread
                                         JOIN message_mailboxes AS mm_c
                                           ON mm_c.message_id = u.message_id AND mm_c.mailbox_id = ?1
                                         JOIN message_mailboxes AS mm_i
                                           ON mm_i.message_id = u.message_id AND mm_i.mailbox_id = ?2
                                         WHERE u.thread_id = mc_c.thread_id AND u.unread
                                     )
                                 )
                             )
                         )
                   )
                   SELECT received_at AS "received_at!", message_id AS "message_id!"
                   FROM matched
                   WHERE message_id IS NOT NULL
                     AND (received_at, message_id) > (?3, ?4)
                   ORDER BY received_at ASC, message_id ASC
                   LIMIT ?5"#,
                category_id,
                inbox_id,
                received_at,
                message_id,
                limit,
                unread_flag
            )
            .fetch_all(&mut *reader)
            .await?
        }
    };
    hydrate_conversation_rows(reader, &ranked, walk).await
}

async fn hydrate_conversation_rows(
    reader: &mut SqliteConnection,
    ranked: &[RankedMessage],
    walk: ConversationWalk,
) -> Result<Vec<ConversationRow>, StoreError> {
    if ranked.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<i64> = ranked.iter().map(|row| row.message_id).collect();
    let ids_json = ids_json(&ids);
    let mut rows = sqlx::query_as!(
        ConversationRow,
        r#"SELECT messages.message_id AS "message_id!", messages.thread_id, messages.received_at,
                  messages.sender_name, messages.sender_address, messages.subject, messages.snippet,
                  messages.body_complete, messages.unread,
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
           WHERE messages.message_id IN (SELECT value FROM json_each(?))"#,
        ids_json
    )
    .fetch_all(reader)
    .await?;
    match walk {
        ConversationWalk::OlderThan { .. } => {
            rows.sort_by_key(|row| std::cmp::Reverse((row.received_at, row.message_id)));
        }
        ConversationWalk::NewerThan { .. } => {
            rows.sort_by_key(|row| (row.received_at, row.message_id));
        }
    }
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
