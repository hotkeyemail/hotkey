//! Recovery of header-based threads after provider deletion.
mod common;
use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, profile};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{AccountId, PageRequest, SyncSettings};
use std::sync::Arc;

#[tokio::test]
async fn deleting_a_parent_keeps_its_thread_placeholder_for_a_later_reply() -> TestResult {
    let test = TestEngine::new();
    let provider = Arc::new(FakeProvider::new(Shape::Folders));
    provider.deliver("parent", "Parent", 10);
    provider.set_raw(
        "parent",
        b"Message-ID: <parent@example.test>\r\nSubject: Parent\r\n\r\nBody".to_vec(),
    );
    test.engine
        .open_account(AccountId(1), profile("Recovery", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(AccountId(1), &provider, SyncSettings::default())
        .await?;
    let thread = test
        .engine
        .inbox(AccountId(1), PageRequest::newest(10)?)
        .await?
        .messages[0]
        .thread_id;
    provider.delete("parent");
    test.engine
        .synchronize_once(AccountId(1), &provider, SyncSettings::default())
        .await?;
    assert!(
        test.engine
            .inbox(AccountId(1), PageRequest::newest(10)?)
            .await?
            .messages
            .is_empty()
    );
    provider.deliver("reply", "Reply", 20);
    provider.set_raw("reply", b"Message-ID: <reply@example.test>\r\nIn-Reply-To: <parent@example.test>\r\nSubject: Reply\r\n\r\nBody".to_vec());
    test.engine
        .synchronize_once(AccountId(1), &provider, SyncSettings::default())
        .await?;
    assert_eq!(
        test.engine
            .inbox(AccountId(1), PageRequest::newest(10)?)
            .await?
            .messages[0]
            .thread_id,
        thread
    );
    Ok(())
}
