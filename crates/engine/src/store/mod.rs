//! One account's mail database: its messages, their local state and the changes
//! awaiting synchronization.
//!
//! Callers see typed reads and writes. SQLx types, SQL, migrations and connection
//! handling stay inside this module.
pub mod database;

use std::path::Path;

use sqlx::{Connection, SqliteConnection, SqlitePool};
use tokio::sync::{Mutex, MutexGuard};

use crate::{Change, Folder, Message, MessageId, MessageState, Page, PageRequest};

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

pub(crate) struct AccountStore {
    /// `None` once the store is closed, so a write racing a removal fails instead
    /// of recreating files in a deleted directory.
    writer: Mutex<Option<SqliteConnection>>,
    readers: SqlitePool,
}

struct MessageRow {
    message_id: i64,
    sender: String,
    subject: String,
    body: String,
    folder: String,
    unread: i64,
}

struct StateRow {
    folder: String,
    unread: i64,
}

// These strings are the stored format; changing one needs a migration.
fn folder_to_column(folder: Folder) -> &'static str {
    match folder {
        Folder::Inbox => "inbox",
        Folder::Archive => "archive",
        Folder::Trash => "trash",
    }
}

fn folder_from_column(column: &str) -> Result<Folder, StoreError> {
    match column {
        "inbox" => Ok(Folder::Inbox),
        "archive" => Ok(Folder::Archive),
        "trash" => Ok(Folder::Trash),
        _ => Err(StoreError::Corrupt),
    }
}

fn state_from_columns(folder: &str, unread: i64) -> Result<MessageState, StoreError> {
    Ok(MessageState {
        folder: folder_from_column(folder)?,
        unread: unread != 0,
    })
}

fn message_from_row(row: MessageRow) -> Result<Message, StoreError> {
    let id = u32::try_from(row.message_id).map_err(|_| StoreError::Corrupt)?;
    Ok(Message {
        id: MessageId(id),
        state: state_from_columns(&row.folder, row.unread)?,
        sender: row.sender,
        subject: row.subject,
        body: row.body,
    })
}

/// The open writer, or `Unavailable` once the store has been closed.
fn open_writer<'guard>(
    guard: &'guard mut MutexGuard<'_, Option<SqliteConnection>>,
) -> Result<&'guard mut SqliteConnection, StoreError> {
    guard.as_mut().ok_or(StoreError::Unavailable)
}

impl AccountStore {
    /// Opens the account's database in `directory`, creating it as needed.
    pub(crate) async fn open(directory: &Path) -> Result<Self, StoreError> {
        let database = database::open(directory, DATABASE_FILE, &MIGRATOR)
            .await
            .map_err(|_| StoreError::Unavailable)?;
        Ok(Self {
            writer: Mutex::new(Some(database.writer.into_inner())),
            readers: database.readers,
        })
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

    /// Stores messages that are not known yet. Known messages keep their content
    /// and state, so storing the same message again is harmless.
    pub(crate) async fn add_messages(&self, messages: &[Message]) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        for message in messages {
            let message_id = i64::from(message.id.0);
            let folder = folder_to_column(message.state.folder);
            let unread = i64::from(message.state.unread);
            sqlx::query!(
                "INSERT INTO messages (message_id, sender, subject, body, folder, unread)
                 VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (message_id) DO NOTHING",
                message_id,
                message.sender,
                message.subject,
                message.body,
                folder,
                unread
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) async fn inbox_page(&self, request: PageRequest) -> Result<Page, StoreError> {
        let limit = i64::from(request.limit());
        let offset = i64::from(request.offset());
        // One read transaction, so the page and the total come from the same snapshot.
        let mut reader = self.readers.begin().await?;
        let rows = sqlx::query_as!(
            MessageRow,
            r#"SELECT message_id AS "message_id!", sender, subject, body, folder, unread
               FROM messages WHERE folder = 'inbox' ORDER BY message_id LIMIT ? OFFSET ?"#,
            limit,
            offset
        )
        .fetch_all(&mut *reader)
        .await?;
        let total = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "total!: i64" FROM messages WHERE folder = 'inbox'"#
        )
        .fetch_one(&mut *reader)
        .await?;
        reader.commit().await?;

        let messages = rows
            .into_iter()
            .map(message_from_row)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page {
            messages,
            total: u32::try_from(total).map_err(|_| StoreError::Corrupt)?,
        })
    }

    pub(crate) async fn message(&self, id: MessageId) -> Result<Option<Message>, StoreError> {
        let message_id = i64::from(id.0);
        let row = sqlx::query_as!(
            MessageRow,
            r#"SELECT message_id AS "message_id!", sender, subject, body, folder, unread
               FROM messages WHERE message_id = ?"#,
            message_id
        )
        .fetch_optional(&self.readers)
        .await?;
        row.map(message_from_row).transpose()
    }

