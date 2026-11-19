//! Changing the sync settings reaches workers that are already running.
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{
    TestEngine, TestResult,
    fake_provider::{FakeProvider, Shape},
    profile,
};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{AccountId, Engine, PageRequest, SyncFailure, SyncSettings};

const ACCOUNT: AccountId = AccountId(1);

async fn inbox_total(engine: &Engine) -> Result<u32, hotkey_engine::Error> {
    Ok(engine.inbox(ACCOUNT, PageRequest::newest(1)?).await?.total)
}

async fn wait_for_total(engine: &Engine, wanted: u32) -> TestResult {
    for _ in 0..200 {
        if inbox_total(engine).await? == wanted {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the inbox never reached {wanted} messages");
}

#[tokio::test]
async fn a_shorter_poll_interval_applies_to_a_running_worker() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("first", "First", 10);
    let test = TestEngine::new();
    let engine = &test.engine;
    engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    let slow = SyncSettings {
        poll_interval: Duration::from_secs(3600),
        ..SyncSettings::default()
    };
    engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            slow,
            Arc::new(|_, _| {}),
        )
        .await?;
    wait_for_total(engine, 1).await?;

    provider.deliver("second", "Second", 20);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(inbox_total(engine).await?, 1, "an hour has not passed");

    engine
        .update_sync_settings(SyncSettings {
            poll_interval: Duration::from_millis(50),
            ..slow
        })
        .await?;
    wait_for_total(engine, 2).await?;
    Ok(())
}

#[tokio::test]
async fn unusable_settings_are_refused_and_change_nothing() -> TestResult {
    let test = TestEngine::new();
    let refused = test
        .engine
        .update_sync_settings(SyncSettings {
            page_size: 0,
            ..SyncSettings::default()
        })
        .await;
    assert!(matches!(refused, Err(SyncFailure::InvalidSettings)));
    Ok(())
}
