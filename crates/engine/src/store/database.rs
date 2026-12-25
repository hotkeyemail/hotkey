//! Opening SQLite databases with the durability settings every Hotkey database
//! shares: the per-account mail databases here, and the desktop's `app.sqlite`.
//!
//! In each database, one writer connection serializes all writes. A small
//! read-only pool serves queries so reads never wait behind a write transaction.
use std::{
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use sqlx::{
    Connection, SqliteConnection, SqlitePool,
    migrate::{MigrateError, Migrator},
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use tokio::sync::Mutex;

const READER_LIMIT: u32 = 2;
/// Per-reader SQLite page cache budget in KiB for account mail databases
/// (negative values denote KiB in `PRAGMA cache_size`). 16 MiB per reader
/// (32 MiB ceiling across the two readers) keeps hot index pages resident for
/// large mailboxes while keeping multi-account RSS bounded.
const ACCOUNT_READER_CACHE_SIZE_KIB: i32 = -16_384;
pub(super) const BUSY_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
enum ReaderMemory {
    /// Keep SQLite's default reader memory settings (e.g., small shared `app.sqlite`).
    Default,
    /// Configure an explicit page cache and in-memory temp store for large
    /// per-account mail databases.
    Account,
}

/// An open database: the single writer and the read-only pool.
pub struct Database {
    pub writer: Mutex<SqliteConnection>,
    pub readers: SqlitePool,
}

/// The database could not be created, opened or migrated. Carries the cause for
/// diagnostics; it never contains stored values.
#[derive(Debug)]
pub struct OpenError {
    cause: Box<dyn Error + Send + Sync>,
    migration: bool,
}

impl OpenError {
    /// Whether a schema migration failed (as opposed to the database not opening at
    /// all). A failed migration leaves the database at its previous version.
    pub fn is_migration_failure(&self) -> bool {
        self.migration
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the database could not be opened")
    }
}

impl Error for OpenError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.cause.as_ref())
    }
}

fn open_error(error: impl Error + Send + Sync + 'static) -> OpenError {
    OpenError {
        cause: Box::new(error),
        migration: false,
    }
}

fn migration_error(error: impl Error + Send + Sync + 'static) -> OpenError {
    OpenError {
        cause: Box::new(error),
        migration: true,
    }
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

/// How many pre-migration backups to keep. Older ones are deleted.
const BACKUPS_KEPT: usize = 2;

/// The part of a backup's file name before the schema version it preserves.
fn backup_prefix(file_name: &str) -> String {
    format!("{file_name}.backup-v")
}

/// Copies an existing database aside before migrations that would change it, so
/// a migration that corrupts or loses data can be undone by hand. A fresh or
/// already current database needs no backup. A backup that cannot be made stops
/// the migration: it is never run without one.
async fn back_up_before_migrating(
    writer: &mut SqliteConnection,
    directory: &Path,
    file_name: &str,
    migrator: &Migrator,
) -> Result<(), OpenError> {
    let has_history: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations')",
    )
    .fetch_one(&mut *writer)
    .await
    .map_err(open_error)?;
    if !has_history {
        return Ok(());
    }
    let applied: Option<i64> =
        sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations WHERE success = 1")
            .fetch_one(&mut *writer)
            .await
            .map_err(open_error)?;
    let latest = migrator.iter().map(|migration| migration.version).max();
    let (Some(applied), Some(latest)) = (applied, latest) else {
        return Ok(());
    };
    if applied >= latest {
        return Ok(());
    }

    let backup_path = directory.join(format!("{}{applied}", backup_prefix(file_name)));
    let target = backup_path
        .to_str()
        .ok_or_else(|| open_error(NonUtf8Path))?;
    let stale = backup_path.clone();
    // `VACUUM INTO` refuses to overwrite, and a repeat attempt replaces the
    // earlier backup of the same version.
    tokio::task::spawn_blocking(move || match fs::remove_file(stale) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    })
    .await
    .map_err(open_error)?
    .map_err(open_error)?;
    sqlx::query("VACUUM INTO ?")
        .bind(target)
        .execute(&mut *writer)
        .await
        .map_err(open_error)?;

    let directory = directory.to_path_buf();
    let file_name = file_name.to_owned();
    tokio::task::spawn_blocking(move || prune_backups(&directory, &file_name))
        .await
        .map_err(open_error)?;
    Ok(())
}

