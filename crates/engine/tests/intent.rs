mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{TestEngine, TestResult, synthetic_message};
use hotkey_ai::Ai;
use hotkey_ai::fake::{FakeBackend, Step};
use hotkey_engine::{
    AccountId, Engine, Intelligence, IntentAction, IntentReading, MailboxId, NewMessage, ThreadId,
};

const ACCOUNT: AccountId = AccountId(1);
const INBOX: MailboxId = MailboxId(1);

fn intelligence(backend: &FakeBackend, fingerprint: &str) -> Intelligence {
    Intelligence::new(
        Ai::new(Arc::new(backend.clone()), Duration::from_secs(5)),
        fingerprint,
    )
}

async fn thread_with(
    engine: &Engine,
    index: u32,
    body: &str,
) -> Result<ThreadId, hotkey_engine::Error> {
    let message = NewMessage {
        received_at: 10,
        body: body.into(),
        provider_thread: Some(format!("thread-{index}")),
        ..synthetic_message(index, "Intent", &[INBOX])
    };
    let ids = engine.add_messages(ACCOUNT, &[message]).await?;
    Ok(engine.message(ACCOUNT, ids[0]).await?.thread_id)
}

async fn intent_of(
    engine: &Engine,
    thread: ThreadId,
) -> Result<Option<hotkey_engine::ThreadIntent>, hotkey_engine::Error> {
    for _ in 0..60 {
        if let Some(intent) = engine.thread_intent(ACCOUNT, thread).await?.intent() {
            return Ok(Some(intent));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Ok(None)
}

#[tokio::test]
async fn a_link_intent_resolves_its_link_from_the_message() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(
        &test.engine,
        1,
        "Confirm your email: https://accounts.example.com/confirm?t=1\nThanks",
    )
    .await?;
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"open_link","phrase":"Confirm your email"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;

    test.engine.analyze_thread(ACCOUNT, thread)?;
    let intent = intent_of(&test.engine, thread).await?.expect("an intent");

    assert_eq!(
        intent.action,
        IntentAction::OpenLink("https://accounts.example.com/confirm?t=1".into())
    );
    assert_eq!(intent.evidence, "Confirm your email");
    Ok(())
}

#[tokio::test]
async fn a_link_intent_without_a_safe_link_gives_nothing() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(&test.engine, 1, "Open http://192.168.1.1/admin to sign in").await?;
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"open_link","phrase":"to sign in"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;

    test.engine.analyze_thread(ACCOUNT, thread)?;
    tokio::time::sleep(Duration::from_millis(900)).await;

    assert_eq!(backend.completed(), 1);
    assert!(
        test.engine
            .thread_intent(ACCOUNT, thread)
            .await?
            .intent()
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn judgment_intents_need_no_payload() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(&test.engine, 1, "Can you send me the contract by Friday?").await?;
    let backend = FakeBackend::new();
    backend
        .push_output(r#"{"intent":"remind_to_reply","phrase":"send me the contract by Friday"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;

    test.engine.analyze_thread(ACCOUNT, thread)?;

    let intent = intent_of(&test.engine, thread).await?.expect("an intent");
    assert_eq!(intent.action, IntentAction::RemindToReply);
    Ok(())
}

#[tokio::test]
async fn a_phrase_not_in_the_message_is_dropped() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(&test.engine, 1, "Lunch moved to noon").await?;
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"forward","phrase":"forward this to finance"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;

    test.engine.analyze_thread(ACCOUNT, thread)?;
    tokio::time::sleep(Duration::from_millis(900)).await;

    assert_eq!(backend.completed(), 1);
    assert!(
        test.engine
            .thread_intent(ACCOUNT, thread)
            .await?
            .intent()
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn a_cached_reading_is_not_asked_again_until_the_model_changes() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(&test.engine, 1, "Can you review this today?").await?;
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"remind_to_reply","phrase":"review this today"}"#);
    backend.push_output(r#"{"intent":"remind_to_reply","phrase":"review this today"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:one")))
        .await?;
    test.engine.analyze_thread(ACCOUNT, thread)?;
    intent_of(&test.engine, thread).await?.expect("an intent");

    test.engine.analyze_thread(ACCOUNT, thread)?;
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(backend.requests().len(), 1);

    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:two")))
        .await?;
    assert!(
        test.engine
            .thread_intent(ACCOUNT, thread)
            .await?
            .intent()
            .is_none()
    );
    test.engine.analyze_thread(ACCOUNT, thread)?;
    intent_of(&test.engine, thread).await?.expect("recomputed");
    assert_eq!(backend.requests().len(), 2);
    Ok(())
}

#[tokio::test]
async fn turning_the_model_off_deletes_what_it_read() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(&test.engine, 1, "Can you review this today?").await?;
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"remind_to_reply","phrase":"review this today"}"#);
    let on = intelligence(&backend, "fake:model");
    test.engine.set_intelligence(Some(on.clone())).await?;
    test.engine.analyze_thread(ACCOUNT, thread)?;
    intent_of(&test.engine, thread).await?.expect("an intent");

    test.engine.set_intelligence(None).await?;
    test.engine.set_intelligence(Some(on)).await?;

    assert!(
        test.engine
            .thread_intent(ACCOUNT, thread)
            .await?
            .intent()
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn moving_focus_before_analysis_starts_reads_only_the_latest_message() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let first = thread_with(&test.engine, 1, "Can you review this today?").await?;
    let second = thread_with(&test.engine, 2, "Please sign the form tomorrow").await?;
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"remind_to_reply","phrase":"sign the form tomorrow"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;

    test.engine.analyze_thread(ACCOUNT, first)?;
    test.engine.analyze_thread(ACCOUNT, second)?;

    assert!(settle(&test.engine, second).await?.intent().is_some());
    let requests = backend.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].input.contains("Please sign the form tomorrow"));
    Ok(())
}

