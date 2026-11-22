mod common;
use common::{
    TestEngine, TestResult,
    fake_provider::{FakeProvider, Shape},
    profile,
};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{AccountId, Engine, NewMailbox, PageRequest, Role, SyncSettings};
use std::sync::Arc;
const ACCOUNT: AccountId = AccountId(1);

async fn setup(
    shape: Shape,
) -> Result<(TestEngine, Arc<FakeProvider>), Box<dyn std::error::Error>> {
    let provider = Arc::new(FakeProvider::new(shape));
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Alerts", provider.capabilities()))
        .await?;
    Ok((test, provider))
}
async fn sync(engine: &Engine, provider: &Arc<FakeProvider>) -> TestResult {
    engine
        .synchronize_once(ACCOUNT, provider, SyncSettings::default())
        .await?;
    Ok(())
}

#[tokio::test]
async fn initial_history_and_cursor_reconciliation_are_silent() -> TestResult {
    for shape in [Shape::Labels, Shape::Folders] {
        let (test, provider) = setup(shape).await?;
        for index in 0..5 {
            provider.deliver(&format!("initial-{index}"), "Synthetic", index);
        }
        sync(&test.engine, &provider).await?;
        sync(&test.engine, &provider).await?;
        assert!(
            test.engine
                .claim_incoming_alerts(ACCOUNT, i64::MIN)
                .await?
                .is_none()
        );
        provider.deliver("reconciled", "Reconciled", 20);
        provider.expire_cursors();
        sync(&test.engine, &provider).await?;
        assert!(
            test.engine
                .claim_incoming_alerts(ACCOUNT, i64::MIN)
                .await?
                .is_none()
        );
    }
    Ok(())
}

#[tokio::test]
async fn incremental_hints_survive_restart_and_claims_do_not_replay() -> TestResult {
    for shape in [Shape::Labels, Shape::Folders] {
        let (test, provider) = setup(shape).await?;
        sync(&test.engine, &provider).await?;
        provider.deliver("new", "Synthetic", 100);
        sync(&test.engine, &provider).await?;
        let reopened = Engine::new(test.accounts_directory.clone());
        reopened
            .open_account(ACCOUNT, profile("Alerts", provider.capabilities()))
            .await?;
        assert!(reopened.claim_incoming_alerts(ACCOUNT, 50).await?.is_some());
        assert!(
            test.engine
                .claim_incoming_alerts(ACCOUNT, 50)
                .await?
                .is_none()
        );
        sync(&test.engine, &provider).await?;
        provider.mark_read("new");
        sync(&test.engine, &provider).await?;
        assert!(
            test.engine
                .claim_incoming_alerts(ACCOUNT, 50)
                .await?
                .is_none()
        );
    }
    Ok(())
}

#[tokio::test]
async fn stale_read_deleted_and_own_sent_mail_are_excluded_at_claim_time() -> TestResult {
    let (test, provider) = setup(Shape::Labels).await?;
    sync(&test.engine, &provider).await?;
    test.engine
        .add_mailboxes(
            ACCOUNT,
            &[NewMailbox {
                name: "Sent".into(),
                role: Some(Role::Sent),
                provider_ref: Some("SENT".into()),
                ..NewMailbox::default()
            }],
        )
        .await?;
    provider.deliver("stale", "Old", 10);
    provider.deliver("read", "Already read", 100);
    provider.deliver("deleted", "Removed", 100);
    provider.deliver_to("sent", "Own outgoing echo", 100, &["INBOX", "SENT"]);
    provider.deliver_to("spam", "Spam", 100, &["INBOX", "SPAM"]);
    provider.deliver_to("trash", "Trash", 100, &["INBOX", "TRASH"]);
    sync(&test.engine, &provider).await?;
    provider.mark_read("read");
    provider.delete("deleted");
    sync(&test.engine, &provider).await?;
    assert!(
        test.engine
            .claim_incoming_alerts(ACCOUNT, 50)
            .await?
            .is_none()
    );
    // Stale candidates are consumed as well, rather than waiting to alert later.
    assert!(
        test.engine
            .claim_incoming_alerts(ACCOUNT, i64::MIN)
            .await?
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn claiming_while_disabled_discards_a_bounded_burst_without_a_backlog() -> TestResult {
    let (test, provider) = setup(Shape::Labels).await?;
    sync(&test.engine, &provider).await?;
    for index in 0..140 {
        provider.deliver(&format!("burst-{index}"), "Synthetic", 100);
    }
    sync(&test.engine, &provider).await?;
    let database = test.accounts_directory.join("1/mail.sqlite");
    let pool = sqlx::SqlitePool::connect(&format!("sqlite:{}?mode=ro", database.display())).await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM incoming_alerts")
        .fetch_one(&pool)
        .await?;
    assert_eq!(count, 128, "the durable candidate queue is bounded");
    let claimed = test.engine.claim_incoming_alerts(ACCOUNT, 0).await?;
    assert_eq!(claimed.map(|alerts| alerts.count), Some(128));
    assert!(
        test.engine
            .claim_incoming_alerts(ACCOUNT, 0)
            .await?
            .is_none()
    );
    assert_eq!(
        test.engine
            .inbox(ACCOUNT, PageRequest::newest(1)?)
            .await?
            .total,
        140
    );
    pool.close().await;
    Ok(())
}

#[tokio::test]
async fn a_claim_carries_the_newest_arrival_and_how_many_there_were() -> TestResult {
    let (test, provider) = setup(Shape::Labels).await?;
    sync(&test.engine, &provider).await?;
    provider.deliver("first", "Older subject", 100);
    sync(&test.engine, &provider).await?;
    let single = test.engine.claim_incoming_alerts(ACCOUNT, 50).await?;
    let single = single.ok_or("one arrival should be claimed")?;
    assert_eq!(single.count, 1);
    assert_eq!(single.newest.subject, "Older subject");
    assert!(!single.newest.sender.is_empty());

    provider.deliver("second", "Middle subject", 200);
    provider.deliver("third", "Newest subject", 300);
    sync(&test.engine, &provider).await?;
    let burst = test.engine.claim_incoming_alerts(ACCOUNT, 50).await?;
    let burst = burst.ok_or("a burst should be claimed")?;
    assert_eq!(burst.count, 2);
    assert_eq!(burst.newest.subject, "Newest subject");
    Ok(())
}