/// Deletes all but the newest [`BACKUPS_KEPT`] backups. Best effort: a backup that
/// cannot be deleted is only disk space.
fn prune_backups(directory: &Path, file_name: &str) {
    let prefix = backup_prefix(file_name);
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut backups: Vec<(i64, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let version = name.strip_prefix(&prefix)?.parse::<i64>().ok()?;
            Some((version, entry.path()))
        })
        .collect();
    backups.sort_by_key(|(version, _)| std::cmp::Reverse(*version));
    for (_, path) in backups.into_iter().skip(BACKUPS_KEPT) {
        let _ = fs::remove_file(path);
    }
}

#[derive(Debug)]
struct NonUtf8Path;

impl fmt::Display for NonUtf8Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the database path is not valid UTF-8")
    }
}

impl Error for NonUtf8Path {}

/// Opens `directory/file_name`, creating both as needed, and applies `migrator`.
///
/// Before a migration changes an existing database, a copy is kept next to it as
/// `<file_name>.backup-v<version it preserves>` (the newest two are retained).
/// A migration that fails leaves the database at its previous version, because
/// each migration is one transaction.
///
/// Writes use WAL with `synchronous=FULL`, `fullfsync`, and `foreign_keys=ON`:
/// a write is only acknowledged once SQLite reports it durable. These settings
/// are not relaxed for speed. Use an application-owned directory, never a
/// user-supplied path.
///
/// # Errors
/// Returns `OpenError` if the directory or database cannot be prepared or a
/// migration fails. Existing data is never reset.
pub async fn open(
    directory: &Path,
    file_name: &str,
    migrator: &Migrator,
) -> Result<Database, OpenError> {
    open_with_memory(directory, file_name, migrator, ReaderMemory::Default).await
}

/// Opens an account mail database with the shared durability settings plus
/// read-path memory pragmas (`cache_size` and `temp_store = MEMORY`) on its
/// reader pool.
pub(crate) async fn open_account(
    directory: &Path,
    file_name: &str,
    migrator: &Migrator,
) -> Result<Database, OpenError> {
    open_with_memory(directory, file_name, migrator, ReaderMemory::Account).await
}

