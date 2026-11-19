//! Synchronization behavior, run against a Gmail-like and an IMAP-like fake so the
//! shared engine never depends on one provider's shape.
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, profile};
use hotkey_engine::provider::{MailProvider, ProviderError};
use hotkey_engine::{
    AccountId, Change, Command, Engine, Folder, MessageTarget, Outcome, PageRequest, SyncActivity,
    SyncEvent, SyncFailure, SyncSettings,
};
use tokio::sync::mpsc;

const ACCOUNT: AccountId = AccountId(1);
const SHAPES: [Shape; 2] = [Shape::Labels, Shape::Folders];

fn settings() -> SyncSettings {
    SyncSettings {
        recent_messages: 2,
        recent_window: Duration::from_secs(30 * 24 * 60 * 60),
        page_size: 2,
        backfill_pages_per_pass: 1,
        poll_interval: Duration::from_secs(3600),
        max_backoff: Duration::from_secs(1),
        uncertain_recheck_interval: Duration::from_secs(60),
        draft_push_delay: Duration::from_secs(5),
    }
}

async fn engine_for(provider: &FakeProvider) -> Result<TestEngine, Box<dyn std::error::Error>> {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Synced", provider.capabilities()))
        .await?;
    Ok(test)
}

/// Inbox subjects, newest first.
async fn inbox_subjects(engine: &Engine) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let page = engine.inbox(ACCOUNT, PageRequest::newest(100)?).await?;
    Ok(page
        .messages
        .into_iter()
        .map(|message| message.subject)
        .collect())
}

async fn sync(engine: &Engine, provider: &FakeProvider) -> Result<(), SyncFailure> {
    engine.synchronize_once(ACCOUNT, provider, settings()).await
}

#[tokio::test]
async fn the_first_sync_shows_recent_mail_and_backfill_fills_in_history() -> TestResult {
    for shape in SHAPES {
        let provider = FakeProvider::new(shape);
        for number in 1..=5 {
            provider.deliver(
                &format!("m{number}"),
                &format!("Message {number}"),
                number * 10,
            );
        }
        let test = engine_for(&provider).await?;

        sync(&test.engine, &provider).await?;
        // Two recent messages, then one backfill page of two.
        assert_eq!(
            inbox_subjects(&test.engine).await?,
            ["Message 5", "Message 4", "Message 3", "Message 2"],
            "{shape:?}"
        );

        sync(&test.engine, &provider).await?;
        assert_eq!(inbox_subjects(&test.engine).await?.len(), 5, "{shape:?}");

        let newest = test
            .engine
            .inbox(ACCOUNT, PageRequest::newest(1)?)
            .await?
            .messages
            .remove(0);
        assert_eq!(
            newest.sender,
            hotkey_engine::mime::Address {
                name: Some("Fixture Sender".into()),
                address: "sender@example.test".into(),
            },
            "parsed from raw MIME"
        );
        assert!(newest.snippet.contains("Synthetic body for Message 5"));
        let message = test.engine.message(ACCOUNT, newest.id).await?;
        assert!(message.body.contains("Synthetic body for Message 5"));
        assert!(newest.state.unread);
    }
    Ok(())
}

#[tokio::test]
async fn priority_sync_counts_conversations_and_imports_every_message_in_each() -> TestResult {
    let provider = FakeProvider::new(Shape::Labels);
    for number in 1..=5 {
        provider.deliver(
            &format!("m{number}"),
            &format!("Message {number}"),
            number * 10,
        );
    }
    provider.set_priority_threads(vec![
        vec!["m1".into(), "m2".into(), "m3".into()],
        vec!["m4".into()],
        vec!["m5".into()],
    ]);
    let test = engine_for(&provider).await?;
    let mut first_pass = settings();
    first_pass.recent_messages = 2;
    first_pass.page_size = 1;
    first_pass.backfill_pages_per_pass = 0;
    test.engine
        .synchronize_once(ACCOUNT, &provider, first_pass)
        .await?;
    assert_eq!(
        inbox_subjects(&test.engine).await?,
        ["Message 4", "Message 3", "Message 2", "Message 1"]
    );
    Ok(())
}

