mod common;

use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, profile, synthetic_message};
use hotkey_engine::mime::Unsubscribe;
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Draft, Engine, MailboxId, NewMessage, OutgoingState, PageRequest, ReplyHeaders,
    SyncSettings, ThreadId,
};

const ACCOUNT: AccountId = AccountId(1);
const INBOX: MailboxId = MailboxId(1);

async fn thread_of(
    engine: &Engine,
    message: hotkey_engine::MessageId,
) -> Result<ThreadId, hotkey_engine::Error> {
    Ok(engine.message(ACCOUNT, message).await?.thread_id)
}

fn one_click(url: &str) -> Unsubscribe {
    Unsubscribe::OneClick { url: url.into() }
}

#[tokio::test]
async fn a_stored_message_offers_the_method_its_headers_gave() -> TestResult {
    let test = TestEngine::new().with_account(1, "Unsubscribe", 0).await?;
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[
                NewMessage {
                    provider_thread: Some("news".into()),
                    reply_headers: ReplyHeaders {
                        unsubscribe: Some(one_click("https://lists.example.test/u/1")),
                        ..ReplyHeaders::default()
                    },
                    ..synthetic_message(1, "Unsubscribe", &[INBOX])
                },
                NewMessage {
                    provider_thread: Some("note".into()),
                    ..synthetic_message(2, "Unsubscribe", &[INBOX])
                },
                NewMessage {
                    provider_thread: Some("list".into()),
                    reply_headers: ReplyHeaders {
                        unsubscribe: Some(Unsubscribe::Mailto {
                            address: "off@example.test".into(),
                            subject: Some("Unsubscribe".into()),
                        }),
                        ..ReplyHeaders::default()
                    },
                    ..synthetic_message(3, "Unsubscribe", &[INBOX])
                },
            ],
        )
        .await?;
    let engine = &test.engine;
    assert_eq!(
        engine
            .thread_unsubscribe(ACCOUNT, thread_of(engine, ids[0]).await?)
            .await?,
        Some(one_click("https://lists.example.test/u/1"))
    );
    assert_eq!(
        engine
            .thread_unsubscribe(ACCOUNT, thread_of(engine, ids[1]).await?)
            .await?,
        None
    );
    assert_eq!(
        engine
            .thread_unsubscribe(ACCOUNT, thread_of(engine, ids[2]).await?)
            .await?,
        Some(Unsubscribe::Mailto {
            address: "off@example.test".into(),
            subject: Some("Unsubscribe".into())
        })
    );
    assert_eq!(
        engine.thread_unsubscribe(ACCOUNT, ThreadId(9_999)).await?,
        None
    );
    Ok(())
}

#[tokio::test]
async fn a_body_downloaded_by_sync_stores_its_unsubscribe_headers_across_a_restart() -> TestResult {
    let test = TestEngine::new();
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("news", "Weekly digest", 10);
    provider.set_raw(
        "news",
        b"From: news@example.test\r\nSubject: Weekly digest\r\n\
          List-Unsubscribe: <mailto:off@example.test>, <https://lists.example.test/u/abc>\r\n\
          List-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n\r\nHello.\r\n"
            .to_vec(),
    );
    test.engine
        .open_account(ACCOUNT, profile("Unsubscribe", provider.capabilities()))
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
    let found = test.engine.thread_unsubscribe(ACCOUNT, thread).await?;
    assert_eq!(found, Some(one_click("https://lists.example.test/u/abc")));

    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(ACCOUNT, profile("Unsubscribe", provider.capabilities()))
        .await?;
    assert_eq!(reopened.thread_unsubscribe(ACCOUNT, thread).await?, found);
    Ok(())
}

#[tokio::test]
async fn a_mailto_method_becomes_a_request_that_is_sent_to_the_list() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.enable_sending();
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Unsubscribe", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[NewMessage {
                provider_thread: Some("list".into()),
                reply_headers: ReplyHeaders {
                    unsubscribe: Some(Unsubscribe::Mailto {
                        address: "off@example.test".into(),
                        subject: Some("Remove me".into()),
                    }),
                    ..ReplyHeaders::default()
                },
                ..synthetic_message(1, "Unsubscribe", &[INBOX])
            }],
        )
        .await?;
    let thread = thread_of(&test.engine, ids[0]).await?;

    let Some(Unsubscribe::Mailto { address, subject }) =
        test.engine.thread_unsubscribe(ACCOUNT, thread).await?
    else {
        return Err("the conversation offers no mailto method".into());
    };
    let draft = Draft {
        to: address,
        subject: subject.unwrap_or_default(),
        body: "Please unsubscribe this address from your mailing list.".into(),
        ..Draft::default()
    };
    let saved = test.engine.save_draft(ACCOUNT, None, &draft).await?;
    let queued = test
        .engine
        .send_draft(ACCOUNT, saved, Duration::ZERO)
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;

    let attempts = provider.send_attempts();
    assert_eq!(attempts.len(), 1);
    let raw = String::from_utf8_lossy(&attempts[0]).into_owned();
    assert!(raw.contains("off@example.test"), "{raw}");
    assert!(raw.contains("Subject: Remove me"), "{raw}");
    assert!(raw.contains("Please unsubscribe this address"), "{raw}");
    let state = test
        .engine
        .outgoing(ACCOUNT)
        .await?
        .into_iter()
        .find(|entry| entry.id == queued.id)
        .map(|entry| entry.state);
    assert_eq!(state, Some(OutgoingState::Sent));
    Ok(())
}
