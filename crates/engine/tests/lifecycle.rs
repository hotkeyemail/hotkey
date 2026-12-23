//! Lifecycle and change notifications: workers suspend and resume without losing
//! queued changes, a notification hint reaches the worker at once, and a channel
//! that fails silently is replaced by polling.
//!
//! These run in real time with short intervals: SQLite runs on its own threads,
//! which a paused clock cannot drive. The paused-clock tests of the channel
//! monitor itself are in the engine crate.
mod common;

use std::error::Error;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, SendBehavior, Shape};
use common::{TestEngine, TestResult, profile};
use hotkey_engine::notification::{ChannelFuture, ChannelSignal, NotificationChannel};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Change, ChannelMode, Command, ConversationScope, Draft, Folder, MessageTarget,
    OperationState, Outcome, PageRequest, Role, SyncActivity, SyncEvent, SyncSettings,
};
use tokio::sync::mpsc;
use tokio::time::Instant;

const ACCOUNT: AccountId = AccountId(1);

/// A channel the test drives by hand.
struct Controlled {
    heartbeat: Duration,
    signals: mpsc::UnboundedReceiver<ChannelSignal>,
}

impl NotificationChannel for Controlled {
    fn heartbeat_interval(&self) -> Duration {
        self.heartbeat
    }

    fn next_signal(&mut self) -> ChannelFuture<'_, ChannelSignal> {
        Box::pin(async { self.signals.recv().await.unwrap_or(ChannelSignal::Closed) })
    }
}

fn controlled(
    heartbeat: Duration,
) -> (
    Box<dyn NotificationChannel>,
    mpsc::UnboundedSender<ChannelSignal>,
) {
    let (sender, signals) = mpsc::unbounded_channel();
    (Box::new(Controlled { heartbeat, signals }), sender)
}

struct Running {
    test: TestEngine,
    provider: Arc<FakeProvider>,
    events: mpsc::UnboundedReceiver<SyncEvent>,
}

async fn start(
    provider: Arc<FakeProvider>,
    settings: SyncSettings,
) -> Result<Running, Box<dyn Error>> {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    let events = start_worker(&test, &provider, settings).await?;
    Ok(Running {
        test,
        provider,
        events,
    })
}

async fn start_worker(
    test: &TestEngine,
    provider: &Arc<FakeProvider>,
    settings: SyncSettings,
) -> Result<mpsc::UnboundedReceiver<SyncEvent>, Box<dyn Error>> {
    let (sender, events) = mpsc::unbounded_channel();
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(provider) as Arc<dyn MailProvider>,
            settings,
            Arc::new(move |_, event| {
                let _ = sender.send(event);
            }),
        )
        .await?;
    Ok(events)
}

async fn first_synchronization(
    events: &mut mpsc::UnboundedReceiver<SyncEvent>,
) -> Result<(), Box<dyn Error>> {
    let wait = async {
        while let Some(event) = events.recv().await {
            if event == SyncEvent::Synchronized {
                return true;
            }
        }
        false
    };
    if tokio::time::timeout(Duration::from_secs(10), wait)
        .await
        .unwrap_or(false)
    {
        Ok(())
    } else {
        Err("the first synchronization did not finish".into())
    }
}

