//! One account's mail database: its mailboxes, threads and messages, where those
//! messages live on the server, and the changes awaiting synchronization.
//!
//! `AccountStore` is one type whose methods are grouped by responsibility into
//! submodules: mailboxes, messages, paging, sync state, locations and the outbox.
//!
//! Callers see typed reads and writes. SQLx types, SQL, migrations and connection
//! handling stay inside this module.
mod conversations;
pub mod database;
mod drafts;
mod files;
mod header_threads;
mod incoming_alerts;
mod initial_inbox;
mod intents;
mod invites;
mod locations;
mod mailboxes;
mod messages;
mod outbox;
mod outgoing;
mod paging;
mod provider_counts;
mod raw;
mod recipients;
mod reminders;
mod search;
mod signals;
mod snippet;
mod sync_state;
mod unsubscribe;

pub(crate) use conversations::{
    ConversationRecord, ConversationWalk, ListedMailbox, MailboxUnread,
};
pub(crate) use drafts::{DraftRecord, DraftThreading, ImportedDraft, LinkedDraft};
pub(crate) use files::{AttachedFile, FileFailure, FileSource, Link, ReceivedTarget};
pub(crate) use messages::ReplyContext;
pub(crate) use outgoing::{
    DraftRestore, DraftVersion, QueuedMessage, RestoredDraft, SendResolution, StoredDraft,
};
pub(crate) use raw::{AttachmentRow, Download, RawRead};
pub(crate) use sync_state::SyncState;

use std::collections::BTreeSet;
use std::path::Path;

use sqlx::{Connection, SqliteConnection, SqlitePool, Transaction};
use tokio::sync::{Mutex, MutexGuard};

use crate::{Error, MailboxId};

const DATABASE_FILE: &str = "mail.sqlite";
/// Where an account keeps its attachment files, beside its database.
const ATTACHMENT_DIRECTORY: &str = "attachments";
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

/// Storage failures inside the engine. Callers outside the store only learn that
/// the local mailbox is unavailable, so no stored value or SQL text escapes.
#[derive(Debug)]
pub(crate) enum StoreError {
    Unavailable,
    /// A schema migration failed; the database is as it was before.
    MigrationFailed,
    /// The database holds a value this version does not understand.
    Corrupt,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "local mail storage is unavailable",
            Self::MigrationFailed => "local mail storage could not be upgraded",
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
    provider_counts: std::sync::Mutex<
        std::collections::BTreeMap<crate::MailboxId, crate::provider::RemoteMailboxCounts>,
    >,
    change_notifier: std::sync::Mutex<Option<std::sync::Arc<dyn Fn() + Send + Sync>>>,
    /// The account's own address, which drafts are written from.
    sender: std::sync::Mutex<Option<String>>,
    /// The account's attachment files. `None` when the directory could not be
    /// created: mail still works, and attachment operations fail.
    files: Option<std::sync::Arc<crate::file_store::FileStore>>,
    /// Held while attachment files and their rows change together, so eviction and
    /// the sweep never delete a file that is being stored.
    file_gate: std::sync::Arc<Mutex<()>>,
    readers: SqlitePool,
}

fn id_from_column(column: i64) -> Result<u32, StoreError> {
    u32::try_from(column).map_err(|_| StoreError::Corrupt)
}

/// The open writer, or `Unavailable` once the store has been closed.
fn open_writer<'guard>(
    guard: &'guard mut MutexGuard<'_, Option<SqliteConnection>>,
) -> Result<&'guard mut SqliteConnection, StoreError> {
    guard.as_mut().ok_or(StoreError::Unavailable)
}

type WriteTransaction<'connection> = Transaction<'connection, sqlx::Sqlite>;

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

impl AccountStore {
    /// Opens the account's database in `directory`, creating it as needed.
    pub(crate) async fn open(directory: &Path) -> Result<Self, StoreError> {
        let database = database::open(directory, DATABASE_FILE, &MIGRATOR)
            .await
            .map_err(|error| {
                if error.is_migration_failure() {
                    StoreError::MigrationFailed
                } else {
                    StoreError::Unavailable
                }
            })?;
        let files_directory = directory.join(ATTACHMENT_DIRECTORY);
        let files = tokio::task::spawn_blocking(move || {
            crate::file_store::FileStore::open(&files_directory)
        })
        .await
        .map_err(|_| StoreError::Unavailable)?
        .ok()
        .map(std::sync::Arc::new);
        Ok(Self {
            writer: Mutex::new(Some(database.writer.into_inner())),
            synchronization: Mutex::new(()),
            provider_counts: std::sync::Mutex::default(),
            change_notifier: std::sync::Mutex::new(None),
            sender: std::sync::Mutex::new(None),
            files,
            file_gate: Default::default(),
            readers: database.readers,
        })
    }

    pub(crate) fn set_change_notifier(&self, notifier: std::sync::Arc<dyn Fn() + Send + Sync>) {
        if let Ok(mut slot) = self.change_notifier.lock() {
            *slot = Some(notifier);
        }
    }

    pub(crate) fn set_sender(&self, address: Option<String>) {
        if let Ok(mut slot) = self.sender.lock() {
            *slot = address;
        }
    }

    pub(crate) fn sender(&self) -> Option<String> {
        self.sender.lock().ok().and_then(|slot| slot.clone())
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

    /// Folds the write-ahead log into the database and, when no reader is using
    /// it, restarts the log from the beginning so it stops growing.
    ///
    /// SQLite can only restart the log while no reader holds an older snapshot.
    /// During a long import with a person constantly reading, that moment never
    /// comes by itself, and a log of many megabytes slows every read. This asks
    /// for it between sync passes, waiting only briefly for readers: the writer
    /// is held meanwhile, so a long wait would stall the person's own edits.
    /// Best effort: a busy database just tries again after the next pass.
    pub(crate) async fn checkpoint(&self) {
        const PATIENCE: &str = "PRAGMA busy_timeout = 100";
        let restored = format!(
            "PRAGMA busy_timeout = {}",
            database::BUSY_TIMEOUT.as_millis()
        );
        let mut guard = self.writer.lock().await;
        let Ok(writer) = open_writer(&mut guard) else {
            return;
        };
        let _ = sqlx::query(PATIENCE).execute(&mut *writer).await;
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&mut *writer)
            .await;
        let _ = sqlx::query(sqlx::AssertSqlSafe(restored))
            .execute(&mut *writer)
            .await;
    }

    /// Closes every connection so the database files can be deleted. Later reads
    /// and writes fail with `Unavailable`.
    pub(crate) async fn close(&self) {
        let _files = self.file_gate.lock().await;
        let writer = self.writer.lock().await.take();
        if let Some(mut writer) = writer {
            // Fold the write-ahead log into the database so a closed account is
            // one self-contained file. Best effort: the log is replayed on the
            // next open if this fails.
            let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                .execute(&mut writer)
                .await;
            // A failed close still drops the connection, releasing the file.
            let _ = writer.close().await;
        }
        self.readers.close().await;
    }
}

#[cfg(test)]
mod tests;
