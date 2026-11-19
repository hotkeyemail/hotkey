//! Cross-provider recovery: credentials fail while mail and queued intent survive.
mod common;
use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, profile, target};
use hotkey_engine::provider::{MailProvider, ProviderError};
use hotkey_engine::{AccountId, Change, Command, Engine, PageRequest, SyncFailure, SyncSettings};
use std::sync::Arc;

#[tokio::test]
async fn revoked_credentials_and_expired_history_preserve_offline_intent() -> TestResult {
    for shape in [Shape::Labels, Shape::Folders] {
        let test = TestEngine::new();
        let provider = Arc::new(FakeProvider::new(shape));
        provider.enable_push();
        provider.deliver("first", "Original", 10);
        test.engine
            .open_account(AccountId(1), profile("Recovery", provider.capabilities()))
            .await?;
        test.engine
            .synchronize_once(AccountId(1), &provider, SyncSettings::default())
            .await?;
        let first = test
            .engine
            .inbox(AccountId(1), PageRequest::newest(10)?)
            .await?
            .messages[0]
            .id;
        let _ = test
            .engine
            .execute(Command {
                target: target(1, first.0),
                change: Change::SetUnread(false),
            })
            .await?;
        provider.fail_next_request(ProviderError::AuthorizationRejected);
        assert_eq!(
            test.engine
                .synchronize_once(AccountId(1), &provider, SyncSettings::default())
                .await,
            Err(SyncFailure::Provider(ProviderError::AuthorizationRejected))
        );
        assert!(!test.engine.message(AccountId(1), first).await?.state.unread);
        provider.expire_cursors();
        provider.deliver("later", "Arrived offline", 20);
        let reopened = Engine::new(test.accounts_directory.clone());
        reopened
            .open_account(AccountId(1), profile("Recovery", provider.capabilities()))
            .await?;
        for _ in 0..4 {
            reopened
                .synchronize_once(AccountId(1), &provider, SyncSettings::default())
                .await?;
        }
        let page = reopened
            .inbox(AccountId(1), PageRequest::newest(10)?)
            .await?;
        assert_eq!(page.total, 2);
        assert!(!reopened.message(AccountId(1), first).await?.state.unread);
        let receipts = reopened.outbox(AccountId(1), None).await?.entries;
        assert_eq!(receipts.len(), 1);
        assert_eq!(receipts[0].state, hotkey_engine::OperationState::Synced);
        assert_eq!(provider.applied().len(), 1);
    }
    Ok(())
}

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
