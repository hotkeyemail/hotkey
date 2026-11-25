mod common;

use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, profile, synthetic_message};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{AccountId, Engine, MailboxId, MessageId, NewMessage, ThreadId};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

const ACCOUNT: AccountId = AccountId(1);
const INBOX: MailboxId = MailboxId(1);
const MESSAGES: u32 = 70;

fn coded(index: u32) -> NewMessage {
    NewMessage {
        body: format!("Your verification code is {}.", 100_000 + index),
        provider_thread: Some(format!("thread-{index}")),
        ..synthetic_message(index, "Backfill", &[INBOX])
    }
}

async fn database(test: &TestEngine) -> Result<SqliteConnection, Box<dyn std::error::Error>> {
    let path = test.accounts_directory.join("1").join("mail.sqlite");
    Ok(SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(path)).await?)
}

async fn stop_original(test: &TestEngine) {
    test.engine.shutdown(Duration::from_secs(2)).await;
}

async fn all_runs(connection: &mut SqliteConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM message_signal_runs")
        .fetch_one(connection)
        .await
}

async fn versioned_runs(connection: &mut SqliteConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM message_signal_runs WHERE extractor_version > 0")
        .fetch_one(connection)
        .await
}

async fn threads_of(
    engine: &Engine,
    ids: &[MessageId],
) -> Result<Vec<ThreadId>, hotkey_engine::Error> {
    let mut threads = Vec::new();
    for id in ids {
        threads.push(engine.message(ACCOUNT, *id).await?.thread_id);
    }
    Ok(threads)
}

async fn coded_count(engine: &Engine, threads: &[ThreadId]) -> Result<usize, hotkey_engine::Error> {
    let mut count = 0;
    for thread in threads {
        count += usize::from(!engine.thread_signals(ACCOUNT, *thread).await?.is_empty());
    }
    Ok(count)
}

async fn reopen(
    test: &TestEngine,
    provider: &Arc<FakeProvider>,
) -> Result<Engine, Box<dyn std::error::Error>> {
    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(ACCOUNT, profile("Backfill", provider.capabilities()))
        .await?;
    Ok(reopened)
}

async fn revision_within(
    changes: &tokio::sync::watch::Receiver<std::collections::BTreeMap<AccountId, u64>>,
) -> u64 {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let revision = changes.borrow().get(&ACCOUNT).copied().unwrap_or(0);
        if revision > 0 || tokio::time::Instant::now() >= deadline {
            return revision;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn analyzed_within(
    engine: &Engine,
    threads: &[ThreadId],
    expected: usize,
) -> Result<bool, hotkey_engine::Error> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while tokio::time::Instant::now() < deadline {
        if coded_count(engine, threads).await? == expected {
            return Ok(true);
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    Ok(false)
}

async fn setup()
-> Result<(TestEngine, Arc<FakeProvider>, Vec<ThreadId>), Box<dyn std::error::Error>> {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let test = TestEngine::new().with_account(1, "Backfill", 0).await?;
    let messages: Vec<NewMessage> = (1..=MESSAGES).map(coded).collect();
    let ids = test.engine.add_messages(ACCOUNT, &messages).await?;
    let threads = threads_of(&test.engine, &ids).await?;
    Ok((test, provider, threads))
}

#[tokio::test]
async fn mail_stored_before_signals_existed_is_analyzed_in_bounded_steps() -> TestResult {
    let (test, provider, threads) = setup().await?;
    assert_eq!(coded_count(&test.engine, &threads).await?, threads.len());
    stop_original(&test).await;
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs")
        .execute(&mut connection)
        .await?;
    assert_eq!(versioned_runs(&mut connection).await?, 0);

    let reopened = reopen(&test, &provider).await?;

    assert!(analyzed_within(&reopened, &threads, threads.len()).await?);
    let remaining: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messages WHERE body_complete = 1 AND message_id NOT IN
         (SELECT message_id FROM message_signal_runs)",
    )
    .fetch_one(&mut connection)
    .await?;
    assert_eq!(remaining, 0);
    Ok(())
}

#[tokio::test]
async fn signals_from_an_older_extractor_are_recomputed() -> TestResult {
    let (test, provider, threads) = setup().await?;
    stop_original(&test).await;
    let mut connection = database(&test).await?;
    sqlx::query("UPDATE message_signal_runs SET extractor_version = 0")
        .execute(&mut connection)
        .await?;
    assert_eq!(versioned_runs(&mut connection).await?, 0);

    let reopened = reopen(&test, &provider).await?;

    assert!(analyzed_within(&reopened, &threads, threads.len()).await?);
    Ok(())
}

#[tokio::test]
async fn a_message_without_a_body_is_left_alone_until_its_body_arrives() -> TestResult {
    let (test, provider, threads) = setup().await?;
    stop_original(&test).await;
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs")
        .execute(&mut connection)
        .await?;
    sqlx::query("UPDATE messages SET body_complete = 0 WHERE message_id = 1")
        .execute(&mut connection)
        .await?;

    let reopened = reopen(&test, &provider).await?;

    assert!(analyzed_within(&reopened, &threads, threads.len() - 1).await?);
    let analyzed: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM message_signal_runs WHERE message_id = 1")
            .fetch_one(&mut connection)
            .await?;
    assert_eq!(analyzed, 0);
    Ok(())
}

#[tokio::test]
async fn a_mailbox_larger_than_one_window_is_analyzed_across_windows() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let test = TestEngine::new().with_account(1, "Backfill", 0).await?;
    let messages: Vec<NewMessage> = (1..=1_100).map(coded).collect();
    let ids = test.engine.add_messages(ACCOUNT, &messages).await?;
    let threads = threads_of(&test.engine, &ids).await?;
    stop_original(&test).await;
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs")
        .execute(&mut connection)
        .await?;

    let reopened = reopen(&test, &provider).await?;

    assert!(analyzed_within(&reopened, &threads, threads.len()).await?);
    Ok(())
}

#[tokio::test]
async fn an_empty_newest_window_advances_to_older_mail_instead_of_ending() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let test = TestEngine::new().with_account(1, "Backfill", 0).await?;
    let messages: Vec<NewMessage> = (1..=1_100).map(coded).collect();
    let ids = test.engine.add_messages(ACCOUNT, &messages).await?;
    let threads = threads_of(&test.engine, &ids).await?;
    stop_original(&test).await;
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs WHERE message_id <= 76")
        .execute(&mut connection)
        .await?;
    assert_eq!(
        all_runs(&mut connection).await?,
        i64::try_from(threads.len() - 76)?
    );

    let reopened = reopen(&test, &provider).await?;

    assert!(analyzed_within(&reopened, &threads, threads.len()).await?);
    Ok(())
}

