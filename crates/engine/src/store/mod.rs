//! One account's mail database: its mailboxes, threads and messages, where those
//! messages live on the server, and the changes awaiting synchronization.
//!
//! Callers see typed reads and writes. SQLx types, SQL, migrations and connection
//! handling stay inside this module.
pub mod database;

use std::collections::BTreeSet;
use std::path::Path;

use sqlx::{Connection, SqliteConnection, SqlitePool, Transaction};
use tokio::sync::{Mutex, MutexGuard};

use crate::organize::{Delta, MembershipModel, Organizable, RoleMailboxes, plan};
use crate::{
    AccountId, Change, Error, Mailbox, MailboxId, Message, MessageId, MessageState, NewMailbox,
    NewMessage, Page, PageCursor, PagePosition, PageRequest, Role, SyncCoverage, ThreadId,
};

const DATABASE_FILE: &str = "mail.sqlite";
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

/// Storage failures inside the engine. Callers outside the store only learn that
/// the local mailbox is unavailable, so no stored value or SQL text escapes.
#[derive(Debug)]
pub(crate) enum StoreError {
    Unavailable,
    /// The database holds a value this version does not understand.
    Corrupt,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "local mail storage is unavailable",
            Self::Corrupt => "local mail storage holds an unrecognized value",
        })
    }
}

impl std::error::Error for StoreError {}

impl From<sqlx::Error> for StoreError {
    fn from(_: sqlx::Error) -> Self {
        Self::Unavailable
    }
}

impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::SourceUnavailable
    }
}

pub(crate) struct AccountStore {
    /// `None` once the store is closed, so a write racing a removal fails instead
    /// of recreating files in a deleted directory.
    writer: Mutex<Option<SqliteConnection>>,
    pub(crate) synchronization: Mutex<()>,
    change_notifier: std::sync::Mutex<Option<std::sync::Arc<dyn Fn() + Send + Sync>>>,
    readers: SqlitePool,
}

struct MessageRow {
    message_id: i64,
    thread_id: i64,
    received_at: i64,
    sender: String,
    subject: String,
    body: String,
    body_complete: i64,
    unread: i64,
    /// Comma-separated mailbox IDs, or `None` when the message is in none.
    mailbox_ids: Option<String>,
}

struct MailboxRow {
    mailbox_id: i64,
    name: String,
    role: Option<String>,
}

struct RoleRow {
    mailbox_id: i64,
    role: Option<String>,
}

fn id_from_column(column: i64) -> Result<u32, StoreError> {
    u32::try_from(column).map_err(|_| StoreError::Corrupt)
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

fn message_from_row(row: MessageRow, roles: &RoleMailboxes) -> Result<Message, StoreError> {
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
            folder: roles.folder_of(&mailboxes),
            unread: row.unread != 0,
        },
        mailboxes: mailboxes.into_iter().collect(),
    })
}

fn role_mailboxes_from_rows(rows: Vec<RoleRow>) -> Result<RoleMailboxes, StoreError> {
    let mut roles = RoleMailboxes::default();
    for row in rows {
        let id = MailboxId(id_from_column(row.mailbox_id)?);
        match row.role.as_deref().and_then(Role::from_column) {
            Some(Role::Inbox) => roles.inbox = Some(id),
            Some(Role::Archive) => roles.archive = Some(id),
            Some(Role::Trash) => roles.trash = Some(id),
            _ => {}
        }
    }
    Ok(roles)
}

/// The open writer, or `Unavailable` once the store has been closed.
fn open_writer<'guard>(
    guard: &'guard mut MutexGuard<'_, Option<SqliteConnection>>,
) -> Result<&'guard mut SqliteConnection, StoreError> {
    guard.as_mut().ok_or(StoreError::Unavailable)
}

type WriteTransaction<'connection> = Transaction<'connection, sqlx::Sqlite>;

async fn role_mailboxes(connection: &mut SqliteConnection) -> Result<RoleMailboxes, StoreError> {
    let rows = sqlx::query_as!(
        RoleRow,
        "SELECT mailbox_id, role FROM mailboxes WHERE role IS NOT NULL"
    )
    .fetch_all(connection)
    .await?;
    role_mailboxes_from_rows(rows)
}

