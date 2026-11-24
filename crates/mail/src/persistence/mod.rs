//! Durable storage of the shared application database (`app.sqlite`): account
//! metadata. Each account's mail database belongs to the engine.
//!
//! Callers see typed domain reads and writes. SQLx types, SQL, migrations and
//! connection handling stay inside this module. Durability settings are the
//! engine's, shared by every database (see `hotkey_engine::database`).
mod accounts;

use std::{error::Error, fmt, path::Path};

use sqlx::{SqliteConnection, SqlitePool};
use tokio::sync::Mutex;

pub use accounts::AccountRecord;

pub(crate) const DATABASE_FILE: &str = "app.sqlite";
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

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
    /// Another account already has this name.
    NameTaken,
    /// A requested order did not list every account exactly once.
    InvalidOrder,
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable(_) => "local storage is unavailable",
            Self::Corrupt => "local storage holds an unrecognized value",
            Self::DuplicateIdentity => "an account with this identity already exists",
            Self::NotFound => "account not found",
            Self::NameTaken => "another account already has this name",
            Self::InvalidOrder => "the account order does not list every account once",
        })
    }
}

impl Error for StorageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unavailable(source) => Some(source.as_ref()),
            Self::Corrupt
            | Self::DuplicateIdentity
            | Self::NotFound
            | Self::NameTaken
            | Self::InvalidOrder => None,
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
    /// Writes are durable before they are acknowledged (see
    /// `hotkey_engine::database::open`).
    /// Use an application-owned directory, never a user-supplied path.
    ///
    /// # Errors
    /// Returns `Unavailable` if the directory or database cannot be prepared or a
    /// migration fails. Existing data is never reset.
    pub async fn open(directory: &Path) -> Result<Self, StorageError> {
        let database = hotkey_engine::database::open(directory, DATABASE_FILE, &MIGRATOR)
            .await
            .map_err(|error| StorageError::Unavailable(Box::new(error)))?;
        Ok(Self {
            writer: database.writer,
            readers: database.readers,
        })
    }
}