async fn open_with_memory(
    directory: &Path,
    file_name: &str,
    migrator: &Migrator,
    reader_memory: ReaderMemory,
) -> Result<Database, OpenError> {
    let directory = directory.to_path_buf();
    let database_path = directory.join(file_name);
    tokio::task::spawn_blocking(move || std::fs::create_dir_all(directory))
        .await
        .map_err(open_error)?
        .map_err(open_error)?;

    let options = SqliteConnectOptions::new()
        .filename(&database_path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Full)
        .pragma("fullfsync", "ON")
        .busy_timeout(BUSY_TIMEOUT);
    let mut writer = SqliteConnection::connect_with(&options)
        .await
        .map_err(open_error)?;
    let directory = database_path.parent().unwrap_or(Path::new("."));
    back_up_before_migrating(&mut writer, directory, file_name, migrator).await?;
    run_migrations(migrator, &mut writer)
        .await
        .map_err(migration_error)?;
    // Leave `mmap_size` disabled (0) so read I/O errors or file truncation
    // return SQLite errors instead of raising SIGBUS or holding OS file
    // mappings open across account removal.
    let base_reader = options.create_if_missing(false).read_only(true);
    let reader_options = match reader_memory {
        ReaderMemory::Default => base_reader,
        ReaderMemory::Account => base_reader
            .pragma("cache_size", ACCOUNT_READER_CACHE_SIZE_KIB.to_string())
            .pragma("temp_store", "MEMORY"),
    };
    let readers = SqlitePoolOptions::new()
        .max_connections(READER_LIMIT)
        .connect_with(reader_options)
        .await
        .map_err(open_error)?;
    Ok(Database {
        writer: Mutex::new(writer),
        readers,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    type TestResult = Result<(), Box<dyn Error>>;

    /// A uniquely named directory removed on drop, so failed assertions still clean up.
    struct DisposableDirectory(PathBuf);

    impl DisposableDirectory {
        fn new(label: &str) -> io::Result<Self> {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "hotkey-database-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path)?;
            Ok(Self(path))
        }
    }

    impl Drop for DisposableDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A migrator built from `(version, sql)` pairs written as migration files.
    async fn migrator(
        directory: &DisposableDirectory,
        label: &str,
        migrations: &[(i64, &str)],
    ) -> Result<Migrator, Box<dyn Error>> {
        let source = directory.0.join(format!("migrations-{label}"));
        fs::create_dir_all(&source)?;
        for (version, sql) in migrations {
            fs::write(source.join(format!("{version}_step.sql")), sql)?;
        }
        Ok(Migrator::new(source.as_path()).await?)
    }

    const CREATE_NOTES: &str = "CREATE TABLE notes (text TEXT NOT NULL);";
    const ADD_COLUMN: &str = "ALTER TABLE notes ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;";
    const BROKEN: &str = "ALTER TABLE notes ADD COLUMN ok INTEGER; SELECT * FROM missing_table;";
    const DATABASE: &str = "test.sqlite";

    async fn insert_note(database: &Database, text: &str) -> TestResult {
        let mut writer = database.writer.lock().await;
        sqlx::query("INSERT INTO notes (text) VALUES (?)")
            .bind(text)
            .execute(&mut *writer)
            .await?;
        Ok(())
    }

    async fn notes(path: &Path) -> Result<Vec<String>, Box<dyn Error>> {
        let options = SqliteConnectOptions::new().filename(path).read_only(true);
        let mut connection = SqliteConnection::connect_with(&options).await?;
        Ok(sqlx::query_scalar("SELECT text FROM notes ORDER BY rowid")
            .fetch_all(&mut connection)
            .await?)
    }

    fn backups(directory: &DisposableDirectory) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&directory.0)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with(&backup_prefix(DATABASE)))
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn a_fresh_or_current_database_makes_no_backup() -> TestResult {
        let directory = DisposableDirectory::new("no-backup")?;
        let v1 = migrator(&directory, "v1", &[(1, CREATE_NOTES)]).await?;

        open(&directory.0, DATABASE, &v1).await?;
        open(&directory.0, DATABASE, &v1).await?;

        assert!(backups(&directory).is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn migrating_an_existing_database_first_keeps_a_copy_of_the_old_one() -> TestResult {
        let directory = DisposableDirectory::new("backup")?;
        let v1 = migrator(&directory, "v1", &[(1, CREATE_NOTES)]).await?;
        let v2 = migrator(&directory, "v2", &[(1, CREATE_NOTES), (2, ADD_COLUMN)]).await?;
        let database = open(&directory.0, DATABASE, &v1).await?;
        insert_note(&database, "written before the upgrade").await?;
        drop(database);

        open(&directory.0, DATABASE, &v2).await?;

        assert_eq!(backups(&directory), [format!("{DATABASE}.backup-v1")]);
        let backup = directory.0.join(format!("{DATABASE}.backup-v1"));
        assert_eq!(notes(&backup).await?, ["written before the upgrade"]);
        // The backup is the old schema: it has no `pinned` column.
        let options = SqliteConnectOptions::new()
            .filename(&backup)
            .read_only(true);
        let mut connection = SqliteConnection::connect_with(&options).await?;
        let columns: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('notes')")
                .fetch_all(&mut connection)
                .await?;
        assert_eq!(columns, ["text"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_failed_migration_loses_nothing_keeps_its_backup_and_can_be_retried() -> TestResult {
        let directory = DisposableDirectory::new("failed-migration")?;
        let v1 = migrator(&directory, "v1", &[(1, CREATE_NOTES)]).await?;
        let broken = migrator(&directory, "broken", &[(1, CREATE_NOTES), (2, BROKEN)]).await?;
        let fixed = migrator(&directory, "fixed", &[(1, CREATE_NOTES), (2, ADD_COLUMN)]).await?;
        let database = open(&directory.0, DATABASE, &v1).await?;
        insert_note(&database, "precious").await?;
        drop(database);

        let failed = open(&directory.0, DATABASE, &broken).await;

        assert!(
            failed.is_err(),
            "a broken migration must not open the database"
        );
        let path = directory.0.join(DATABASE);
        assert_eq!(
            notes(&path).await?,
            ["precious"],
            "the database is untouched"
        );
        assert_eq!(
            backups(&directory).len(),
            1,
            "the backup survives the failure"
        );

        let database = open(&directory.0, DATABASE, &fixed).await?;
        let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notes WHERE pinned = 0")
            .fetch_one(&database.readers)
            .await?;
        assert_eq!(rows, 1);
        Ok(())
    }

    #[tokio::test]
    async fn only_the_newest_backups_are_kept() -> TestResult {
        let directory = DisposableDirectory::new("prune")?;
        let steps: Vec<(i64, String)> = (1..=5)
            .map(|version| {
                let sql = if version == 1 {
                    CREATE_NOTES.to_owned()
                } else {
                    format!("ALTER TABLE notes ADD COLUMN extra{version} INTEGER;")
                };
                (version, sql)
            })
            .collect();
        // Upgrade one version at a time, as successive releases would.
        for upto in 1..=5 {
            let known: Vec<(i64, &str)> = steps
                .iter()
                .filter(|(version, _)| *version <= upto)
                .map(|(version, sql)| (*version, sql.as_str()))
                .collect();
            let step = migrator(&directory, &format!("upto{upto}"), &known).await?;
            open(&directory.0, DATABASE, &step).await?;
        }

        // Backups were made from v1..v4; the two newest remain.
        assert_eq!(
            backups(&directory),
            [
                format!("{DATABASE}.backup-v3"),
                format!("{DATABASE}.backup-v4")
            ]
        );
        Ok(())
    }

    #[tokio::test]
    async fn writer_preserves_durability_and_foreign_key_pragmas() -> TestResult {
        let directory = DisposableDirectory::new("writer-pragmas")?;
        let v1 = migrator(&directory, "v1", &[(1, CREATE_NOTES)]).await?;
        let database = open(&directory.0, DATABASE, &v1).await?;
        let mut writer = database.writer.lock().await;

        let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&mut *writer)
            .await?;
        let synchronous: i64 = sqlx::query_scalar("PRAGMA synchronous")
            .fetch_one(&mut *writer)
            .await?;
        let fullfsync: i64 = sqlx::query_scalar("PRAGMA fullfsync")
            .fetch_one(&mut *writer)
            .await?;
        let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(&mut *writer)
            .await?;

        assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
        assert_eq!(synchronous, 2, "synchronous must stay FULL");
        assert_eq!(fullfsync, 1, "fullfsync must stay ON");
        assert_eq!(foreign_keys, 1, "foreign_keys must stay ON");
        Ok(())
    }

    #[tokio::test]
    async fn account_readers_configure_memory_pragmas_and_stay_read_only() -> TestResult {
        let directory = DisposableDirectory::new("reader-pragmas")?;
        let v1 = migrator(&directory, "v1", &[(1, CREATE_NOTES)]).await?;
        let database = open_account(&directory.0, DATABASE, &v1).await?;

        // Acquire every connection the pool allows so we verify pool-wide setup.
        let mut connections = Vec::new();
        for _ in 0..READER_LIMIT {
            connections.push(database.readers.acquire().await?);
        }

        for connection in &mut connections {
            let cache_size: i64 = sqlx::query_scalar("PRAGMA cache_size")
                .fetch_one(&mut **connection)
                .await?;
            let temp_store: i64 = sqlx::query_scalar("PRAGMA temp_store")
                .fetch_one(&mut **connection)
                .await?;
            let mmap_size: Option<i64> = sqlx::query_scalar("PRAGMA mmap_size")
                .fetch_optional(&mut **connection)
                .await?;
            let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
                .fetch_one(&mut **connection)
                .await?;
            let synchronous: i64 = sqlx::query_scalar("PRAGMA synchronous")
                .fetch_one(&mut **connection)
                .await?;
            let fullfsync: i64 = sqlx::query_scalar("PRAGMA fullfsync")
                .fetch_one(&mut **connection)
                .await?;
            let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
                .fetch_one(&mut **connection)
                .await?;

            assert_eq!(cache_size, i64::from(ACCOUNT_READER_CACHE_SIZE_KIB));
            assert_eq!(temp_store, 2, "temp_store must be MEMORY");
            assert_eq!(mmap_size.unwrap_or(0), 0, "mmap_size must remain disabled");
            assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
            assert_eq!(synchronous, 2, "synchronous must stay FULL");
            assert_eq!(fullfsync, 1, "fullfsync must stay ON");
            assert_eq!(foreign_keys, 1, "foreign_keys must stay ON");

            let write_attempt = sqlx::query("INSERT INTO notes (text) VALUES ('forbidden')")
                .execute(&mut **connection)
                .await;
            assert!(
                write_attempt.is_err(),
                "reader connections must reject writes"
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn shared_open_keeps_default_reader_memory_policy() -> TestResult {
        let directory = DisposableDirectory::new("shared-reader-pragmas")?;
        let v1 = migrator(&directory, "v1", &[(1, CREATE_NOTES)]).await?;
        let database = open(&directory.0, DATABASE, &v1).await?;

        let cache_size: i64 = sqlx::query_scalar("PRAGMA cache_size")
            .fetch_one(&database.readers)
            .await?;
        let temp_store: i64 = sqlx::query_scalar("PRAGMA temp_store")
            .fetch_one(&database.readers)
            .await?;

        assert_ne!(
            cache_size,
            i64::from(ACCOUNT_READER_CACHE_SIZE_KIB),
            "shared databases must not inherit the per-account 16 MiB reader cache"
        );
        assert_eq!(
            temp_store, 0,
            "shared databases keep SQLite's default temp_store"
        );
        Ok(())
    }
}