/// Checks `condition` every few milliseconds; true if it held within `limit`.
async fn eventually<Check: Future<Output = Result<bool, Box<dyn Error>>>>(
    limit: Duration,
    mut condition: impl FnMut() -> Check,
) -> Result<bool, Box<dyn Error>> {
    let started = Instant::now();
    while started.elapsed() <= limit {
        if condition().await? {
            return Ok(true);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    Ok(false)
}

async fn inbox_count(test: &TestEngine) -> Result<usize, Box<dyn Error>> {
    Ok(test
        .engine
        .inbox(ACCOUNT, PageRequest::newest(50)?)
        .await?
        .messages
        .len())
}

async fn sent_count(test: &TestEngine) -> Result<usize, Box<dyn Error>> {
    let sent = test
        .engine
        .mailboxes(ACCOUNT)
        .await?
        .into_iter()
        .find(|mailbox| mailbox.role == Some(Role::Sent))
        .ok_or("no Sent mailbox")?;
    let scope = ConversationScope::Mailbox {
        account: ACCOUNT,
        mailbox: Some(sent.id),
    };
    let page = test
        .engine
        .conversation_page(scope, PageRequest::newest(10)?)
        .await?;
    let mut count = 0;
    for conversation in page.conversations {
        let messages = test.engine.thread(ACCOUNT, conversation.thread_id).await?;
        count += messages
            .iter()
            .filter(|message| message.mailboxes.contains(&sent.id))
            .count();
    }
    Ok(count)
}

#[tokio::test]
async fn sent_count_excludes_inbox_replies_and_counts_each_filing() -> TestResult {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", common::FULL_ACCESS))
        .await?;
    let mut mailboxes = common::label_mailboxes();
    mailboxes.push(hotkey_engine::NewMailbox {
        name: "Sent".into(),
        role: Some(Role::Sent),
        ..Default::default()
    });
    let ids = test.engine.add_mailboxes(ACCOUNT, &mailboxes).await?;
    let [inbox, _, sent] = ids[..] else {
        return Err("expected Inbox, Trash and Sent".into());
    };
    let message = |index, mailbox| hotkey_engine::NewMessage {
        provider_thread: Some("shared".into()),
        ..common::synthetic_message(index, "Test", &[mailbox])
    };
    test.engine
        .add_messages(
            ACCOUNT,
            &[message(1, sent), message(2, inbox), message(3, sent)],
        )
        .await?;
    assert_eq!(sent_count(&test).await?, 2);
    Ok(())
}

fn sending_provider() -> Arc<FakeProvider> {
    let provider = pushing_provider();
    provider.enable_sending();
    provider.file_sent_mail();
    provider
}

fn draft() -> Draft {
    Draft {
        to: "ana@example.test".into(),
        subject: "Plans".into(),
        body: "See you at noon.".into(),
        ..Draft::default()
    }
}

fn distant_poll() -> SyncSettings {
    SyncSettings {
        poll_interval: Duration::from_secs(300),
        ..SyncSettings::default()
    }
}

#[tokio::test]
async fn a_sent_message_reaches_sent_while_the_mailbox_check_is_stalled() -> TestResult {
    let provider = sending_provider();
    let mut running = start(Arc::clone(&provider), distant_poll()).await?;
    first_synchronization(&mut running.events).await?;
    provider.block_requests();
    running.test.engine.sync_now(ACCOUNT).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(event) = running.events.recv().await {
            if event == SyncEvent::Activity(SyncActivity::CheckingMailboxes) {
                return Ok(());
            }
        }
        Err("the sync worker stopped before checking mailboxes")
    })
    .await??;

    running
        .test
        .engine
        .send(ACCOUNT, &draft(), Duration::from_millis(200))
        .await?;

    let filed = eventually(Duration::from_secs(5), || async {
        Ok(sent_count(&running.test).await? == 1)
    })
    .await?;
    assert!(filed, "the sent copy waited for the mailbox check");
    running.test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn a_send_without_a_copy_reference_brings_the_next_check_forward() -> TestResult {
    let provider = sending_provider();
    provider.script_sends(&[SendBehavior::AcceptWithoutReference]);
    let mut running = start(Arc::clone(&provider), distant_poll()).await?;
    first_synchronization(&mut running.events).await?;

    running
        .test
        .engine
        .send(ACCOUNT, &draft(), Duration::from_millis(500))
        .await?;

    let filed = eventually(Duration::from_secs(5), || async {
        Ok(sent_count(&running.test).await? == 1)
    })
    .await?;
    assert!(filed, "the sent copy waited for the next poll");
    running.test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn a_send_invalidates_stale_provider_counts_for_sent() -> TestResult {
    let provider = sending_provider();
    provider.report_counts(100, 0);
    let test = TestEngine::new();
    let engine = &test.engine;
    engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    let settings = SyncSettings {
        recent_messages: 0,
        backfill_pages_per_pass: 0,
        ..distant_poll()
    };
    engine
        .synchronize_once(ACCOUNT, &provider, settings)
        .await?;
    let sent = engine
        .mailboxes(ACCOUNT)
        .await?
        .into_iter()
        .find(|mailbox| mailbox.role == Some(Role::Sent))
        .ok_or("no Sent mailbox")?;
    let scope = ConversationScope::Mailbox {
        account: ACCOUNT,
        mailbox: Some(sent.id),
    };
    assert_eq!(
        engine
            .conversation_page(scope, PageRequest::newest(10)?)
            .await?
            .total,
        100
    );

    provider.block_requests();
    engine.send(ACCOUNT, &draft(), Duration::ZERO).await?;
    tokio::select! {
        result = engine.synchronize_once(ACCOUNT, &provider, settings) => {
            result?;
            return Err("the mailbox check did not stall".into());
        }
        updated = eventually(Duration::from_secs(5), || async {
            Ok(engine.conversation_page(scope, PageRequest::newest(10)?).await?.total == 1)
        }) => {
            assert!(updated?, "Sent kept its stale provider count");
        }
    }
    Ok(())
}

#[tokio::test]
async fn due_messages_are_sent_before_fetching_their_sent_copies() -> TestResult {
    let provider = sending_provider();
    let test = TestEngine::new();
    let engine = &test.engine;
    engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    engine
        .synchronize_once(ACCOUNT, &provider, distant_poll())
        .await?;
    provider.block_sent_fetches();
    engine.send(ACCOUNT, &draft(), Duration::ZERO).await?;
    engine.send(ACCOUNT, &draft(), Duration::ZERO).await?;

    tokio::select! {
        result = engine.synchronize_once(ACCOUNT, &provider, distant_poll()) => {
            result?;
            return Err("the Sent copy fetch did not stall".into());
        }
        fetching = eventually(Duration::from_secs(5), || async {
            Ok(provider.fetched_parts().1.iter().any(|reference| reference.starts_with("sent-")))
        }) => {
            assert!(fetching?, "the Sent copy fetch did not start");
            assert_eq!(provider.delivered().len(), 2);
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_later_send_failure_keeps_the_earlier_sent_copy() -> TestResult {
    let provider = sending_provider();
    let test = TestEngine::new();
    let engine = &test.engine;
    engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    engine
        .synchronize_once(ACCOUNT, &provider, distant_poll())
        .await?;
    provider.script_sends(&[SendBehavior::Accept, SendBehavior::NotSent]);
    engine.send(ACCOUNT, &draft(), Duration::ZERO).await?;
    engine.send(ACCOUNT, &draft(), Duration::ZERO).await?;

    assert!(matches!(
        engine
            .synchronize_once(ACCOUNT, &provider, distant_poll())
            .await,
        Err(hotkey_engine::SyncFailure::Provider(
            hotkey_engine::provider::ProviderError::Temporary
        ))
    ));
    assert_eq!(provider.delivered().len(), 1);
    assert_eq!(sent_count(&test).await?, 1);
    Ok(())
}

async fn archive_newest(test: &TestEngine) -> Result<(), Box<dyn Error>> {
    let newest = test.engine.inbox(ACCOUNT, PageRequest::newest(1)?).await?;
    let outcome = test
        .engine
        .execute(Command {
            target: MessageTarget {
                account_id: ACCOUNT,
                message_id: newest.messages[0].id,
            },
            change: Change::Move(Folder::Archive),
        })
        .await?;
    assert!(matches!(outcome, Outcome::Recorded { .. }));
    Ok(())
}

async fn newest_operation_state(test: &TestEngine) -> Result<OperationState, Box<dyn Error>> {
    let page = test.engine.outbox(ACCOUNT, None).await?;
    Ok(page.entries.first().ok_or("an empty outbox")?.state)
}

fn pushing_provider() -> Arc<FakeProvider> {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m", "First", 10);
    provider.enable_push();
    provider
}

#[tokio::test]
async fn a_suspended_worker_keeps_the_outbox_and_pushes_it_on_resume() -> TestResult {
    let mut running = start(pushing_provider(), SyncSettings::default()).await?;
    first_synchronization(&mut running.events).await?;
    let engine = &running.test.engine;

    engine.set_sync_suspended(ACCOUNT, true).await;
    assert!(engine.sync_suspended(ACCOUNT).await);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let requests = running.provider.request_count();

    // The change is saved and acknowledged while suspended, and nothing is sent.
    archive_newest(&running.test).await?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        newest_operation_state(&running.test).await?,
        OperationState::Queued
    );
    assert!(running.provider.applied().is_empty());
    assert_eq!(running.provider.request_count(), requests);

    engine.set_sync_suspended(ACCOUNT, false).await;
    assert!(!engine.sync_suspended(ACCOUNT).await);
    let pushed = eventually(Duration::from_secs(5), || async {
        Ok(newest_operation_state(&running.test).await? == OperationState::Synced)
    })
    .await?;
    assert!(pushed, "the queued change was not pushed after resuming");
    assert_eq!(running.provider.applied().len(), 1);
    engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn a_stopped_worker_leaves_the_outbox_for_the_next_one() -> TestResult {
    let provider = pushing_provider();
    let mut running = start(Arc::clone(&provider), SyncSettings::default()).await?;
    first_synchronization(&mut running.events).await?;
    running.test.engine.stop_sync(ACCOUNT).await;

    archive_newest(&running.test).await?;
    assert!(provider.applied().is_empty());

    let mut events = start_worker(&running.test, &provider, SyncSettings::default()).await?;
    first_synchronization(&mut events).await?;
    let pushed = eventually(Duration::from_secs(5), || async {
        Ok(newest_operation_state(&running.test).await? == OperationState::Synced)
    })
    .await?;
    assert!(pushed, "the queued change was not pushed by the new worker");
    running.test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn a_hint_wakes_the_worker_without_waiting_for_the_poll() -> TestResult {
    let provider = pushing_provider();
    let (channel, signals) = controlled(Duration::from_secs(30));
    provider.offer_channel(channel);
    // Polling is far away, so only the hint can bring the new message in time.
    let settings = SyncSettings {
        poll_interval: Duration::from_secs(300),
        safety_poll_interval: Duration::from_secs(600),
        ..SyncSettings::default()
    };
    let mut running = start(Arc::clone(&provider), settings).await?;
    first_synchronization(&mut running.events).await?;
    let engine = &running.test.engine;
    let notified = eventually(Duration::from_secs(5), || async {
        Ok(engine.notification_mode(ACCOUNT).await == Some(ChannelMode::Notified))
    })
    .await?;
    assert!(notified);
    assert_eq!(inbox_count(&running.test).await?, 1);

    provider.deliver("n", "Second", 20);
    signals.send(ChannelSignal::Hint)?;
    let arrived = eventually(Duration::from_secs(5), || async {
        Ok(inbox_count(&running.test).await? == 2)
    })
    .await?;
    assert!(arrived, "the hint did not trigger a check");
    engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn a_channel_that_fails_silently_is_replaced_by_polling() -> TestResult {
    let provider = pushing_provider();
    // Promises a signal every 100 ms and never sends one.
    let (channel, _kept_open) = controlled(Duration::from_millis(100));
    provider.offer_channel(channel);
    let settings = SyncSettings {
        poll_interval: Duration::from_millis(300),
        safety_poll_interval: Duration::from_secs(600),
        ..SyncSettings::default()
    };
    let mut running = start(Arc::clone(&provider), settings).await?;
    first_synchronization(&mut running.events).await?;
    let engine = &running.test.engine;

    let demoted = eventually(Duration::from_secs(5), || async {
        Ok(engine.notification_mode(ACCOUNT).await == Some(ChannelMode::Polling))
    })
    .await?;
    assert!(demoted, "the silent channel was never detected");

    // Mail still arrives, through the normal poll rather than the 10-minute one.
    provider.deliver("n", "Second", 20);
    let arrived = eventually(Duration::from_secs(5), || async {
        Ok(inbox_count(&running.test).await? == 2)
    })
    .await?;
    assert!(arrived, "polling did not take over");
    engine.stop_sync(ACCOUNT).await;
    Ok(())
}
