//! Raw MIME kept beside the parsed fields: round trip and reparse, the size limit
//! behind `raw_partial`, and completion for a message stored with headers only.
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape, raw_message};
use common::{TestEngine, TestResult, profile};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{AccountId, Error, MessageId, PageRequest, SyncSettings};

const ACCOUNT: AccountId = AccountId(1);

fn settings() -> SyncSettings {
    SyncSettings {
        recent_messages: 10,
        page_size: 10,
        backfill_pages_per_pass: 2,
        recent_window: Duration::from_secs(30 * 24 * 60 * 60),
        ..SyncSettings::default()
    }
}

async fn synced(
    provider: &Arc<FakeProvider>,
    settings: SyncSettings,
) -> Result<TestEngine, Box<dyn std::error::Error>> {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Raw", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, provider, settings)
        .await?;
    Ok(test)
}

async fn id_of(test: &TestEngine, subject: &str) -> Result<MessageId, Box<dyn std::error::Error>> {
    let page = test
        .engine
        .inbox(ACCOUNT, PageRequest::newest(100)?)
        .await?;
    page.messages
        .into_iter()
        .find(|message| message.subject == subject)
        .map(|message| message.id)
        .ok_or_else(|| "message not found".into())
}

#[tokio::test]
async fn a_downloaded_message_round_trips_and_reparses_to_the_stored_fields() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Quarterly", 10);
    let original = raw_message("Quarterly", "m1");
    let test = synced(&provider, settings()).await?;

    let id = id_of(&test, "Quarterly").await?;
    let raw = test.engine.raw_message(ACCOUNT, id).await?;

    assert_eq!(raw, original);
    let stored = test.engine.message(ACCOUNT, id).await?;
    let reparsed = hotkey_engine::mime::parse(&raw);
    assert_eq!(reparsed.subject, stored.subject);
    assert_eq!(reparsed.sender, stored.sender);
    assert_eq!(reparsed.body, stored.body);
    assert!(test.engine.attachments(ACCOUNT, id).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_message_over_the_size_limit_keeps_parsed_fields_and_is_raw_partial() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("big", "Large", 10);
    let mut raw = raw_message("Large", "big");
    raw.extend(std::iter::repeat_n(b'x', 3 * 1024 * 1024));
    provider.set_raw("big", raw);
    let test = synced(&provider, settings()).await?;

    let id = id_of(&test, "Large").await?;

    assert_eq!(
        test.engine.raw_message(ACCOUNT, id).await.err(),
        Some(Error::RawCopyUnavailable)
    );
    let message = test.engine.message(ACCOUNT, id).await?;
    assert!(message.body_complete);
    assert!(message.body.starts_with("Synthetic body for Large."));
    Ok(())
}

#[tokio::test]
async fn an_unknown_message_is_not_found_not_unavailable() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let test = synced(&provider, settings()).await?;
    assert_eq!(
        test.engine.raw_message(ACCOUNT, MessageId(99)).await.err(),
        Some(Error::MessageNotFound)
    );
    Ok(())
}

#[tokio::test]
async fn a_message_stored_with_headers_only_gets_its_raw_copy_when_the_body_arrives() -> TestResult
{
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.enable_staged_fetch();
    provider.deliver("m0", "Older", 5);
    provider.deliver("m1", "Staged", 10);
    let mut staged = settings();
    staged.recent_messages = 0;
    staged.page_size = 1;
    staged.backfill_pages_per_pass = 1;
    staged.recent_window = Duration::MAX;
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Raw", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, &provider, staged)
        .await?;
    let id = id_of(&test, "Staged").await?;
    assert!(!test.engine.message(ACCOUNT, id).await?.body_complete);
    assert_eq!(
        test.engine.raw_message(ACCOUNT, id).await.err(),
        Some(Error::RawCopyUnavailable),
        "headers only: nothing complete to keep yet"
    );

    for _ in 0..4 {
        test.engine
            .synchronize_once(ACCOUNT, &provider, staged)
            .await?;
    }

    assert!(test.engine.message(ACCOUNT, id).await?.body_complete);
    assert_eq!(
        test.engine.raw_message(ACCOUNT, id).await?,
        raw_message("Staged", "m1")
    );
    Ok(())
}

#[tokio::test]
async fn a_downloaded_message_lists_its_attachments_with_cleaned_names() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Files", 10);
    provider.set_raw(
        "m1",
        b"From: a@example.test\r\nSubject: Files\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"B\"\r\n\r\n--B\r\n\
Content-Type: text/plain\r\n\r\nSee attached.\r\n--B\r\n\
Content-Type: application/pdf\r\n\
Content-Disposition: attachment; filename=\"../plan.pdf\"\r\n\
Content-Transfer-Encoding: base64\r\n\r\nSGVsbG8gd29ybGQ=\r\n--B--\r\n"
            .to_vec(),
    );
    let test = synced(&provider, settings()).await?;
    let id = id_of(&test, "Files").await?;

    let attachments = test.engine.attachments(ACCOUNT, id).await?;

    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].file_name, "_plan.pdf");
    assert_eq!(attachments[0].content_type, "application/pdf");
    assert_eq!(attachments[0].size, 11);
    assert_eq!(attachments[0].message, id);
    assert_eq!(
        test.engine.attachments(ACCOUNT, MessageId(99)).await.err(),
        Some(Error::MessageNotFound)
    );
    Ok(())
}