    /// Applies `change` and queues it for synchronization in one transaction.
    /// Returns the previous state, or `None` if the message is unknown. Nothing is
    /// written when the state would not change.
    pub(crate) async fn record(
        &self,
        id: MessageId,
        change: Change,
    ) -> Result<Option<MessageState>, StoreError> {
        let message_id = i64::from(id.0);
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let row = sqlx::query_as!(
            StateRow,
            "SELECT folder, unread FROM messages WHERE message_id = ?",
            message_id
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let previous = state_from_columns(&row.folder, row.unread)?;
        let next = change.apply_to(previous);
        if next == previous {
            // Dropping the transaction rolls it back; nothing was written.
            return Ok(Some(previous));
        }

        let folder = folder_to_column(next.folder);
        let unread = i64::from(next.unread);
        sqlx::query!(
            "UPDATE messages SET folder = ?, unread = ? WHERE message_id = ?",
            folder,
            unread,
            message_id
        )
        .execute(&mut *transaction)
        .await?;

        let (pending_folder, pending_unread) = match change {
            Change::Move(folder) => (Some(folder_to_column(folder)), None),
            Change::SetUnread(unread) => (None, Some(i64::from(unread))),
        };
        sqlx::query!(
            "INSERT INTO pending_changes (message_id, folder, unread) VALUES (?, ?, ?)",
            message_id,
            pending_folder,
            pending_unread
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(Some(previous))
    }

    /// How many recorded changes the provider has not confirmed yet.
    pub(crate) async fn pending_change_count(&self) -> Result<u32, StoreError> {
        let count = sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!: i64" FROM pending_changes"#)
            .fetch_one(&self.readers)
            .await?;
        u32::try_from(count).map_err(|_| StoreError::Corrupt)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A uniquely named directory removed on drop, so failed assertions still clean up.
    struct DisposableDirectory(PathBuf);

    impl DisposableDirectory {
        fn new(label: &str) -> std::io::Result<Self> {
            let path =
                std::env::temp_dir().join(format!("hotkey-store-{label}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir(&path)?;
            Ok(Self(path))
        }
    }

    impl Drop for DisposableDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct PendingRow {
        message_id: i64,
        folder: Option<String>,
        unread: Option<i64>,
    }

    impl AccountStore {
        async fn pending_changes(&self) -> Result<Vec<PendingRow>, StoreError> {
            Ok(sqlx::query_as!(
                PendingRow,
                "SELECT message_id, folder, unread FROM pending_changes ORDER BY id"
            )
            .fetch_all(&self.readers)
            .await?)
        }
    }

    const UNREAD_IN_INBOX: MessageState = MessageState {
        folder: Folder::Inbox,
        unread: true,
    };

    fn fixture_message(id: u32) -> Message {
        Message {
            id: MessageId(id),
            sender: format!("Sender {id}"),
            subject: format!("Subject {id}"),
            body: "Synthetic body".into(),
            state: UNREAD_IN_INBOX,
        }
    }

    async fn store_with_messages(directory: &Path, count: u32) -> Result<AccountStore, StoreError> {
        let store = AccountStore::open(directory).await?;
        let messages: Vec<Message> = (0..count).map(fixture_message).collect();
        store.add_messages(&messages).await?;
        Ok(store)
    }

    fn first_page() -> Result<PageRequest, crate::Error> {
        PageRequest::new(0, 10)
    }

    #[tokio::test]
    async fn recorded_changes_survive_reopening() -> Result<(), Box<dyn std::error::Error>> {
        let directory = DisposableDirectory::new("reopen")?;
        let store = store_with_messages(&directory.0, 3).await?;
        let previous = store
            .record(MessageId(0), Change::Move(Folder::Archive))
            .await?;
        assert_eq!(previous, Some(UNREAD_IN_INBOX));
        store.close().await;

        // Storing the same messages again keeps their recorded state.
        let reopened = store_with_messages(&directory.0, 3).await?;
        let page = reopened.inbox_page(first_page()?).await?;
        let inbox_ids: Vec<u32> = page.messages.iter().map(|message| message.id.0).collect();
        assert_eq!((inbox_ids, page.total), (vec![1, 2], 2));
        let archived = reopened.message(MessageId(0)).await?;
        assert_eq!(
            archived.map(|message| message.state.folder),
            Some(Folder::Archive)
        );
        Ok(())
    }

    #[tokio::test]
    async fn each_change_is_queued_once_with_the_value_it_sets()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = DisposableDirectory::new("queue")?;
        let store = store_with_messages(&directory.0, 2).await?;
        store
            .record(MessageId(1), Change::Move(Folder::Trash))
            .await?;
        store
            .record(MessageId(1), Change::Move(Folder::Trash))
            .await?;
        store.record(MessageId(1), Change::SetUnread(false)).await?;

        let pending = store.pending_changes().await?;
        assert_eq!(pending.len(), 2, "the repeated move must not be queued");
        assert_eq!(store.pending_change_count().await?, 2);
        assert_eq!(pending[0].message_id, 1);
        assert_eq!(
            (pending[0].folder.as_deref(), pending[0].unread),
            (Some("trash"), None)
        );
        assert_eq!(
            (pending[1].folder.as_deref(), pending[1].unread),
            (None, Some(0))
        );
        Ok(())
    }

    #[tokio::test]
    async fn unknown_messages_record_nothing() -> Result<(), Box<dyn std::error::Error>> {
        let directory = DisposableDirectory::new("unknown")?;
        let store = store_with_messages(&directory.0, 1).await?;
        let previous = store.record(MessageId(7), Change::SetUnread(false)).await?;
        assert_eq!(previous, None);
        assert!(store.message(MessageId(7)).await?.is_none());
        assert!(store.pending_changes().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_closed_store_refuses_writes() -> Result<(), Box<dyn std::error::Error>> {
        let directory = DisposableDirectory::new("closed")?;
        let store = store_with_messages(&directory.0, 1).await?;
        store.close().await;
        let result = store.record(MessageId(0), Change::SetUnread(false)).await;
        assert!(matches!(result, Err(StoreError::Unavailable)));
        Ok(())
    }
}
