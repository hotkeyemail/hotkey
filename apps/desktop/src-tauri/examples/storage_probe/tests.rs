use std::path::PathBuf;

use super::database::{Database, foreground_read};

/// A uniquely named directory removed on drop, so failed assertions still clean up.
struct DisposableDirectory(PathBuf);

impl DisposableDirectory {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "hotkey-storage-probe-{label}-{}",
            std::process::id()
        ));
        std::fs::create_dir(&path).expect("test directory is unique per process and label");
        Self(path)
    }

    fn database_path(&self) -> PathBuf {
        self.0.join("account.sqlite")
    }
}

impl Drop for DisposableDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn links_the_sqlite_engine_with_the_wal_reset_fix() {
    let directory = DisposableDirectory::new("version");
    let mut database = Database::open(&directory.database_path()).await.unwrap();

    let version = database.engine_version().await.unwrap();

    assert_eq!(version, "3.51.3");
    database.close().await.unwrap();
}

#[tokio::test]
async fn imported_messages_are_visible_to_paging_and_full_text_search() {
    let directory = DisposableDirectory::new("search");
    let mut database = Database::open(&directory.database_path()).await.unwrap();
    database.import_batch(0, 100).await.unwrap();

    let readers = database.readers();
    foreground_read(&readers).await.unwrap();

    let matches: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM message_search WHERE message_search MATCH 'account_id'",
    )
    .fetch_one(&readers)
    .await
    .unwrap();
    assert_eq!(matches, 100);
    database.close().await.unwrap();
}

#[tokio::test]
async fn saving_a_draft_twice_keeps_only_the_latest_body() {
    let directory = DisposableDirectory::new("draft");
    let mut database = Database::open(&directory.database_path()).await.unwrap();

    database.save_draft("first").await.unwrap();
    database.save_draft("second").await.unwrap();

    let stored: Vec<String> = sqlx::query_scalar("SELECT body FROM probe_drafts")
        .fetch_all(&database.readers())
        .await
        .unwrap();
    assert_eq!(stored, ["second"]);
    database.close().await.unwrap();
}

#[tokio::test]
async fn reader_connections_cannot_write() {
    let directory = DisposableDirectory::new("readonly");
    let database = Database::open(&directory.database_path()).await.unwrap();

    let attempt = sqlx::query("INSERT INTO probe_drafts(id, body) VALUES (2, 'rejected')")
        .execute(&database.readers())
        .await;

    assert!(attempt.is_err());
    database.close().await.unwrap();
}
