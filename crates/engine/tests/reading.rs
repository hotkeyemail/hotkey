//! What a reader sees of one message: structured sender, recipients, the bounded
//! snippet list rows carry in place of a body, and asking for a missing body.
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, inbox_messages, profile, synthetic_message};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, ConversationScope, Engine, Error, MailboxId, MessageId, NewMessage, PageRequest,
    ReplyHeaders, SyncSettings, mime::Address,
};

const ACCOUNT: AccountId = AccountId(1);
const INBOX: MailboxId = MailboxId(1);

fn person(name: &str, address: &str) -> Address {
    Address {
        name: Some(name.into()),
        address: address.into(),
    }
}

#[tokio::test]
async fn list_rows_carry_a_bounded_snippet_and_the_single_message_carries_the_rest() -> TestResult {
    let test = TestEngine::new().with_account(1, "Reading", 0).await?;
    let long_body = format!("Hello Ana.\n\n> quoted\n{}", "word ".repeat(200));
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[NewMessage {
                sender: person("Ana Silva", "ana@example.test"),
                body: long_body.clone(),
                reply_headers: ReplyHeaders {
                    to: vec![person("Ben", "ben@example.test")],
                    cc: vec![Address {
                        name: None,
                        address: "carla@example.test".into(),
                    }],
                    ..ReplyHeaders::default()
                },
                ..synthetic_message(1, "Reading", &[INBOX])
            }],
        )
        .await?;

    let scope = ConversationScope::Mailbox {
        account: ACCOUNT,
        mailbox: None,
    };
    let page = test
        .engine
        .conversation_page(scope, PageRequest::newest(10)?)
        .await?;
    let row = &page.conversations[0].latest;
    assert_eq!(row.sender, person("Ana Silva", "ana@example.test"));
    assert!(row.snippet.starts_with("Hello Ana. word word"));
    assert!(!row.snippet.contains("quoted"));
    assert!(row.snippet.chars().count() <= 200);

    let message = test.engine.message(ACCOUNT, ids[0]).await?;
    assert_eq!(message.body, long_body);
    assert!(message.body_complete);
    assert_eq!(message.to, [person("Ben", "ben@example.test")]);
    assert_eq!(message.cc.len(), 1);
    assert_eq!(message.cc[0].address, "carla@example.test");
    Ok(())
}

fn staged_settings() -> SyncSettings {
    SyncSettings {
        recent_messages: 0,
        first_batch_messages: 1_000,
        recent_window: Duration::MAX,
        page_size: 1,
        ..SyncSettings::default()
    }
}

#[tokio::test]
async fn a_requested_body_is_downloaded_before_the_rest_of_the_backlog() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.enable_staged_fetch();
    provider.deliver("old", "Older", 10);
    provider.deliver("new", "Newer", 20);
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Staged", provider.capabilities()))
        .await?;
    // Two passes list both headers (one per page); no body is downloaded yet.
    for _ in 0..2 {
        test.engine
            .synchronize_once(ACCOUNT, &provider, staged_settings())
            .await?;
    }
    let messages = inbox_messages(&test.engine, ACCOUNT).await?;
    assert!(messages.iter().all(|message| !message.body_complete));
    assert!(
        test.engine
            .claim_incoming_alerts(ACCOUNT, i64::MIN)
            .await?
            .is_none()
    );
    let older = messages[1].id;
    let newer = messages[0].id;

    let incomplete = test.engine.message(ACCOUNT, older).await?;
    assert!(!incomplete.body_complete);
    assert!(incomplete.body.is_empty());

    // The person's own request is served by the foreground lane of a pass, which
    // runs before any backfill: with backfill paused, only the opened body arrives.
    test.engine.request_body(ACCOUNT, older).await?;
    let backfill_paused = SyncSettings {
        backfill_pages_per_pass: 0,
        ..staged_settings()
    };
    test.engine
        .synchronize_once(ACCOUNT, &provider, backfill_paused)
        .await?;

    assert!(test.engine.message(ACCOUNT, older).await?.body_complete);
    assert!(
        test.engine
            .claim_incoming_alerts(ACCOUNT, i64::MIN)
            .await?
            .is_none()
    );
    assert!(
        !test.engine.message(ACCOUNT, newer).await?.body_complete,
        "the newer message waits its turn"
    );
    Ok(())
}

#[tokio::test]
async fn requesting_a_body_that_exists_is_harmless_and_unknown_messages_fail() -> TestResult {
    let test = TestEngine::new().with_account(1, "Reading", 1).await?;
    let engine: &Engine = &test.engine;
    engine.request_body(ACCOUNT, MessageId(1)).await?;
    assert_eq!(
        engine.request_body(ACCOUNT, MessageId(99)).await,
        Err(Error::MessageNotFound)
    );
    assert_eq!(
        engine.request_body(AccountId(9), MessageId(1)).await,
        Err(Error::UnknownAccount)
    );
    Ok(())
}

#[tokio::test]
async fn html_is_derived_from_raw_and_plain_mail_keeps_its_fallback() -> TestResult {
    let test = TestEngine::new();
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("html", "HTML", 10);
    provider.set_raw("html", b"From: sender@example.test\r\nSubject: HTML\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>Readable</p><img src=https://tracker.test/pixel><script>bad()</script>".to_vec());
    test.engine
        .open_account(ACCOUNT, profile("Reading", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;
    let id = inbox_messages(&test.engine, ACCOUNT).await?[0].id;
    let html = test
        .engine
        .message_html(ACCOUNT, id)
        .await?
        .ok_or("stored HTML")?;
    assert!(html.contains("Readable"));
    assert!(html.contains("src=\"https://tracker.test/pixel\""));
    assert!(!html.contains("script"));
    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(ACCOUNT, profile("Reading", provider.capabilities()))
        .await?;
    assert_eq!(reopened.message_html(ACCOUNT, id).await?, Some(html));
    let ids = reopened
        .add_messages(ACCOUNT, &[synthetic_message(2, "Reading", &[INBOX])])
        .await?;
    assert_eq!(reopened.message_html(ACCOUNT, ids[0]).await?, None);
    Ok(())
}
