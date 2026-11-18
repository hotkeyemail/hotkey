//! One account's mail database: durable message state and the changes awaiting
//! synchronization.
//!
//! Message content is not stored yet. Until synchronization stores real messages,
//! content comes from the engine's synthetic fixture; folder and read state are
//! real and survive restarts.
use std::path::Path;

use hotkey_engine::{
    Capabilities, Change, Error, Folder, Mailbox, MailboxFuture, Message, MessageId, MessageState,
    Page, PageRequest, synthetic,
};
use sqlx::{Connection, SqliteConnection, SqlitePool};
use tokio::sync::Mutex;

use super::{StorageError, open_database};

const DATABASE_FILE: &str = "mail.sqlite";

pub struct MailStore {
    account_label: String,
    writer: Mutex<SqliteConnection>,
    readers: SqlitePool,
}

struct StateRow {
    message_id: i64,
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

fn folder_from_column(column: &str) -> Result<Folder, StorageError> {
    match column {
        "inbox" => Ok(Folder::Inbox),
        "archive" => Ok(Folder::Archive),
        "trash" => Ok(Folder::Trash),
        _ => Err(StorageError::Corrupt),
    }
}

fn state_from_row(row: &StateRow) -> Result<MessageState, StorageError> {
    Ok(MessageState {
        folder: folder_from_column(&row.folder)?,
        unread: row.unread != 0,
    })
}

/// The engine's error carries no storage detail, so callers see only that the
/// local mailbox is unavailable.
fn unavailable(_: StorageError) -> Error {
    Error::SourceUnavailable
}

impl MailStore {
    /// Opens the account's database in `directory`, creating it as needed.
    ///
    /// # Errors
    /// Returns `Unavailable` if the database cannot be prepared or migrated.
    pub async fn open(directory: &Path, account_label: String) -> Result<Self, StorageError> {
        let migrator = sqlx::migrate!("./mail-migrations");
        let (writer, readers) = open_database(directory, DATABASE_FILE, &migrator).await?;
        Ok(Self {
            account_label,
            writer,
            readers,
        })
    }

    /// Stores messages that are not known yet with the given state. Known
    /// messages keep their current state.
    ///
    /// # Errors
    /// Returns `Unavailable` if the write fails; then nothing was added.
    pub async fn add_messages(
        &self,
        messages: impl IntoIterator<Item = (MessageId, MessageState)>,
    ) -> Result<(), StorageError> {
        let mut writer = self.writer.lock().await;
        let mut transaction = writer.begin().await?;
        for (id, state) in messages {
            let message_id = i64::from(id.0);
            let folder = folder_to_column(state.folder);
            let unread = i64::from(state.unread);
            sqlx::query!(
                "INSERT INTO message_states (message_id, folder, unread) VALUES (?, ?, ?)
                 ON CONFLICT (message_id) DO NOTHING",
                message_id,
                folder,
                unread
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    fn message_from_row(&self, row: &StateRow) -> Result<Message, StorageError> {
        let id = u32::try_from(row.message_id).map_err(|_| StorageError::Corrupt)?;
        let state = state_from_row(row)?;
        Ok(synthetic::message(
            MessageId(id),
            &self.account_label,
            state,
        ))
    }

    async fn inbox_page(&self, request: PageRequest) -> Result<Page, StorageError> {
        let limit = i64::from(request.limit());
        let offset = i64::from(request.offset());
        // One read transaction, so the page and the total come from the same snapshot.
        let mut reader = self.readers.begin().await?;
        let rows = sqlx::query_as!(
            StateRow,
            r#"SELECT message_id AS "message_id!", folder, unread FROM message_states
               WHERE folder = 'inbox' ORDER BY message_id LIMIT ? OFFSET ?"#,
            limit,
            offset
        )
        .fetch_all(&mut *reader)
        .await?;
        let total = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "total!: i64" FROM message_states WHERE folder = 'inbox'"#
        )
        .fetch_one(&mut *reader)
        .await?;
        reader.commit().await?;

        let messages = rows
            .iter()
            .map(|row| self.message_from_row(row))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page {
            messages,
            total: u32::try_from(total).map_err(|_| StorageError::Corrupt)?,
        })
    }

    async fn stored_message(&self, id: MessageId) -> Result<Option<Message>, StorageError> {
        let message_id = i64::from(id.0);
        let row = sqlx::query_as!(
            StateRow,
            r#"SELECT message_id AS "message_id!", folder, unread FROM message_states
               WHERE message_id = ?"#,
            message_id
        )
        .fetch_optional(&self.readers)
        .await?;
        row.map(|row| self.message_from_row(&row)).transpose()
    }

    /// Applies `change` and queues it for synchronization in one transaction.
    /// Returns the previous state, or `None` if the message is unknown.
    async fn apply(
        &self,
        id: MessageId,
        change: Change,
    ) -> Result<Option<MessageState>, StorageError> {
        let message_id = i64::from(id.0);
        let mut writer = self.writer.lock().await;
        let mut transaction = writer.begin().await?;
        let row = sqlx::query_as!(
            StateRow,
            r#"SELECT message_id AS "message_id!", folder, unread FROM message_states
               WHERE message_id = ?"#,
            message_id
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let previous = state_from_row(&row)?;
        let next = change.apply_to(previous);
        if next == previous {
            // Dropping the transaction rolls it back; nothing was written.
            return Ok(Some(previous));
        }

        let folder = folder_to_column(next.folder);
        let unread = i64::from(next.unread);
        sqlx::query!(
            "UPDATE message_states SET folder = ?, unread = ? WHERE message_id = ?",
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
}

impl Mailbox for MailStore {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            read_inbox: true,
            organize: true,
        }
    }

    fn inbox(&self, request: PageRequest) -> MailboxFuture<'_, Page> {
        Box::pin(async move { self.inbox_page(request).await.map_err(unavailable) })
    }

    fn message(&self, id: MessageId) -> MailboxFuture<'_, Message> {
        Box::pin(async move {
            let message = self.stored_message(id).await.map_err(unavailable)?;
            message.ok_or(Error::MessageNotFound)
        })
    }

