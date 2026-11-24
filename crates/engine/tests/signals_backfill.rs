mod common;

use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, synthetic_message};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Engine, MailboxId, MessageId, NewMessage, SyncEvent, SyncSettings, ThreadId,
};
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

async fn run_worker(test: &TestEngine, provider: &Arc<FakeProvider>) -> TestResult {
    let observer = Arc::new(|_: AccountId, _: SyncEvent| {});
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(provider) as Arc<dyn MailProvider>,
            SyncSettings::default(),
            observer,
        )
        .await?;
    Ok(())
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
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs")
        .execute(&mut connection)
        .await?;
    assert_eq!(coded_count(&test.engine, &threads).await?, 0);

    run_worker(&test, &provider).await?;

    assert!(analyzed_within(&test.engine, &threads, threads.len()).await?);
    test.engine.stop_sync(ACCOUNT).await;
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
    let mut connection = database(&test).await?;
    sqlx::query("UPDATE message_signal_runs SET extractor_version = 0")
        .execute(&mut connection)
        .await?;
    assert_eq!(coded_count(&test.engine, &threads).await?, 0);

    run_worker(&test, &provider).await?;

    assert!(analyzed_within(&test.engine, &threads, threads.len()).await?);
    test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn a_message_without_a_body_is_left_alone_until_its_body_arrives() -> TestResult {
    let (test, provider, threads) = setup().await?;
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs")
        .execute(&mut connection)
        .await?;
    sqlx::query("UPDATE messages SET body_complete = 0 WHERE message_id = 1")
        .execute(&mut connection)
        .await?;

    run_worker(&test, &provider).await?;

    assert!(analyzed_within(&test.engine, &threads, threads.len() - 1).await?);
    test.engine.stop_sync(ACCOUNT).await;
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
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs")
        .execute(&mut connection)
        .await?;

    run_worker(&test, &provider).await?;

    assert!(analyzed_within(&test.engine, &threads, threads.len()).await?);
    test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn an_empty_newest_window_advances_to_older_mail_instead_of_ending() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let test = TestEngine::new().with_account(1, "Backfill", 0).await?;
    let messages: Vec<NewMessage> = (1..=1_100).map(coded).collect();
    let ids = test.engine.add_messages(ACCOUNT, &messages).await?;
    let threads = threads_of(&test.engine, &ids).await?;
    let mut connection = database(&test).await?;
    sqlx::query("DELETE FROM message_signal_runs WHERE message_id <= 76")
        .execute(&mut connection)
        .await?;
    assert_eq!(
        coded_count(&test.engine, &threads).await?,
        threads.len() - 76
    );

    run_worker(&test, &provider).await?;

    assert!(analyzed_within(&test.engine, &threads, threads.len()).await?);
    test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}
