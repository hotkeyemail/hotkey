//! Durable storage: the shared application database and one mail database per
//! account.
//!
//! Callers see typed domain reads and writes. SQLx types, SQL, migrations,
//! connection handling and durability settings stay inside this module.
//!
//! In each database, one writer connection serializes all writes. A small
//! read-only pool serves queries so reads never wait behind a write transaction.
mod accounts;
mod mail;

use std::{
    error::Error,
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

use sqlx::{
    Connection, SqliteConnection, SqlitePool,
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use tokio::sync::Mutex;

pub use accounts::AccountRecord;
pub use mail::MailStore;

pub(crate) const DATABASE_FILE: &str = "app.sqlite";
const READER_LIMIT: u32 = 2;
const BUSY_TIMEOUT: Duration = Duration::from_secs(2);

/// Sanitized storage failures. None carries stored values or SQL text.
#[derive(Debug)]
pub enum StorageError {
    /// The database could not be opened, migrated, read or written.
    Unavailable(Box<dyn Error + Send + Sync>),
    /// The database holds a value this version does not understand.
    Corrupt,
    /// Another account already has this provider identity.
    DuplicateIdentity,
    /// The account no longer exists.
    NotFound,
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable(_) => "local storage is unavailable",
            Self::Corrupt => "local storage holds an unrecognized value",
            Self::DuplicateIdentity => "an account with this identity already exists",
            Self::NotFound => "account not found",
        })
    }
}

impl Error for StorageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unavailable(source) => Some(source.as_ref()),
            Self::Corrupt | Self::DuplicateIdentity | Self::NotFound => None,
        }
    }
}

impl From<sqlx::Error> for StorageError {
    fn from(error: sqlx::Error) -> Self {
        Self::Unavailable(Box::new(error))
    }
}

/// The shared application database inside an application-owned directory.
pub struct Persistence {
    writer: Mutex<SqliteConnection>,
    readers: SqlitePool,
}

impl Persistence {
    /// Opens the database, creating it and applying migrations as needed.
    ///
    /// Writes are durable before they are acknowledged (see [`open_database`]).
    /// Use an application-owned directory, never a user-supplied path.
    ///
    /// # Errors
    /// Returns `Unavailable` if the directory or database cannot be prepared or a
    /// migration fails. Existing data is never reset.
    pub async fn open(directory: &Path) -> Result<Self, StorageError> {
        let (writer, readers) = open_database(directory, DATABASE_FILE, &sqlx::migrate!()).await?;
        Ok(Self { writer, readers })
    }
}

/// Opens `directory/file_name`, creating both as needed, and applies `migrator`.
///
/// Writes use WAL with `synchronous=FULL` and `fullfsync`: a write is only
/// acknowledged once SQLite reports it durable. Every database shares these
/// settings, and they are not relaxed for speed.
async fn open_database(
    directory: &Path,
    file_name: &str,
    migrator: &Migrator,
) -> Result<(Mutex<SqliteConnection>, SqlitePool), StorageError> {
    let directory: PathBuf = directory.to_path_buf();
    let database_path = directory.join(file_name);
    tokio::task::spawn_blocking(move || std::fs::create_dir_all(directory))
        .await
        .map_err(|error| StorageError::Unavailable(Box::new(error)))?
        .map_err(|error| StorageError::Unavailable(Box::new(error)))?;

    let options = SqliteConnectOptions::new()
        .filename(database_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Full)
        .pragma("fullfsync", "ON")
        .busy_timeout(BUSY_TIMEOUT);
    let mut writer = SqliteConnection::connect_with(&options).await?;
    migrator
        .run(&mut writer)
        .await
        .map_err(|error| StorageError::Unavailable(Box::new(error)))?;
    let readers = SqlitePoolOptions::new()
        .max_connections(READER_LIMIT)
        .connect_with(options.create_if_missing(false).read_only(true))
        .await?;
    Ok((Mutex::new(writer), readers))
}
