//! Opening SQLite databases with the durability settings every Hotkey database
//! shares: the per-account mail databases here, and the desktop's `app.sqlite`.
//!
//! In each database, one writer connection serializes all writes. A small
//! read-only pool serves queries so reads never wait behind a write transaction.
use std::{error::Error, fmt, path::Path, time::Duration};

use sqlx::{
    Connection, SqliteConnection, SqlitePool,
    migrate::{MigrateError, Migrator},
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use tokio::sync::Mutex;

const READER_LIMIT: u32 = 2;
const BUSY_TIMEOUT: Duration = Duration::from_secs(2);

/// An open database: the single writer and the read-only pool.
pub struct Database {
    pub writer: Mutex<SqliteConnection>,
    pub readers: SqlitePool,
}

/// The database could not be created, opened or migrated. Carries the cause for
/// diagnostics; it never contains stored values.
#[derive(Debug)]
pub struct OpenError(Box<dyn Error + Send + Sync>);

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the database could not be opened")
    }
}

impl Error for OpenError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.0.as_ref())
    }
}

fn open_error(error: impl Error + Send + Sync + 'static) -> OpenError {
    OpenError(Box::new(error))
}

/// Applies every pending migration on `connection`.
///
/// `Migrator::run` is generic over how it acquires a connection, and the compiler
/// cannot prove its future `Send` for every lifetime once it is part of another
/// future that must be `Send`, such as a Tauri command that connects an account.
/// SQLx exposes `run_direct`, which takes the connection itself, for exactly this
/// problem; it is hidden from SQLx's documentation, so recheck it when upgrading
/// SQLx (pinned at 0.9.0).
async fn run_migrations(
    migrator: &Migrator,
    connection: &mut SqliteConnection,
) -> Result<(), MigrateError> {
    let target_version = None; // every migration
    let skip_execution = false;
    migrator
        .run_direct(target_version, connection, skip_execution)
        .await
}

/// Opens `directory/file_name`, creating both as needed, and applies `migrator`.
///
/// Writes use WAL with `synchronous=FULL` and `fullfsync`: a write is only
/// acknowledged once SQLite reports it durable. These settings are not relaxed
/// for speed. Use an application-owned directory, never a user-supplied path.
///
/// # Errors
/// Returns `OpenError` if the directory or database cannot be prepared or a
/// migration fails. Existing data is never reset.
pub async fn open(
    directory: &Path,
    file_name: &str,
    migrator: &Migrator,
) -> Result<Database, OpenError> {
    let directory = directory.to_path_buf();
    let database_path = directory.join(file_name);
    tokio::task::spawn_blocking(move || std::fs::create_dir_all(directory))
        .await
        .map_err(open_error)?
        .map_err(open_error)?;

    let options = SqliteConnectOptions::new()
        .filename(database_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Full)
        .pragma("fullfsync", "ON")
        .busy_timeout(BUSY_TIMEOUT);
    let mut writer = SqliteConnection::connect_with(&options)
        .await
        .map_err(open_error)?;
    run_migrations(migrator, &mut writer)
        .await
        .map_err(open_error)?;
    let readers = SqlitePoolOptions::new()
        .max_connections(READER_LIMIT)
        .connect_with(options.create_if_missing(false).read_only(true))
        .await
        .map_err(open_error)?;
    Ok(Database {
        writer: Mutex::new(writer),
        readers,
    })
}