#[tokio::test]
async fn later_passes_pick_up_new_read_and_deleted_mail() -> TestResult {
    for shape in SHAPES {
        let provider = FakeProvider::new(shape);
        provider.deliver("m1", "First", 10);
        provider.deliver("m2", "Second", 20);
        let test = engine_for(&provider).await?;
        sync(&test.engine, &provider).await?;

        provider.deliver("m3", "Third", 30);
        provider.mark_read("m2");
        provider.delete("m1");
        sync(&test.engine, &provider).await?;

        let page = test.engine.inbox(ACCOUNT, PageRequest::newest(10)?).await?;
        let summary: Vec<(String, bool)> = page
            .messages
            .into_iter()
            .map(|message| (message.subject, message.state.unread))
            .collect();
        assert_eq!(
            summary,
            [("Third".to_owned(), true), ("Second".to_owned(), false)],
            "{shape:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn failed_history_page_replays_prior_pages_without_duplicates() -> TestResult {
    for shape in SHAPES {
        let provider = FakeProvider::new(shape);
        provider.deliver("m1", "First", 10);
        let test = engine_for(&provider).await?;
        sync(&test.engine, &provider).await?;
        provider.deliver("m2", "Second", 20);
        provider.deliver("m3", "Third", 30);
        provider.paginate_changes_and_fail_once(1, 1);
        assert_eq!(
            sync(&test.engine, &provider).await,
            Err(SyncFailure::Provider(ProviderError::Temporary))
        );
        assert_eq!(inbox_subjects(&test.engine).await?, ["Second", "First"]);
        sync(&test.engine, &provider).await?;
        assert_eq!(
            inbox_subjects(&test.engine).await?,
            ["Third", "Second", "First"]
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_expired_cursor_rereads_the_scope_without_duplicates() -> TestResult {
    for shape in SHAPES {
        let provider = FakeProvider::new(shape);
        provider.deliver("m1", "First", 10);
        let test = engine_for(&provider).await?;
        sync(&test.engine, &provider).await?;

        provider.mark_read("m1");
        provider.deliver("m2", "Second", 20);
        provider.expire_cursors();
        sync(&test.engine, &provider).await?;

        let page = test.engine.inbox(ACCOUNT, PageRequest::newest(10)?).await?;
        assert_eq!(page.total, 2, "{shape:?}: no message stored twice");
        let first = page
            .messages
            .iter()
            .find(|message| message.subject == "First")
            .ok_or("First is still there")?;
        assert!(
            !first.state.unread,
            "{shape:?}: its read state was refreshed"
        );
    }
    Ok(())
}

#[tokio::test]
async fn expired_cursor_removes_disappeared_copies_and_marks_pending_work_obsolete() -> TestResult {
    for shape in SHAPES {
        let provider = FakeProvider::new(shape);
        provider.deliver("m1", "Deleted", 10);
        provider.deliver("m2", "Pending", 20);
        let test = engine_for(&provider).await?;
        sync(&test.engine, &provider).await?;
        let message = test
            .engine
            .inbox(ACCOUNT, PageRequest::newest(1)?)
            .await?
            .messages[0]
            .id;
        let outcome = test
            .engine
            .execute(Command {
                target: MessageTarget {
                    account_id: ACCOUNT,
                    message_id: message,
                },
                change: Change::Move(Folder::Archive),
            })
            .await?;
        assert!(matches!(outcome, Outcome::Recorded { .. }));
        provider.delete("m1");
        provider.delete("m2");
        provider.expire_cursors();
        sync(&test.engine, &provider).await?;
        assert!(inbox_subjects(&test.engine).await?.is_empty(), "{shape:?}");
        assert_eq!(
            test.engine.message(ACCOUNT, message).await?.subject,
            "Pending"
        );
        assert_eq!(
            test.engine.unsent_work(ACCOUNT).await?.pending_operations,
            0
        );
        assert_eq!(
            test.engine.outbox(ACCOUNT, None).await?.entries[0].state,
            hotkey_engine::OperationState::Obsolete
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_local_change_the_provider_has_not_seen_survives_a_sync() -> TestResult {
    for shape in SHAPES {
        let provider = FakeProvider::new(shape);
        provider.deliver("m1", "Keep archived", 10);
        let test = engine_for(&provider).await?;
        sync(&test.engine, &provider).await?;
        let message = test
            .engine
            .inbox(ACCOUNT, PageRequest::newest(1)?)
            .await?
            .messages[0]
            .id;
        let target = MessageTarget {
            account_id: ACCOUNT,
            message_id: message,
        };
        let archive = Command {
            target,
            change: Change::Move(Folder::Archive),
        };
        assert!(matches!(
            test.engine.execute(archive).await?,
            Outcome::Recorded { .. }
        ));

        // The provider still has it in the Inbox and reports a change to it.
        provider.mark_read("m1");
        sync(&test.engine, &provider).await?;

        let stored = test.engine.message(ACCOUNT, message).await?;
        assert_eq!(stored.state.folder, Folder::Archive, "{shape:?}");
        assert!(
            !stored.state.unread,
            "{shape:?}: the remote read state still applies"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_failed_pass_keeps_what_it_stored_and_the_next_pass_continues() -> TestResult {
    for shape in SHAPES {
        let provider = FakeProvider::new(shape);
        provider.deliver("m1", "First", 10);
        let test = engine_for(&provider).await?;
        sync(&test.engine, &provider).await?;

        provider.deliver("m2", "Second", 20);
        provider.fail_next_request(ProviderError::Temporary);
        assert_eq!(
            sync(&test.engine, &provider).await,
            Err(SyncFailure::Provider(ProviderError::Temporary))
        );
        assert_eq!(inbox_subjects(&test.engine).await?, ["First"]);

        sync(&test.engine, &provider).await?;
        assert_eq!(
            inbox_subjects(&test.engine).await?,
            ["Second", "First"],
            "{shape:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_worker_reports_passes_and_stops_when_credentials_are_rejected() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "First", 10);
    let test = engine_for(&provider).await?;
    let (events, mut received) = mpsc::unbounded_channel();
    let observer = Arc::new(move |account: AccountId, event: SyncEvent| {
        let _ = events.send((account, event));
    });

    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            settings(),
            observer,
        )
        .await?;
    tokio::time::timeout(Duration::from_secs(5), async {
        for activity in [
            SyncActivity::CheckingMailboxes,
            SyncActivity::DownloadingInbox,
            SyncActivity::DownloadingRecentHeaders,
        ] {
            assert_eq!(
                received.recv().await,
                Some((ACCOUNT, SyncEvent::Activity(activity)))
            );
        }
        assert_eq!(
            received.recv().await,
            Some((ACCOUNT, SyncEvent::Synchronized))
        );
    })
    .await?;
    assert_eq!(inbox_subjects(&test.engine).await?, ["First"]);

    provider.fail_next_request(ProviderError::AuthorizationRejected);
    test.engine.sync_now(ACCOUNT).await;
    let rejected = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match received.recv().await {
                Some((_, SyncEvent::Activity(_))) => {}
                event => return event,
            }
        }
    })
    .await?;
    assert_eq!(rejected, Some((ACCOUNT, SyncEvent::AuthorizationRejected)));

    // The worker stopped: asking again starts no further pass.
    let requests = provider.request_count();
    test.engine.sync_now(ACCOUNT).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(provider.request_count(), requests);
    Ok(())
}

#[tokio::test]
async fn removing_an_account_stops_its_worker() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Folders));
    let test = engine_for(&provider).await?;
    let observer = Arc::new(|_: AccountId, _: SyncEvent| {});
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            settings(),
            observer,
        )
        .await?;

    test.engine.remove_account(ACCOUNT).await?;

    let requests = provider.request_count();
    test.engine.sync_now(ACCOUNT).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(provider.request_count(), requests);
    assert!(test.engine.accounts().is_empty());
    Ok(())
}

#[tokio::test]
async fn a_stalled_provider_does_not_prevent_worker_shutdown() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.block_requests();
    let test = engine_for(&provider).await?;
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            settings(),
            Arc::new(|_, _| {}),
        )
        .await?;
    tokio::time::timeout(Duration::from_secs(5), async {
        while provider.request_count() == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    tokio::time::timeout(Duration::from_secs(5), test.engine.stop_sync(ACCOUNT)).await?;
    Ok(())
}

#[tokio::test]
async fn zero_page_size_is_rejected() -> TestResult {
    let provider = FakeProvider::new(Shape::Labels);
    let test = engine_for(&provider).await?;
    let mut invalid = settings();
    invalid.page_size = 0;
    assert_eq!(
        test.engine
            .synchronize_once(ACCOUNT, &provider, invalid)
            .await,
        Err(SyncFailure::InvalidSettings)
    );
    assert_eq!(provider.request_count(), 0);
    Ok(())
}

#[tokio::test]
async fn worker_continues_backfill_without_waiting_for_the_next_poll() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    for number in 1..=3 {
        provider.deliver(
            &format!("m{number}"),
            &format!("Message {number}"),
            number * 10,
        );
    }
    let test = engine_for(&provider).await?;
    let (events, mut received) = mpsc::unbounded_channel();
    let mut configuration = settings();
    configuration.recent_messages = 0;
    configuration.page_size = 1;
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            configuration,
            Arc::new(move |_, event| {
                if matches!(
                    event,
                    SyncEvent::Activity(SyncActivity::DownloadingOlderMail)
                        | SyncEvent::Synchronized
                ) {
                    let _ = events.send(event);
                }
            }),
        )
        .await?;
    tokio::time::timeout(Duration::from_secs(5), async {
        for _ in 0..3 {
            assert_eq!(
                received.recv().await,
                Some(SyncEvent::Activity(SyncActivity::DownloadingOlderMail))
            );
            assert_eq!(received.recv().await, Some(SyncEvent::Synchronized));
        }
    })
    .await?;
    assert_eq!(inbox_subjects(&test.engine).await?.len(), 3);
    test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn recent_headers_resume_after_restart_and_failed_bodies_are_retried() -> TestResult {
    for shape in SHAPES {
        let provider = FakeProvider::new(shape);
        provider.enable_staged_fetch();
        provider.deliver("m1", "First", 10);
        provider.deliver("m2", "Second", 20);
        let test = engine_for(&provider).await?;
        let mut staged = settings();
        staged.recent_messages = 0;
        staged.page_size = 1;
        staged.recent_window = Duration::MAX;
        test.engine
            .synchronize_once(ACCOUNT, &provider, staged)
            .await?;
        assert_eq!(
            test.engine.sync_coverage(ACCOUNT).await?,
            hotkey_engine::SyncCoverage::RecentHeaders
        );
        let first_page = test.engine.inbox(ACCOUNT, PageRequest::newest(10)?).await?;
        assert_eq!(first_page.total, 1, "{shape:?}");
        assert_eq!(first_page.messages[0].subject, "Second");
        assert!(!first_page.messages[0].body_complete);
        let (headers, bodies, _) = provider.fetched_parts();
        assert_eq!(headers, ["m2"]);
        assert!(bodies.is_empty());

        let reopened = Engine::new(test.accounts_directory.clone());
        reopened
            .open_account(ACCOUNT, profile("Synced", provider.capabilities()))
            .await?;
        reopened
            .synchronize_once(ACCOUNT, &provider, staged)
            .await?;
        let page = reopened.inbox(ACCOUNT, PageRequest::newest(10)?).await?;
        assert_eq!(page.total, 2);
        assert!(page.messages.iter().all(|message| !message.body_complete));
        let (headers, bodies, cutoffs) = provider.fetched_parts();
        assert_eq!(headers, ["m2", "m1"]);
        assert!(bodies.is_empty(), "headers finish before bodies");
        assert!(cutoffs.iter().all(|cutoff| *cutoff == 0));

        provider.fail_raw_once("m2");
        assert_eq!(
            reopened.synchronize_once(ACCOUNT, &provider, staged).await,
            Err(SyncFailure::Provider(ProviderError::Temporary))
        );
        assert!(
            !reopened
                .inbox(ACCOUNT, PageRequest::newest(10)?)
                .await?
                .messages[0]
                .body_complete
        );
        reopened
            .synchronize_once(ACCOUNT, &provider, staged)
            .await?;
        reopened
            .synchronize_once(ACCOUNT, &provider, staged)
            .await?;
        let page = reopened.inbox(ACCOUNT, PageRequest::newest(10)?).await?;
        assert!(page.messages.iter().all(|message| message.body_complete));
        assert!(
            page.messages[0]
                .snippet
                .contains("Synthetic body for Second")
        );
        assert_eq!(
            reopened.sync_coverage(ACCOUNT).await?,
            hotkey_engine::SyncCoverage::History
        );
        for _ in 0..2 {
            reopened
                .synchronize_once(ACCOUNT, &provider, staged)
                .await?;
        }
        assert_eq!(
            reopened.sync_coverage(ACCOUNT).await?,
            hotkey_engine::SyncCoverage::Complete
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_body_deleted_during_fetch_does_not_stall_other_downloads() -> TestResult {
    for shape in SHAPES {
        let provider = FakeProvider::new(shape);
        provider.enable_staged_fetch();
        provider.deliver("m1", "Keep", 10);
        provider.deliver("m2", "Gone", 20);
        let test = engine_for(&provider).await?;
        let mut staged = settings();
        staged.recent_messages = 0;
        staged.recent_window = Duration::MAX;
        test.engine
            .synchronize_once(ACCOUNT, &provider, staged)
            .await?;
        provider.fail_raw_with("m2", ProviderError::MessageMissing);

        test.engine
            .synchronize_once(ACCOUNT, &provider, staged)
            .await?;
        let page = test.engine.inbox(ACCOUNT, PageRequest::newest(10)?).await?;
        assert_eq!(page.total, 1);
        assert_eq!(page.messages[0].subject, "Keep");
        assert!(page.messages[0].body_complete);
    }
    Ok(())
}

#[tokio::test]
async fn an_expired_recent_page_restarts_the_listing_without_duplicate_headers() -> TestResult {
    for shape in SHAPES {
        let provider = FakeProvider::new(shape);
        provider.enable_staged_fetch();
        provider.deliver("m1", "First", 10);
        provider.deliver("m2", "Second", 20);
        let test = engine_for(&provider).await?;
        let mut staged = settings();
        staged.recent_messages = 0;
        staged.page_size = 1;
        staged.recent_window = Duration::MAX;
        test.engine
            .synchronize_once(ACCOUNT, &provider, staged)
            .await?;
        provider.expire_next_recent_page();
        for _ in 0..3 {
            test.engine
                .synchronize_once(ACCOUNT, &provider, staged)
                .await?;
        }
        assert_eq!(inbox_subjects(&test.engine).await?, ["Second", "First"]);
        let (headers, bodies, _) = provider.fetched_parts();
        assert_eq!(headers, ["m2", "m1"], "{shape:?}");
        assert!(bodies.is_empty(), "{shape:?}");
    }
    Ok(())
}

#[tokio::test]
async fn pausing_backfill_keeps_incremental_changes_running() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Older", 10);
    provider.deliver("m2", "Recent", 20);
    let test = engine_for(&provider).await?;
    let configuration = SyncSettings {
        recent_messages: 1,
        page_size: 1,
        ..settings()
    };
    let initial = SyncSettings {
        backfill_pages_per_pass: 0,
        ..configuration
    };
    test.engine
        .synchronize_once(ACCOUNT, provider.as_ref(), initial)
        .await?;
    provider.deliver("m3", "Just arrived", 30);
    let (events, mut received) = mpsc::unbounded_channel();
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            configuration,
            Arc::new(move |_, event| {
                if !matches!(event, SyncEvent::Activity(_)) {
                    let _ = events.send(event);
                }
            }),
        )
        .await?;
    test.engine.set_backfill_paused(ACCOUNT, true).await;
    assert!(test.engine.backfill_paused(ACCOUNT).await);
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(5), received.recv()).await?,
        Some(SyncEvent::Synchronized)
    );
    assert_eq!(
        inbox_subjects(&test.engine).await?,
        ["Just arrived", "Recent"]
    );
    assert_eq!(test.engine.stored_message_count(ACCOUNT).await?, 2);

    test.engine.set_backfill_paused(ACCOUNT, false).await;
    assert!(!test.engine.backfill_paused(ACCOUNT).await);
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            assert_eq!(received.recv().await, Some(SyncEvent::Synchronized));
            if test.engine.sync_coverage(ACCOUNT).await? == hotkey_engine::SyncCoverage::Complete {
                return Ok::<_, hotkey_engine::Error>(());
            }
        }
    })
    .await??;
    assert_eq!(
        inbox_subjects(&test.engine).await?,
        ["Just arrived", "Recent", "Older"]
    );
    test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}