async fn mailbox_exists(
    transaction: &mut WriteTransaction<'_>,
    mailbox: MailboxId,
) -> Result<bool, StoreError> {
    let mailbox_id = i64::from(mailbox.0);
    let found = sqlx::query_scalar!(
        "SELECT mailbox_id FROM mailboxes WHERE mailbox_id = ?",
        mailbox_id
    )
    .fetch_optional(&mut **transaction)
    .await?;
    Ok(found.is_some())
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

async fn membership_of(
    transaction: &mut WriteTransaction<'_>,
    message_id: i64,
) -> Result<BTreeSet<MailboxId>, StoreError> {
    let rows = sqlx::query_scalar!(
        "SELECT mailbox_id FROM message_mailboxes WHERE message_id = ?",
        message_id
    )
    .fetch_all(&mut **transaction)
    .await?;
    rows.into_iter()
        .map(|id| id_from_column(id).map(MailboxId))
        .collect()
}

/// Applies `deltas` to the message and records them as one pending operation.
async fn apply_deltas(
    transaction: &mut WriteTransaction<'_>,
    message_id: i64,
    deltas: &[Delta],
) -> Result<(), StoreError> {
    let operation_id = sqlx::query_scalar!(
        r#"INSERT INTO pending_operations (message_id) VALUES (?)
           RETURNING operation_id AS "operation_id!""#,
        message_id
    )
    .fetch_one(&mut **transaction)
    .await?;

    for delta in deltas {
        match *delta {
            Delta::AddMailbox(mailbox) => {
                let mailbox_id = i64::from(mailbox.0);
                sqlx::query!(
                    "INSERT INTO message_mailboxes (message_id, mailbox_id) VALUES (?, ?)",
                    message_id,
                    mailbox_id
                )
                .execute(&mut **transaction)
                .await?;
                sqlx::query!(
                    "INSERT INTO pending_deltas (operation_id, kind, mailbox_id)
                     VALUES (?, 'add_mailbox', ?)",
                    operation_id,
                    mailbox_id
                )
                .execute(&mut **transaction)
                .await?;
            }
            Delta::RemoveMailbox(mailbox) => {
                let mailbox_id = i64::from(mailbox.0);
                sqlx::query!(
                    "DELETE FROM message_mailboxes WHERE message_id = ? AND mailbox_id = ?",
                    message_id,
                    mailbox_id
                )
                .execute(&mut **transaction)
                .await?;
                sqlx::query!(
                    "INSERT INTO pending_deltas (operation_id, kind, mailbox_id)
                     VALUES (?, 'remove_mailbox', ?)",
                    operation_id,
                    mailbox_id
                )
                .execute(&mut **transaction)
                .await?;
            }
            Delta::SetUnread(unread) => {
                let unread = i64::from(unread);
                sqlx::query!(
                    "UPDATE messages SET unread = ? WHERE message_id = ?",
                    unread,
                    message_id
                )
                .execute(&mut **transaction)
                .await?;
                sqlx::query!(
                    "INSERT INTO pending_deltas (operation_id, kind, unread)
                     VALUES (?, 'set_unread', ?)",
                    operation_id,
                    unread
                )
                .execute(&mut **transaction)
                .await?;
            }
        }
    }
    Ok(())
}

impl AccountStore {
    /// Opens the account's database in `directory`, creating it as needed.
    pub(crate) async fn open(directory: &Path) -> Result<Self, StoreError> {
        let database = database::open(directory, DATABASE_FILE, &MIGRATOR)
            .await
            .map_err(|_| StoreError::Unavailable)?;
        Ok(Self {
            writer: Mutex::new(Some(database.writer.into_inner())),
            synchronization: Mutex::new(()),
            change_notifier: std::sync::Mutex::new(None),
            readers: database.readers,
        })
    }

    pub(crate) fn set_change_notifier(&self, notifier: std::sync::Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut slot) = self.change_notifier.lock() {
            *slot = Some(notifier);
        }
    }

    fn notify_change(&self) {
        let notifier = self
            .change_notifier
            .lock()
            .ok()
            .and_then(|slot| slot.clone());
        if let Some(notifier) = notifier {
            notifier();
        }
    }

    /// Closes every connection so the database files can be deleted. Later reads
    /// and writes fail with `Unavailable`.
    pub(crate) async fn close(&self) {
        let writer = self.writer.lock().await.take();
        if let Some(writer) = writer {
            // A failed close still drops the connection, releasing the file.
            let _ = writer.close().await;
        }
        self.readers.close().await;
    }

    pub(crate) async fn mailboxes(&self) -> Result<Vec<Mailbox>, StoreError> {
        let rows = sqlx::query_as!(
            MailboxRow,
            "SELECT mailbox_id, name, role FROM mailboxes ORDER BY mailbox_id"
        )
        .fetch_all(&self.readers)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(Mailbox {
                    id: MailboxId(id_from_column(row.mailbox_id)?),
                    name: row.name,
                    role: row.role.as_deref().and_then(Role::from_column),
                })
            })
            .collect()
    }

    /// Stores mailboxes in one transaction, returning their IDs in input order.
    /// A stored mailbox with the same provider reference, else (for one without a
    /// reference) the same role, is updated instead of duplicated.
    pub(crate) async fn add_mailboxes(
        &self,
        mailboxes: &[NewMailbox],
    ) -> Result<Vec<MailboxId>, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let mut ids = Vec::with_capacity(mailboxes.len());
        for mailbox in mailboxes {
            let role = mailbox.role.map(Role::as_column);
            let existing = sqlx::query_scalar!(
                "SELECT mailbox_id FROM mailboxes
                 WHERE provider_ref = ?1 OR (?1 IS NULL AND role = ?2)",
                mailbox.provider_ref,
                role
            )
            .fetch_optional(&mut *transaction)
            .await?;
            let id = match existing {
                Some(id) => {
                    sqlx::query!(
                        "UPDATE mailboxes SET name = ?, role = ? WHERE mailbox_id = ?",
                        mailbox.name,
                        role,
                        id
                    )
                    .execute(&mut *transaction)
                    .await?;
                    id
                }
                None => {
                    sqlx::query_scalar!(
                        r#"INSERT INTO mailboxes (name, role, provider_ref) VALUES (?, ?, ?)
                           RETURNING mailbox_id AS "mailbox_id!""#,
                        mailbox.name,
                        role,
                        mailbox.provider_ref
                    )
                    .fetch_one(&mut *transaction)
                    .await?
                }
            };
            ids.push(MailboxId(id_from_column(id)?));
        }
        transaction.commit().await?;
        Ok(ids)
    }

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
            let id = add_message(&mut transaction, message).await?;
            ids.push(MessageId(id_from_column(id)?));
        }
        transaction.commit().await?;
        if !messages.is_empty() {
            self.notify_change();
        }
        Ok(ids)
    }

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

    /// Applies `change` and queues its deltas for synchronization in one
    /// transaction. Returns the state from before, or `None` when the change would
    /// not alter anything and nothing was written.
    pub(crate) async fn record(
        &self,
        id: MessageId,
        change: &Change,
        model: MembershipModel,
    ) -> Result<Option<Organizable>, Error> {
        let message_id = i64::from(id.0);
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let unread = sqlx::query_scalar!(
            "SELECT unread FROM messages WHERE message_id = ?",
            message_id
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(unread) = unread else {
            return Err(Error::MessageNotFound);
        };
        if let Change::RestoreMailboxes(mailboxes) = change {
            for &mailbox in mailboxes {
                if !mailbox_exists(&mut transaction, mailbox).await? {
                    return Err(Error::MailboxNotFound);
                }
            }
        }

        let before = Organizable {
            membership: membership_of(&mut transaction, message_id).await?,
            unread: unread != 0,
        };
        let roles = role_mailboxes(&mut transaction).await?;
        let (_after, deltas) = plan(change, &before, &roles, model)?;
        if deltas.is_empty() {
            // Dropping the transaction rolls it back; nothing was written.
            return Ok(None);
        }
        apply_deltas(&mut transaction, message_id, &deltas).await?;
        transaction.commit().await?;
        Ok(Some(before))
    }

    /// How many recorded operations the provider has not confirmed yet.
    pub(crate) async fn pending_operation_count(&self) -> Result<u32, StoreError> {
        let count =
            sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!: i64" FROM pending_operations"#)
                .fetch_one(&self.readers)
                .await?;
        u32::try_from(count).map_err(|_| StoreError::Corrupt)
    }
}

