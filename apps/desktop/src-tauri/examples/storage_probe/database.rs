//! Evaluation-only persistence. No application storage is opened by this module.
use std::{path::Path, time::Duration};

use sqlx::{
    Connection, SqliteConnection,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};

pub struct Database {
    writer: SqliteConnection,
    readers: sqlx::SqlitePool,
}

impl Database {
    pub async fn open(path: &Path) -> Result<Self, sqlx::Error> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full)
            .pragma("fullfsync", "ON")
            .busy_timeout(Duration::from_secs(2));
        let mut writer = SqliteConnection::connect_with(&options).await?;
        sqlx::migrate!("examples/storage_probe/migrations")
            .run(&mut writer)
            .await
            .map_err(|error| sqlx::Error::Migrate(Box::new(error)))?;
        let readers = SqlitePoolOptions::new()
            .max_connections(2)
            .connect_with(options.create_if_missing(false).read_only(true))
            .await?;
        Ok(Self { writer, readers })
    }

    pub fn readers(&self) -> sqlx::SqlitePool {
        self.readers.clone()
    }

    pub async fn engine_version(&mut self) -> Result<String, sqlx::Error> {
        sqlx::query_scalar!("SELECT sqlite_version() AS \"version!: String\"")
            .fetch_one(&mut self.writer)
            .await
    }

    pub async fn import_batch(&mut self, start: i64, count: i64) -> Result<(), sqlx::Error> {
        // Generate payloads before taking SQLite's write lock. Include uneven body
        // sizes and code/address tokens; all content is explicitly synthetic.
        let messages: Vec<_> = (start..start + count)
            .map(|id| {
                let repetitions = if id % 97 == 0 { 1024 } else { 16 };
                let body =
                    "synthetic rust Result account_id alice@example.invalid\n".repeat(repetitions);
                (id, body)
            })
            .collect();
        let mut transaction = self.writer.begin().await?;
        for (id, body) in messages {
            let thread_id = id / 100;
            let original = body.as_bytes();
            sqlx::query!(
                "INSERT INTO probe_messages(id, thread_id, sender, subject, body, original)
                 VALUES (?, ?, 'alice@example.invalid', 'Synthetic Rust update', ?, ?)",
                id,
                thread_id,
                body,
                original
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await
    }

    pub async fn save_draft(&mut self, body: &str) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "INSERT INTO probe_drafts(id, body) VALUES (1, ?)
             ON CONFLICT(id) DO UPDATE SET body = excluded.body",
            body
        )
        .execute(&mut self.writer)
        .await?;
        Ok(())
    }

    pub async fn close(self) -> Result<(), sqlx::Error> {
        self.readers.close().await;
        self.writer.close().await
    }
}

pub async fn foreground_read(readers: &sqlx::SqlitePool) -> Result<(), sqlx::Error> {
    let page = sqlx::query!(
        "SELECT id, subject FROM probe_messages WHERE mailbox = 'inbox' ORDER BY id DESC LIMIT 50"
    )
    .fetch_all(readers)
    .await?;
    let results =
        sqlx::query!("SELECT rowid FROM message_search WHERE message_search MATCH 'rust' LIMIT 50")
            .fetch_all(readers)
            .await?;
    // Force consumption without writing synthetic mail to diagnostics.
    std::hint::black_box((page, results));
    Ok(())
}