/// A provider whose requests misbehave in a chosen way.
enum Misbehavior {
    Panic,
    /// Never answers, as a stalled connection would.
    Hang,
}

struct BrokenProvider(Misbehavior);

impl BrokenProvider {
    async fn misbehave<T>(&self) -> Result<T, ProviderError> {
        match self.0 {
            Misbehavior::Panic => panic!("a provider bug"),
            Misbehavior::Hang => std::future::pending().await,
        }
    }
}

impl MailProvider for BrokenProvider {
    fn capabilities(&self) -> hotkey_engine::Capabilities {
        common::FULL_ACCESS
    }
    fn mailboxes(
        &self,
    ) -> hotkey_engine::provider::ProviderFuture<'_, Vec<hotkey_engine::provider::RemoteMailbox>>
    {
        Box::pin(self.misbehave())
    }
    fn scopes(&self) -> hotkey_engine::provider::ProviderFuture<'_, Vec<String>> {
        Box::pin(self.misbehave())
    }
    fn current_cursor<'a>(
        &'a self,
        _: &'a str,
    ) -> hotkey_engine::provider::ProviderFuture<'a, String> {
        Box::pin(self.misbehave())
    }
    fn changes_since<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
    ) -> hotkey_engine::provider::ProviderFuture<'a, hotkey_engine::provider::Changes> {
        Box::pin(self.misbehave())
    }
    fn list<'a>(
        &'a self,
        _: &'a str,
        _: Option<&'a str>,
        _: u32,
    ) -> hotkey_engine::provider::ProviderFuture<'a, hotkey_engine::provider::ListedPage> {
        Box::pin(self.misbehave())
    }
    fn states<'a>(
        &'a self,
        _: &'a str,
        _: &'a [String],
    ) -> hotkey_engine::provider::ProviderFuture<'a, Vec<hotkey_engine::provider::RemoteState>>
    {
        Box::pin(self.misbehave())
    }
    fn raw<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
    ) -> hotkey_engine::provider::ProviderFuture<'a, Vec<u8>> {
        Box::pin(self.misbehave())
    }
}

