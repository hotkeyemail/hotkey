mod common;

use std::sync::Arc;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, profile, synthetic_message};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Engine, MailboxId, NewMessage, PageRequest, SignalKind, SyncSettings, ThreadId,
};

const ACCOUNT: AccountId = AccountId(1);
const INBOX: MailboxId = MailboxId(1);

fn message(index: u32, thread: &str, received_at: i64, body: &str) -> NewMessage {
    NewMessage {
        received_at,
        body: body.into(),
        provider_thread: Some(thread.into()),
        ..synthetic_message(index, "Signals", &[INBOX])
    }
}

async fn thread_of(
    engine: &Engine,
    message: hotkey_engine::MessageId,
) -> Result<ThreadId, hotkey_engine::Error> {
    Ok(engine.message(ACCOUNT, message).await?.thread_id)
}

#[tokio::test]
async fn a_complete_message_records_its_signals_with_its_body() -> TestResult {
    let test = TestEngine::new().with_account(1, "Signals", 0).await?;
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[
                message(1, "with-code", 10, "Your verification code is 482913."),
                message(2, "without-code", 10, "Lunch on Friday?"),
            ],
        )
        .await?;
    let found = test
        .engine
        .thread_signals(ACCOUNT, thread_of(&test.engine, ids[0]).await?)
        .await?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, SignalKind::VerificationCode);
    assert_eq!(found[0].value, "482913");
    assert_eq!(found[0].confidence, 90);
    assert!(
        test.engine
            .thread_signals(ACCOUNT, thread_of(&test.engine, ids[1]).await?)
            .await?
            .is_empty()
    );
    assert!(
        test.engine
            .thread_signals(ACCOUNT, ThreadId(9_999))
            .await?
            .is_empty()
    );
    Ok(())
}

#[tokio::test]
async fn only_the_newest_message_of_a_thread_counts() -> TestResult {
    let test = TestEngine::new().with_account(1, "Signals", 0).await?;
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[
                message(1, "same", 10, "Your code is 111111."),
                message(2, "same", 20, "Thanks, that worked."),
                message(3, "other", 10, "Thanks."),
                message(4, "other", 20, "Your code is 222222."),
            ],
        )
        .await?;
    let engine = &test.engine;
    assert!(
        engine
            .thread_signals(ACCOUNT, thread_of(engine, ids[0]).await?)
            .await?
            .is_empty()
    );
    let newest = engine
        .thread_signals(ACCOUNT, thread_of(engine, ids[2]).await?)
        .await?;
    assert_eq!(newest.len(), 1);
    assert_eq!(newest[0].value, "222222");
    Ok(())
}

#[tokio::test]
async fn a_body_downloaded_by_sync_is_analyzed_and_survives_a_restart() -> TestResult {
    let test = TestEngine::new();
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("coded", "Sign in", 10);
    provider.set_raw(
        "coded",
        b"From: sender@example.test\r\nSubject: Sign in\r\n\r\nYour verification code is 482913.\r\n"
            .to_vec(),
    );
    test.engine
        .open_account(ACCOUNT, profile("Signals", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;
    let id = test
        .engine
        .inbox(ACCOUNT, PageRequest::newest(10)?)
        .await?
        .messages[0]
        .id;
    let thread = thread_of(&test.engine, id).await?;
    let found = test.engine.thread_signals(ACCOUNT, thread).await?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].value, "482913");

    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(ACCOUNT, profile("Signals", provider.capabilities()))
        .await?;
    assert_eq!(reopened.thread_signals(ACCOUNT, thread).await?, found);
    Ok(())
}

#[tokio::test]
async fn a_meeting_link_is_recorded_with_the_body_and_ranked_with_the_other_signals() -> TestResult
{
    let test = TestEngine::new().with_account(1, "Signals", 0).await?;
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[message(
                1,
                "meeting",
                10,
                "Join https://zoom.us/j/81234567890?pwd=abc. Your code is 482913.",
            )],
        )
        .await?;
    let found = test
        .engine
        .thread_signals(ACCOUNT, thread_of(&test.engine, ids[0]).await?)
        .await?;
    let kinds: Vec<SignalKind> = found.iter().map(|signal| signal.kind).collect();
    assert_eq!(
        kinds,
        [SignalKind::VerificationCode, SignalKind::MeetingLink]
    );
    assert_eq!(found[1].value, "https://zoom.us/j/81234567890?pwd=abc");
    Ok(())
}

#[tokio::test]
async fn a_date_is_recorded_with_the_body_and_survives_reading_it_back() -> TestResult {
    let test = TestEngine::new().with_account(1, "Signals", 0).await?;
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[message(1, "dated", 10, "Please reply by December 3, 2026.")],
        )
        .await?;
    let found = test
        .engine
        .thread_signals(ACCOUNT, thread_of(&test.engine, ids[0]).await?)
        .await?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, SignalKind::Date);
    assert_eq!(found[0].value, "2026-12-03");
    assert_eq!(found[0].evidence, "by December 3, 2026");
    Ok(())
}