#[tokio::test]
async fn finishing_the_analysis_tells_listeners_once_so_open_conversations_refetch() -> TestResult {
    let (test, provider, threads) = setup().await?;
    stop_original(&test).await;
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs")
        .execute(&mut connection)
        .await?;
    let reopened = Engine::new(test.accounts_directory.clone());
    let changes = reopened.subscribe_mail_changes();
    reopened
        .open_account(ACCOUNT, profile("Backfill", provider.capabilities()))
        .await?;

    assert!(analyzed_within(&reopened, &threads, threads.len()).await?);
    assert_eq!(revision_within(&changes).await, 1);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(changes.borrow().get(&ACCOUNT).copied().unwrap_or(0), 1);
    Ok(())
}

#[tokio::test]
async fn removing_an_account_or_shutting_down_stops_the_analysis_promptly() -> TestResult {
    let (test, provider, _threads) = setup().await?;
    stop_original(&test).await;
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs")
        .execute(&mut connection)
        .await?;

    let removed = reopen(&test, &provider).await?;
    tokio::time::timeout(Duration::from_secs(5), removed.remove_account(ACCOUNT)).await??;

    let (test, provider, _threads) = setup().await?;
    stop_original(&test).await;
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs")
        .execute(&mut connection)
        .await?;
    let closing = reopen(&test, &provider).await?;
    tokio::time::timeout(
        Duration::from_secs(5),
        closing.shutdown(Duration::from_secs(2)),
    )
    .await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_tiny_analysis_that_finishes_at_once_still_announces_itself() -> TestResult {
    for _ in 0..8 {
        let provider = Arc::new(FakeProvider::new(Shape::Labels));
        let test = TestEngine::new().with_account(1, "Backfill", 0).await?;
        let messages: Vec<NewMessage> = (1..=3).map(coded).collect();
        let ids = test.engine.add_messages(ACCOUNT, &messages).await?;
        let threads = threads_of(&test.engine, &ids).await?;
        stop_original(&test).await;
        let mut connection = database(&test).await?;
        sqlx::query("DELETE FROM message_signal_runs")
            .execute(&mut connection)
            .await?;
        let reopened = Engine::new(test.accounts_directory.clone());
        let changes = reopened.subscribe_mail_changes();
        reopened
            .open_account(ACCOUNT, profile("Backfill", provider.capabilities()))
            .await?;

        assert!(analyzed_within(&reopened, &threads, threads.len()).await?);
        assert_eq!(revision_within(&changes).await, 1);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(changes.borrow().get(&ACCOUNT).copied().unwrap_or(0), 1);
    }
    Ok(())
}