#[tokio::test]
async fn a_panicking_worker_is_reported_as_failed_instead_of_silently_dying() -> TestResult {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Broken", common::FULL_ACCESS))
        .await?;
    let (events, mut received) = mpsc::unbounded_channel();
    let observer = Arc::new(move |account: AccountId, event: SyncEvent| {
        let _ = events.send((account, event));
    });

    test.engine
        .start_sync(
            ACCOUNT,
            Arc::new(BrokenProvider(Misbehavior::Panic)),
            settings(),
            observer,
        )
        .await?;

    let mut last = None;
    while let Ok(Some(event)) = tokio::time::timeout(Duration::from_secs(5), received.recv()).await
    {
        last = Some(event);
        if event.1 == SyncEvent::Failed {
            break;
        }
    }
    assert_eq!(last, Some((ACCOUNT, SyncEvent::Failed)));
    assert!(!test.engine.can_push_changes(ACCOUNT).await);
    Ok(())
}

#[tokio::test]
async fn shutdown_aborts_a_hung_worker_at_the_deadline_and_keeps_mail() -> TestResult {
    let test = TestEngine::new().with_account(1, "Hung", 3).await?;
    let observer = Arc::new(|_: AccountId, _: SyncEvent| {});
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::new(BrokenProvider(Misbehavior::Hang)),
            settings(),
            observer,
        )
        .await?;
    tokio::time::sleep(Duration::from_millis(50)).await;

    let started = std::time::Instant::now();
    test.engine.shutdown(Duration::from_millis(200)).await;

    assert!(
        started.elapsed() < Duration::from_secs(3),
        "shutdown is bounded"
    );
    assert!(test.engine.accounts().is_empty());
    // The mail is in the closed database: a new engine over the directory sees it.
    let relaunched = Engine::new(test.accounts_directory.clone());
    relaunched
        .open_account(ACCOUNT, profile("Hung", common::FULL_ACCESS))
        .await?;
    let page = relaunched.inbox(ACCOUNT, PageRequest::newest(10)?).await?;
    assert_eq!(page.total, 3);
    Ok(())
}