#[tokio::test]
async fn a_newer_request_cancels_the_running_one() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let first = thread_with(&test.engine, 1, "Can you review this today?").await?;
    let second = thread_with(&test.engine, 2, "Please sign the form tomorrow").await?;
    let backend = FakeBackend::new();
    backend.push(Step::Hang);
    backend.push_output(r#"{"intent":"remind_to_reply","phrase":"sign the form tomorrow"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;

    test.engine.analyze_thread(ACCOUNT, first)?;
    tokio::time::sleep(Duration::from_millis(600)).await;
    test.engine.analyze_thread(ACCOUNT, second)?;

    intent_of(&test.engine, second).await?.expect("an intent");
    assert_eq!(backend.cancelled(), 1);
    assert!(
        test.engine
            .thread_intent(ACCOUNT, first)
            .await?
            .intent()
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn a_code_intent_uses_the_detected_code_and_never_the_models_text() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(&test.engine, 1, "Your verification code is 482913.").await?;
    let plain = thread_with(&test.engine, 2, "Your sign in word is plum.").await?;
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"copy_code","phrase":"verification code is 482913"}"#);
    backend.push_output(r#"{"intent":"copy_code","phrase":"sign in word is plum"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;

    test.engine.analyze_thread(ACCOUNT, thread)?;
    let intent = intent_of(&test.engine, thread).await?.expect("an intent");
    test.engine.analyze_thread(ACCOUNT, plain)?;
    tokio::time::sleep(Duration::from_millis(900)).await;

    assert_eq!(intent.action, IntentAction::CopyCode("482913".into()));
    assert!(
        test.engine
            .thread_intent(ACCOUNT, plain)
            .await?
            .intent()
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn a_message_is_pending_until_the_model_settles_and_a_failure_settles_it_empty() -> TestResult
{
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(&test.engine, 1, "Can you review this today?").await?;
    assert_eq!(
        test.engine.thread_intent(ACCOUNT, thread).await?,
        IntentReading::Off
    );
    let backend = FakeBackend::new();
    backend.push(Step::Fail(hotkey_ai::BackendFailure::Refused));
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;
    assert_eq!(
        test.engine.thread_intent(ACCOUNT, thread).await?,
        IntentReading::Pending
    );

    test.engine.analyze_thread(ACCOUNT, thread)?;
    for _ in 0..60 {
        if test.engine.thread_intent(ACCOUNT, thread).await? != IntentReading::Pending {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    assert_eq!(
        test.engine.thread_intent(ACCOUNT, thread).await?,
        IntentReading::Settled(None)
    );
    Ok(())
}

#[tokio::test]
async fn giving_the_same_model_again_keeps_the_running_read() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(&test.engine, 1, "Can you review this today?").await?;
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"remind_to_reply","phrase":"review this today"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;
    test.engine.analyze_thread(ACCOUNT, thread)?;

    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;

    intent_of(&test.engine, thread).await?.expect("an intent");
    assert_eq!(backend.cancelled(), 0);
    Ok(())
}

async fn settle(engine: &Engine, thread: ThreadId) -> Result<IntentReading, hotkey_engine::Error> {
    for _ in 0..100 {
        let reading = engine.thread_intent(ACCOUNT, thread).await?;
        if reading != IntentReading::Pending {
            return Ok(reading);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Ok(IntentReading::Pending)
}

#[tokio::test]
async fn a_message_that_exceeded_the_budget_is_not_read_again() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(&test.engine, 1, "Can you review this today?").await?;
    let backend = FakeBackend::new();
    backend.push(Step::Hang);
    backend.push(Step::Hang);
    test.engine
        .set_intelligence(Some(Intelligence::new(
            Ai::new(Arc::new(backend.clone()), Duration::from_millis(100)),
            "fake:slow",
        )))
        .await?;

    test.engine.analyze_thread(ACCOUNT, thread)?;
    assert_eq!(
        settle(&test.engine, thread).await?,
        IntentReading::Settled(None)
    );
    test.engine.analyze_thread(ACCOUNT, thread)?;
    tokio::time::sleep(Duration::from_millis(900)).await;

    assert_eq!(backend.requests().len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_transport_failure_is_read_again_on_the_next_selection() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let thread = thread_with(&test.engine, 1, "Can you review this today?").await?;
    let backend = FakeBackend::new();
    backend.push(Step::Fail(hotkey_ai::BackendFailure::Transport));
    backend.push_output(r#"{"intent":"remind_to_reply","phrase":"review this today"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:flaky")))
        .await?;

    test.engine.analyze_thread(ACCOUNT, thread)?;
    assert_eq!(
        settle(&test.engine, thread).await?,
        IntentReading::Settled(None)
    );
    test.engine.analyze_thread(ACCOUNT, thread)?;
    let intent = intent_of(&test.engine, thread).await?.expect("an intent");

    assert_eq!(intent.action, IntentAction::RemindToReply);
    assert_eq!(backend.requests().len(), 2);
    Ok(())
}

#[tokio::test]
async fn the_model_reads_only_the_start_but_the_link_is_found_in_the_whole_message() -> TestResult {
    let test = TestEngine::new().with_account(1, "Intent", 0).await?;
    let filler = "Account notice paragraph. ".repeat(200);
    let body = format!(
        "Confirm your email address\n\n{filler}\n\nOpen https://accounts.example.com/confirm?t=9 now"
    );
    let thread = thread_with(&test.engine, 1, &body).await?;
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"open_link","phrase":"Confirm your email address"}"#);
    test.engine
        .set_intelligence(Some(intelligence(&backend, "fake:model")))
        .await?;

    test.engine.analyze_thread(ACCOUNT, thread)?;
    let intent = intent_of(&test.engine, thread).await?.expect("an intent");

    let seen = backend.requests()[0].input.chars().count();
    assert!((1..=1500).contains(&seen), "{seen}");
    assert_eq!(
        intent.action,
        IntentAction::OpenLink("https://accounts.example.com/confirm?t=9".into())
    );
    Ok(())
}