/// Where synchronization of one scope stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SyncState {
    pub cursor: Option<String>,
    pub backfill_page: Option<String>,
    pub backfill_complete: bool,
    pub recent_since: Option<i64>,
    pub recent_page: Option<String>,
    pub recent_complete: bool,
}

struct SyncStateRow {
    cursor: Option<String>,
    backfill_page: Option<String>,
    backfill_complete: i64,
    recent_since: Option<i64>,
    recent_page: Option<String>,
    recent_complete: i64,
}

struct DeltaRow {
    kind: String,
    mailbox_id: Option<i64>,
    unread: Option<i64>,
}

fn delta_from_row(row: DeltaRow) -> Result<Delta, StoreError> {
    let mailbox = || {
        row.mailbox_id
            .ok_or(StoreError::Corrupt)
            .and_then(id_from_column)
            .map(MailboxId)
    };
    match row.kind.as_str() {
        "add_mailbox" => Ok(Delta::AddMailbox(mailbox()?)),
        "remove_mailbox" => Ok(Delta::RemoveMailbox(mailbox()?)),
        "set_unread" => Ok(Delta::SetUnread(
            row.unread.ok_or(StoreError::Corrupt)? != 0,
        )),
        _ => Err(StoreError::Corrupt),
    }
}

impl AccountStore {
    pub(crate) async fn sync_state(&self, scope: &str) -> Result<SyncState, StoreError> {
        let row = sqlx::query_as!(
            SyncStateRow,
            "SELECT cursor, backfill_page, backfill_complete, recent_since, recent_page, recent_complete FROM sync_scopes WHERE scope = ?",
            scope
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(row.map_or_else(SyncState::default, |row| SyncState {
            cursor: row.cursor,
            backfill_page: row.backfill_page,
            backfill_complete: row.backfill_complete != 0,
            recent_since: row.recent_since,
            recent_page: row.recent_page,
            recent_complete: row.recent_complete != 0,
        }))
    }

    pub(crate) async fn save_sync_state(
        &self,
        scope: &str,
        state: &SyncState,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let backfill_complete = i64::from(state.backfill_complete);
        let recent_complete = i64::from(state.recent_complete);
        let saved = sqlx::query!(
            "INSERT INTO sync_scopes (scope, cursor, backfill_page, backfill_complete, recent_since, recent_page, recent_complete)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (scope) DO UPDATE SET
                 cursor = ?2, backfill_page = ?3, backfill_complete = ?4,
                 recent_since = ?5, recent_page = ?6, recent_complete = ?7
             WHERE sync_scopes.cursor IS NOT ?2 OR sync_scopes.backfill_page IS NOT ?3
                OR sync_scopes.backfill_complete <> ?4 OR sync_scopes.recent_since IS NOT ?5
                OR sync_scopes.recent_page IS NOT ?6 OR sync_scopes.recent_complete <> ?7",
            scope, state.cursor, state.backfill_page, backfill_complete,
            state.recent_since, state.recent_page, recent_complete
        )
        .execute(writer)
        .await?;
        if saved.rows_affected() > 0 {
            self.notify_change();
        }
        Ok(())
    }

    pub(crate) async fn sync_coverage(&self) -> Result<SyncCoverage, StoreError> {
        let (started, recent_pending, history_pending): (bool, bool, bool) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM sync_scopes),
                    EXISTS(SELECT 1 FROM sync_scopes WHERE recent_complete = 0),
                    EXISTS(SELECT 1 FROM sync_scopes WHERE backfill_complete = 0)
                      OR EXISTS(SELECT 1 FROM messages JOIN message_locations USING (message_id)
                                WHERE body_complete = 0 AND remote_missing = 0)",
        )
        .fetch_one(&self.readers)
        .await?;
        Ok(if !started {
            SyncCoverage::NotStarted
        } else if recent_pending {
            SyncCoverage::RecentHeaders
        } else if history_pending {
            SyncCoverage::History
        } else {
            SyncCoverage::Complete
        })
    }

    /// Inserts a header-only message atomically with its incomplete marker.
    pub(crate) async fn add_header(&self, message: &NewMessage) -> Result<(), Error> {
        let location = message.location.as_ref().ok_or(Error::SourceUnavailable)?;
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let existing: Option<i64> = sqlx::query_scalar(
            "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
        )
        .bind(&location.scope)
        .bind(&location.reference)
        .fetch_optional(&mut *transaction)
        .await?;
        if existing.is_none() {
            let id = add_message(&mut transaction, message).await?;
            sqlx::query("UPDATE messages SET body_complete = 0 WHERE message_id = ?")
                .bind(id)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        if existing.is_none() {
            self.notify_change();
        }
        Ok(())
    }

    pub(crate) async fn pending_bodies(
        &self,
        scope: &str,
        limit: u32,
    ) -> Result<Vec<String>, StoreError> {
        Ok(sqlx::query_scalar::<_, String>(
            "SELECT location.reference FROM message_locations AS location JOIN messages USING (message_id) WHERE location.scope = ? AND location.remote_missing = 0 AND messages.body_complete = 0 ORDER BY messages.received_at DESC, messages.message_id DESC LIMIT ?",
        ).bind(scope).bind(i64::from(limit)).fetch_all(&self.readers).await?)
    }

    pub(crate) async fn complete_body(
        &self,
        scope: &str,
        reference: &str,
        parsed: &crate::mime::ParsedMessage,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        sqlx::query("UPDATE messages SET sender = ?, subject = ?, body = ?, rfc_message_id = ?, body_complete = 1 WHERE message_id = (SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?)")
            .bind(&parsed.sender).bind(&parsed.subject).bind(&parsed.body).bind(&parsed.message_id)
            .bind(scope).bind(reference).execute(writer).await?;
        self.notify_change();
        Ok(())
    }

    /// Which of `references` in `scope` are already stored.
    pub(crate) async fn known_references(
        &self,
        scope: &str,
        references: &[String],
    ) -> Result<BTreeSet<String>, StoreError> {
        let mut known = BTreeSet::new();
        let mut reader = self.readers.acquire().await?;
        for reference in references {
            let found = sqlx::query_scalar!(
                "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
                scope,
                reference
            )
            .fetch_optional(&mut *reader)
            .await?;
            if found.is_some() {
                known.insert(reference.clone());
            }
        }
        Ok(known)
    }

    /// A bounded page of copies, used to reconcile an expired cursor.
    pub(crate) async fn scope_references_after(
        &self,
        scope: &str,
        after: Option<&str>,
    ) -> Result<Vec<String>, StoreError> {
        Ok(sqlx::query_scalar::<_, String>(
            "SELECT reference FROM message_locations WHERE scope = ? AND (? IS NULL OR reference > ?) ORDER BY reference LIMIT 100",
        )
        .bind(scope)
        .bind(after)
        .bind(after)
        .fetch_all(&self.readers)
        .await?)
    }

    /// Mailbox IDs by provider reference.
    pub(crate) async fn mailbox_references(
        &self,
    ) -> Result<std::collections::BTreeMap<String, MailboxId>, StoreError> {
        let rows = sqlx::query!(
            r#"SELECT mailbox_id, provider_ref AS "provider_ref!" FROM mailboxes
               WHERE provider_ref IS NOT NULL"#
        )
        .fetch_all(&self.readers)
        .await?;
        rows.into_iter()
            .map(|row| Ok((row.provider_ref, MailboxId(id_from_column(row.mailbox_id)?))))
            .collect()
    }

    /// Sets a stored message's mailboxes and read state to what the provider
    /// reports, then replays the message's pending local changes on top, so a
    /// change the provider has not seen yet is never visibly undone. Returns
    /// `false` when no message has that location.
    pub(crate) async fn apply_remote_state(
        &self,
        scope: &str,
        reference: &str,
        mailboxes: &BTreeSet<MailboxId>,
        unread: bool,
    ) -> Result<bool, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let message_id = sqlx::query_scalar!(
            "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
            scope,
            reference
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(message_id) = message_id else {
            return Ok(false);
        };

        let pending = sqlx::query_as!(
            DeltaRow,
            "SELECT kind, mailbox_id, unread FROM pending_deltas
             JOIN pending_operations USING (operation_id)
             WHERE pending_operations.message_id = ?
             ORDER BY delta_id",
            message_id
        )
        .fetch_all(&mut *transaction)
        .await?;
        let mut membership = mailboxes.clone();
        let mut unread = unread;
        for row in pending {
            match delta_from_row(row)? {
                Delta::AddMailbox(mailbox) => {
                    membership.insert(mailbox);
                }
                Delta::RemoveMailbox(mailbox) => {
                    membership.remove(&mailbox);
                }
                Delta::SetUnread(value) => unread = value,
            }
        }

        let restored = sqlx::query(
            "UPDATE message_locations SET remote_missing = 0 WHERE scope = ? AND reference = ? AND remote_missing = 1",
        )
        .bind(scope)
        .bind(reference)
        .execute(&mut *transaction)
        .await?;
        let saved_unread: i64 =
            sqlx::query_scalar("SELECT unread FROM messages WHERE message_id = ?")
                .bind(message_id)
                .fetch_one(&mut *transaction)
                .await?;
        if membership_of(&mut transaction, message_id).await? == membership
            && saved_unread == i64::from(unread)
        {
            transaction.commit().await?;
            if restored.rows_affected() > 0 {
                self.notify_change();
            }
            return Ok(true);
        }

        sqlx::query!(
            "DELETE FROM message_mailboxes WHERE message_id = ?",
            message_id
        )
        .execute(&mut *transaction)
        .await?;
        for mailbox in membership {
            let mailbox_id = i64::from(mailbox.0);
            sqlx::query!(
                "INSERT INTO message_mailboxes (message_id, mailbox_id) VALUES (?, ?)",
                message_id,
                mailbox_id
            )
            .execute(&mut *transaction)
            .await?;
        }
        let unread = i64::from(unread);
        sqlx::query!(
            "UPDATE messages SET unread = ? WHERE message_id = ?",
            unread,
            message_id
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        self.notify_change();
        Ok(true)
    }

    /// Forgets one server copy. A message with no remaining copy is deleted only
    /// when it has no pending local work. Otherwise keep the old reference for
    /// the outbox and mark it unavailable for body downloads.
    pub(crate) async fn remove_location(
        &self,
        scope: &str,
        reference: &str,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let message_id = sqlx::query_scalar!(
            "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
            scope,
            reference
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(message_id) = message_id else {
            return Ok(());
        };
        let remaining = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "count!: i64" FROM message_locations WHERE message_id = ?"#,
            message_id
        )
        .fetch_one(&mut *transaction)
        .await?;
        if remaining == 1 {
            // Pending user actions must survive even if the server copy vanished.
            // Keep its location until an outbox can report the obsolete operation.
            let pending: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM pending_operations WHERE message_id = ?")
                    .bind(message_id)
                    .fetch_one(&mut *transaction)
                    .await?;
            if pending > 0 {
                let marked = sqlx::query(
                    "UPDATE message_locations SET remote_missing = 1 WHERE scope = ? AND reference = ? AND remote_missing = 0",
                )
                .bind(scope)
                .bind(reference)
                .execute(&mut *transaction)
                .await?;
                transaction.commit().await?;
                if marked.rows_affected() > 0 {
                    self.notify_change();
                }
                return Ok(());
            }
        }
        sqlx::query("DELETE FROM message_locations WHERE scope = ? AND reference = ?")
            .bind(scope)
            .bind(reference)
            .execute(&mut *transaction)
            .await?;
        if remaining == 1 {
            // Children before parents, so no foreign key is ever violated.
            sqlx::query!(
                "DELETE FROM pending_deltas WHERE operation_id IN
                     (SELECT operation_id FROM pending_operations WHERE message_id = ?)",
                message_id
            )
            .execute(&mut *transaction)
            .await?;
            sqlx::query!(
                "DELETE FROM pending_operations WHERE message_id = ?",
                message_id
            )
            .execute(&mut *transaction)
            .await?;
            sqlx::query!(
                "DELETE FROM message_mailboxes WHERE message_id = ?",
                message_id
            )
            .execute(&mut *transaction)
            .await?;
            sqlx::query!("DELETE FROM messages WHERE message_id = ?", message_id)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        self.notify_change();
        Ok(())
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
                       JOIN message_mailboxes ON message_mailboxes.message_id = messages.message_id
                       WHERE message_mailboxes.mailbox_id = ?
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
                       JOIN message_mailboxes ON message_mailboxes.message_id = messages.message_id
                       WHERE message_mailboxes.mailbox_id = ?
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
                   JOIN message_mailboxes ON message_mailboxes.message_id = messages.message_id
                   WHERE message_mailboxes.mailbox_id = ?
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
                   JOIN message_mailboxes ON message_mailboxes.message_id = messages.message_id
                   WHERE message_mailboxes.mailbox_id = ?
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

/// Stores one message unless its location is already known, returning its ID.
async fn add_message(
    transaction: &mut WriteTransaction<'_>,
    message: &NewMessage,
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
    let message_id = sqlx::query_scalar!(
        r#"INSERT INTO messages
               (thread_id, received_at, sender, subject, body, unread, rfc_message_id)
           VALUES (?, ?, ?, ?, ?, ?, ?)
           RETURNING message_id AS "message_id!""#,
        thread_id,
        message.received_at,
        message.sender,
        message.subject,
        message.body,
        unread,
        message.rfc_message_id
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

#[cfg(test)]
mod tests;
