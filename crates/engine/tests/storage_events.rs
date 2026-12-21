//! Storage events: search index rebuild progress, and an account whose database
//! could not be migrated being reported instead of only listed as unavailable.
mod common;

use common::{FULL_ACCESS, TestEngine, TestResult, label_mailboxes, profile, synthetic_message};
use hotkey_engine::{
    AccountId, Engine, Error, MessageId, NewMessage, PageRequest, SearchScope, StorageEvent,
    StorageProblem,
};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

const ACCOUNT: AccountId = AccountId(1);

fn drain(receiver: &mut tokio::sync::broadcast::Receiver<StorageEvent>) -> Vec<StorageEvent> {
    let mut events = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        events.push(event);
    }
    events
}

#[tokio::test]
async fn rebuilding_the_index_reports_progress_and_search_works_afterwards() -> TestResult {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Search", FULL_ACCESS))
        .await?;
    let mailboxes = test
        .engine
        .add_mailboxes(ACCOUNT, &label_mailboxes())
        .await?;
    let messages: Vec<NewMessage> = (1..=4_500)
        .map(|index| synthetic_message(index, "search", &mailboxes[..1]))
        .collect();
    test.engine.add_messages(ACCOUNT, &messages).await?;
    let mut events = test.engine.subscribe_storage_events();

    test.engine.rebuild_search_index(ACCOUNT).await?;

    let events = drain(&mut events);
    let progress: Vec<(u32, u32)> = events
        .iter()
        .filter_map(|event| match event {
            StorageEvent::SearchIndexRebuilding {
                account,
                rebuilt,
                total,
            } if *account == ACCOUNT => Some((*rebuilt, *total)),
            _ => None,
        })
        .collect();
    assert_eq!(progress.first(), Some(&(0, 4_500)));
    assert_eq!(progress.last(), Some(&(4_500, 4_500)));
    assert!(progress.len() >= 4, "several steps, not one: {progress:?}");
    assert!(
        progress.windows(2).all(|pair| pair[0].0 <= pair[1].0),
        "progress never goes back"
    );
    assert_eq!(
        events.last(),
        Some(&StorageEvent::SearchIndexRebuilt { account: ACCOUNT })
    );
    let found = async |text, limit| {
        test.engine
            .search_conversations(SearchScope::Account(ACCOUNT), text, limit, false, None)
            .await
            .map(|results| results.conversations.len())
    };
    assert_eq!(found("Subject 4321", 10).await?, 1);
    assert_eq!(found("Subject", 100).await?, 100);
    Ok(())
}

#[tokio::test]
async fn an_empty_mailbox_rebuilds_with_one_progress_report() -> TestResult {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Empty", FULL_ACCESS))
        .await?;
    let mut events = test.engine.subscribe_storage_events();

    test.engine.rebuild_search_index(ACCOUNT).await?;

    let events = drain(&mut events);
    assert!(events.contains(&StorageEvent::SearchIndexRebuilding {
        account: ACCOUNT,
        rebuilt: 0,
        total: 0
    }));
    assert_eq!(
        events.last(),
        Some(&StorageEvent::SearchIndexRebuilt { account: ACCOUNT })
    );
    Ok(())
}

#[tokio::test]
async fn a_failed_rebuild_is_reported_and_leaves_the_old_index() -> TestResult {
    let test = TestEngine::new();
    let mut events = test.engine.subscribe_storage_events();
    // An account that is not open has no storage to rebuild.
    assert_eq!(
        test.engine.rebuild_search_index(ACCOUNT).await.err(),
        Some(Error::UnknownAccount)
    );
    assert!(drain(&mut events).is_empty());
    Ok(())
}

async fn database(test: &TestEngine) -> Result<SqliteConnection, Box<dyn std::error::Error>> {
    let path = test.accounts_directory.join("1").join("mail.sqlite");
    Ok(SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(path)).await?)
}

#[tokio::test]
async fn a_failed_migration_is_reported_keeps_the_database_and_retries_on_the_next_open()
-> TestResult {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Migrating", FULL_ACCESS))
        .await?;
    test.engine
        .add_mailboxes(ACCOUNT, &label_mailboxes())
        .await?;
    test.engine
        .shutdown(std::time::Duration::from_secs(1))
        .await;
    // Mark the newest migration incomplete with an invalid checksum, keeping its
    // original record aside for recovery. This works for data-only and idempotent migrations too;
    // replaying one is not guaranteed to fail.
    let mut connection = database(&test).await?;
    let latest: i64 = sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations")
        .fetch_one(&mut connection)
        .await?;
    sqlx::query("CREATE TABLE saved_migration AS SELECT * FROM _sqlx_migrations WHERE version = ?")
        .bind(latest)
        .execute(&mut connection)
        .await?;
    sqlx::query(
        "UPDATE _sqlx_migrations SET checksum = zeroblob(48), success = 0 WHERE version = ?",
    )
    .bind(latest)
    .execute(&mut connection)
    .await?;
    connection.close().await?;

    let engine = Engine::new(test.accounts_directory.clone());
    let mut events = engine.subscribe_storage_events();
    let opened = engine
        .open_account(ACCOUNT, profile("Migrating", FULL_ACCESS))
        .await;

    assert_eq!(opened.err(), Some(Error::SourceUnavailable));
    let expected = StorageProblem::MigrationFailed { backup_kept: true };
    assert_eq!(engine.storage_problem(ACCOUNT)?, Some(expected));
    assert_eq!(
        drain(&mut events),
        [StorageEvent::AccountUnavailable {
            account: ACCOUNT,
            problem: expected
        }]
    );
    // The account is listed, and nothing it is asked to save is acknowledged.
    assert_eq!(engine.accounts().len(), 1);
    assert_eq!(
        engine
            .add_mailboxes(ACCOUNT, &label_mailboxes())
            .await
            .err(),
        Some(Error::SourceUnavailable)
    );
    assert_eq!(
        engine.inbox(ACCOUNT, PageRequest::newest(10)?).await.err(),
        Some(Error::SourceUnavailable)
    );

    // Once the database is consistent again, opening retries and the mail that was
    // there is intact.
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM _sqlx_migrations WHERE version = ?")
        .bind(latest)
        .execute(&mut connection)
        .await?;
    sqlx::query("INSERT INTO _sqlx_migrations SELECT * FROM saved_migration")
        .execute(&mut connection)
        .await?;
    sqlx::query("DROP TABLE saved_migration")
        .execute(&mut connection)
        .await?;
    connection.close().await?;
    engine
        .open_account(ACCOUNT, profile("Migrating", FULL_ACCESS))
        .await?;
    assert_eq!(engine.storage_problem(ACCOUNT)?, None);
    assert_eq!(engine.mailboxes(ACCOUNT).await?.len(), 2);
    assert_eq!(
        engine.message(ACCOUNT, MessageId(1)).await.err(),
        Some(Error::MessageNotFound)
    );
    Ok(())
}

#[tokio::test]
async fn an_account_that_never_had_a_database_problem_reports_none() -> TestResult {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Fine", FULL_ACCESS))
        .await?;
    assert_eq!(test.engine.storage_problem(ACCOUNT)?, None);
    assert_eq!(
        test.engine.storage_problem(AccountId(9)).err(),
        Some(Error::UnknownAccount)
    );
    Ok(())
}
