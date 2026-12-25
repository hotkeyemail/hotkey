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
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use sqlx::{Connection, SqliteConnection, SqlitePool, Transaction};
use tokio::sync::{Mutex, MutexGuard};

use crate::{Error, MailboxId};

const DATABASE_FILE: &str = "mail.sqlite";
/// Where an account keeps its attachment files, beside its database.
const ATTACHMENT_DIRECTORY: &str = "attachments";
/// WAL frame threshold (~8 MiB at SQLite's 4 KiB page size) at which a passive
/// checkpoint that already folded every frame escalates to a bounded `TRUNCATE`
/// to reclaim disk space.
const WAL_COMPACT_THRESHOLD_FRAMES: i64 = 2_048;
/// WAL frame threshold (~16 MiB at SQLite's 4 KiB page size) at which
/// `checkpoint` escalates to a bounded `TRUNCATE` even when readers pinned
/// frames during `PASSIVE`, preventing unbounded WAL growth during sustained
/// backfill.
const WAL_TRUNCATE_THRESHOLD_FRAMES: i64 = 4_096;
/// Maximum reader wait when escalating to `wal_checkpoint(TRUNCATE)`. Kept well
/// below the 50 ms foreground responsiveness target because the account writer
/// lock is held across the checkpoint.
const TRUNCATE_BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(25);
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
    /// of recreating files in a deleted directory. Shared via `Arc` so bounded
    /// WAL truncation can finish restoring `busy_timeout` even if the caller's
    /// future is cancelled mid-await.
    writer: Arc<Mutex<Option<SqliteConnection>>>,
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

/// Encodes integer IDs as a JSON array for SQLite `json_each(?)` parameters.
pub(super) fn ids_json(ids: &[i64]) -> String {
    let mut out = String::with_capacity(ids.len().saturating_mul(8) + 2);
    out.push('[');
    for (index, id) in ids.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let _ = write!(out, "{id}");
    }
    out.push(']');
    out
}

/// Whether a `PASSIVE` checkpoint result warrants escalating to a bounded
/// `TRUNCATE` checkpoint.
fn should_escalate_truncate(busy: i64, log: i64, checkpointed: i64) -> bool {
    if log < 0 {
        return false;
    }
    log >= WAL_TRUNCATE_THRESHOLD_FRAMES
        || (busy == 0 && checkpointed >= log && log >= WAL_COMPACT_THRESHOLD_FRAMES)
}

impl AccountStore {
    /// Opens the account's database in `directory`, creating it as needed.
    pub(crate) async fn open(directory: &Path) -> Result<Self, StoreError> {
        let database = database::open_account(directory, DATABASE_FILE, &MIGRATOR)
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
            writer: Arc::new(Mutex::new(Some(database.writer.into_inner()))),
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

    /// Folds unpinned write-ahead log frames into the main database without
    /// waiting on active readers, escalating to a bounded `TRUNCATE` checkpoint
    /// only when WAL growth crosses the compaction or starvation threshold.
    ///
    /// During sustained backfill with continuous foreground reads, running a
    /// blocking `TRUNCATE` on every pass stalls foreground durable writes behind
    /// the writer lock whenever a reader is active. `PASSIVE` folds already
    /// unpinned frames immediately without waiting; `TRUNCATE` (with a bounded
    /// busy timeout, always restoring the normal writer timeout afterward) runs
    /// only when the WAL has grown past [`WAL_TRUNCATE_THRESHOLD_FRAMES`] or
    /// when `PASSIVE` already folded every frame past
    /// [`WAL_COMPACT_THRESHOLD_FRAMES`].
    pub(crate) async fn checkpoint(&self) {
        let mut guard = Arc::clone(&self.writer).lock_owned().await;
        let Some(writer) = guard.as_mut() else {
            return;
        };
        let (busy, log, checkpointed) =
            match sqlx::query_as::<_, (i64, i64, i64)>("PRAGMA wal_checkpoint(PASSIVE)")
                .fetch_one(&mut *writer)
                .await
            {
                Ok(result) => result,
                Err(error) => {
                    eprintln!("hotkey-engine: passive WAL checkpoint failed: {error}");
                    return;
                }
            };
        if !should_escalate_truncate(busy, log, checkpointed) {
            return;
        }
        // Run the short-timeout TRUNCATE and timeout restoration inside a
        // spawned task that owns the writer lock, so cancelling the caller
        // (e.g. `synchronize_once` or shutdown) can never leave the shared
        // writer stuck at the 25 ms checkpoint timeout.
        let handle = tokio::spawn(async move {
            let Some(writer) = guard.as_mut() else {
                return;
            };
            let truncate_timeout = format!(
                "PRAGMA busy_timeout = {}",
                TRUNCATE_BUSY_TIMEOUT.as_millis()
            );
            let restored_timeout = format!(
                "PRAGMA busy_timeout = {}",
                database::BUSY_TIMEOUT.as_millis()
            );
            if let Err(error) = sqlx::query(sqlx::AssertSqlSafe(truncate_timeout))
                .execute(&mut *writer)
                .await
            {
                eprintln!("hotkey-engine: failed to set WAL truncate busy_timeout: {error}");
                return;
            }
            if let Err(error) = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                .execute(&mut *writer)
                .await
            {
                eprintln!("hotkey-engine: bounded WAL truncate checkpoint failed: {error}");
            }
            if let Err(error) = sqlx::query(sqlx::AssertSqlSafe(restored_timeout))
                .execute(&mut *writer)
                .await
            {
                eprintln!("hotkey-engine: failed to restore writer busy_timeout: {error}");
            }
        });
        if let Err(error) = handle.await {
            eprintln!("hotkey-engine: WAL truncate checkpoint task failed: {error}");
        }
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