    fn record(&self, id: MessageId, change: Change) -> MailboxFuture<'_, MessageState> {
        Box::pin(async move {
            let previous = self.apply(id, change).await.map_err(unavailable)?;
            previous.ok_or(Error::MessageNotFound)
        })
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
                std::env::temp_dir().join(format!("hotkey-mail-{label}-{}", std::process::id()));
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

    impl MailStore {
        async fn pending_changes(&self) -> Result<Vec<PendingRow>, StorageError> {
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

    async fn store_with_messages(directory: &Path, count: u32) -> Result<MailStore, StorageError> {
        let store = MailStore::open(directory, "Fixture".into()).await?;
        let messages = (0..count).map(|id| (MessageId(id), UNREAD_IN_INBOX));
        store.add_messages(messages).await?;
        Ok(store)
    }

    fn first_page() -> Result<PageRequest, Error> {
        PageRequest::new(0, 10)
    }

    #[tokio::test]
    async fn recorded_changes_survive_reopening() -> Result<(), Box<dyn std::error::Error>> {
        let directory = DisposableDirectory::new("reopen")?;
        let store = store_with_messages(&directory.0, 3).await?;
        let previous = store
            .record(MessageId(0), Change::Move(Folder::Archive))
            .await?;
        assert_eq!(previous, UNREAD_IN_INBOX);
        drop(store);

        // Adding the same messages again, as every startup does, keeps their state.
        let reopened = store_with_messages(&directory.0, 3).await?;
        let page = reopened.inbox(first_page()?).await?;
        let inbox_ids: Vec<u32> = page.messages.iter().map(|message| message.id.0).collect();
        assert_eq!((inbox_ids, page.total), (vec![1, 2], 2));
        let archived = reopened.message(MessageId(0)).await?;
        assert_eq!(archived.state.folder, Folder::Archive);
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
        let result = store.record(MessageId(7), Change::SetUnread(false)).await;
        assert!(matches!(result, Err(Error::MessageNotFound)));
        assert!(matches!(
            store.message(MessageId(7)).await,
            Err(Error::MessageNotFound)
        ));
        assert!(store.pending_changes().await?.is_empty());
        Ok(())
    }
}
