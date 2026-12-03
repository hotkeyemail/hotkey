mod common;

use std::sync::Arc;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, profile, synthetic_message};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{AccountId, MailboxId, NewMessage, PageRequest, SyncSettings};

const ACCOUNT: AccountId = AccountId(1);
const INBOX: MailboxId = MailboxId(1);

#[tokio::test]
async fn a_plain_message_without_a_raw_copy_offers_its_clear_link() -> TestResult {
    let test = TestEngine::new().with_account(1, "Link", 0).await?;
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[NewMessage {
                body: "Confirm your email\nhttps://example.com/confirm\n".into(),
                ..synthetic_message(1, "Link", &[INBOX])
            }],
        )
        .await?;
    let thread = test.engine.message(ACCOUNT, ids[0]).await?.thread_id;
    let link = test.engine.thread_link(ACCOUNT, thread).await?;
    assert_eq!(
        link.map(|link| (link.url, link.label)),
        Some((
            "https://example.com/confirm".to_owned(),
            Some("Confirm your email".to_owned())
        ))
    );
    Ok(())
}

#[tokio::test]
async fn an_html_message_offers_the_link_behind_its_button() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Welcome", 10);
    provider.set_raw(
        "m1",
        b"From: team@example.test\r\nSubject: Welcome\r\n\
Content-Type: text/html; charset=utf-8\r\n\r\n\
<p><a href=\"https://example.com/blog\">Our blog</a></p>\
<p><a href=\"https://example.com/verify\"><b>Verify email</b></a></p>\
<p><a href=\"https://example.com/u\">Unsubscribe</a></p>\r\n"
            .to_vec(),
    );
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Link", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;
    let page = test.engine.inbox(ACCOUNT, PageRequest::newest(10)?).await?;
    let thread = page.messages[0].thread_id;
    let link = test.engine.thread_link(ACCOUNT, thread).await?;
    assert_eq!(
        link.map(|link| (link.url, link.label)),
        Some((
            "https://example.com/verify".to_owned(),
            Some("Verify email".to_owned())
        ))
    );
    Ok(())
}
