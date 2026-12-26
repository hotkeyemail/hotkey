//! Phase 2 acceptance: the first mail arrives within minutes and inside the
//! provider's quota, and history never gets in the way of the person's own work.
//!
//! The scheduling tests run the real worker, store and request budget against a
//! Gmail-like provider that charges quota units and takes time (see
//! `common::sim_gmail`), in real time with the allowance scaled up: SQLite runs on
//! its own threads, which a paused clock cannot drive. The first-run timing needs
//! minutes of allowance, so it is checked on the budget alone with the paused clock,
//! with the exact request mix the engine's own test asserts.
mod common;

use std::error::Error;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use common::sim_gmail::SimGmail;
use common::{TestEngine, TestResult, profile};
use hotkey_engine::budget::{BudgetConfig, Lane, RequestBudget};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Change, Command, ConversationScope, Engine, MessageId, MessageTarget, Outcome,
    PagePosition, PageRequest, SyncCoverage, SyncEvent, SyncSettings,
};
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio::time::Instant;

const ACCOUNT: AccountId = AccountId(1);
const INBOX: ConversationScope<'static> = ConversationScope::Mailbox {
    account: ACCOUNT,
    mailbox: None,
};
/// A typical round trip to the provider.
const LATENCY: Duration = Duration::from_millis(250);
/// A scheduling test's allowance, multiplied so that quota is never what it waits for.
const FAST: u32 = 1_000;

fn settings() -> SyncSettings {
    SyncSettings {
        // The first screen of complete conversations is not what these tests are about.
        recent_messages: 0,
        ..SyncSettings::default()
    }
}

struct Running {
    test: TestEngine,
    provider: SimGmail,
    events: mpsc::UnboundedReceiver<SyncEvent>,
}

impl Running {
    fn engine(&self) -> &Engine {
        &self.test.engine
    }

    async fn stop(self) {
        self.test.engine.stop_sync(ACCOUNT).await;
    }
}

async fn start(provider: SimGmail, settings: SyncSettings) -> Result<Running, Box<dyn Error>> {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Simulated", provider.capabilities()))
        .await?;
    let (sender, events) = mpsc::unbounded_channel();
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::new(provider.clone()) as Arc<dyn MailProvider>,
            settings,
            Arc::new(move |_, event| {
                let _ = sender.send(event);
            }),
        )
        .await?;
    Ok(Running {
        test,
        provider,
        events,
    })
}

/// Checks `condition` every few milliseconds and returns how long it took to hold,
/// or `None` if it did not within `limit`.
async fn holds_within<Condition, Check>(
    limit: Duration,
    mut condition: Condition,
) -> Result<Option<Duration>, Box<dyn Error>>
where
    Condition: FnMut() -> Check,
    Check: Future<Output = Result<bool, Box<dyn Error>>>,
{
    let started = Instant::now();
    while started.elapsed() <= limit {
        if condition().await? {
            return Ok(Some(started.elapsed()));
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    Ok(None)
}

/// The oldest Inbox message currently stored; the provider starts a thread for each.
async fn oldest_message(engine: &Engine) -> Result<MessageId, Box<dyn Error>> {
    let mut position = PagePosition::Newest;
    loop {
        let page = engine
            .conversation_page(INBOX, PageRequest::new(position, 100)?)
            .await?;
        match page.older {
            Some(older) => position = PagePosition::OlderThan(older),
            None => {
                let oldest = page.conversations.last().ok_or("an empty inbox")?;
                return Ok(oldest.latest.id);
            }
        }
    }
}

async fn record_change(engine: &Engine) -> Result<(), Box<dyn Error>> {
    let newest = engine
        .conversation_page(INBOX, PageRequest::newest(1)?)
        .await?;
    let Outcome::Recorded { .. } = engine
        .execute(Command {
            target: MessageTarget {
                account_id: ACCOUNT,
                message_id: newest.conversations[0].latest.id,
            },
            change: Change::SetUnread(false),
        })
        .await?
    else {
        return Err("the change was not recorded".into());
    };
    Ok(())
}

/// The first-run plan, in requests: ten listing pages and a thousand metadata reads
/// (phase A), then five hundred raw reads (phase B), three at a time on the backfill
/// lane at the first-run share. Only the budget and the clock are involved, so the
/// paused clock is exact; `a_run_asks_for_...` below checks the engine issues this mix.
#[tokio::test(start_paused = true)]
async fn the_first_run_plan_fits_five_and_ten_minutes_inside_the_quota() {
    async fn run(
        budget: &Arc<RequestBudget>,
        spent: &Arc<std::sync::Mutex<Vec<(Duration, u32)>>>,
        origin: Instant,
        requests: Vec<u32>,
    ) {
        let places = Arc::new(tokio::sync::Semaphore::new(3));
        let mut tasks = JoinSet::new();
        for units in requests {
            let (budget, spent, places) =
                (Arc::clone(budget), Arc::clone(spent), Arc::clone(&places));
            let place = places.acquire_owned().await.expect("open");
            tasks.spawn(async move {
                budget.acquire(Lane::Backfill, units).await;
                spent
                    .lock()
                    .expect("not poisoned")
                    .push((origin.elapsed(), units));
                tokio::time::sleep(LATENCY).await;
                drop(place);
            });
        }
        while tasks.join_next().await.is_some() {}
    }

    let budget = Arc::new(RequestBudget::new(BudgetConfig::new(6_000, 300), 80));
    budget.set_share(90);
    let spent = Arc::new(std::sync::Mutex::new(Vec::new()));
    let origin = Instant::now();
    let mut first_batch = vec![5; 10];
    first_batch.extend(vec![20; 1_000]);
    run(&budget, &spent, origin, first_batch).await;
    let listed = origin.elapsed();
    run(&budget, &spent, origin, vec![60; 500]).await;
    let downloaded = origin.elapsed();

    assert!(
        listed <= Duration::from_secs(5 * 60),
        "listed after {listed:?}"
    );
    assert!(
        downloaded <= Duration::from_secs(10 * 60),
        "downloaded after {downloaded:?}"
    );
    // However it was paced, no minute went over the provider's quota.
    let spent = spent.lock().expect("not poisoned");
    for (start, _) in spent.iter() {
        let minute: u32 = spent
            .iter()
            .filter(|(at, _)| at >= start && *at < *start + Duration::from_secs(60))
            .map(|(_, units)| units)
            .sum();
        assert!(minute <= 6_000, "a minute carried {minute} units");
    }
}

#[tokio::test]
async fn a_run_asks_for_the_first_run_share_then_the_steady_one_and_downloads_each_message_once()
-> TestResult {
    let run = start(
        SimGmail::new(150, 40, 30, Duration::from_millis(2), FAST),
        SyncSettings {
            first_batch_messages: 100,
            prioritized_bodies: 50,
            ..settings()
        },
    )
    .await?;
    holds_within(Duration::from_secs(60), || async {
        Ok(run.engine().sync_coverage(ACCOUNT).await? == SyncCoverage::Complete)
    })
    .await?
    .ok_or("history did not complete")?;

    assert_eq!(run.engine().stored_message_count(ACCOUNT).await?, 220);
    // The person waits for the first batch and its bodies, so they get the larger
    // share; history after that gets the steady one.
    assert_eq!(run.provider.shares(), [80, 90, 80]);
    let calls = run.provider.calls();
    let count = |kind: &str| calls.iter().filter(|call| call.kind == kind).count();
    assert_eq!(
        count("heads"),
        100,
        "headers for the first batch, once each"
    );
    assert_eq!(count("raw"), 50, "bodies of the newest fifty");
    assert_eq!(count("full"), 170, "everything else in one fetch each");
    // A message's body is downloaded once: by the newest-bodies phase or by history.
    let mut bodies = std::collections::BTreeMap::<&str, u32>::new();
    for call in calls
        .iter()
        .filter(|call| matches!(call.kind, "raw" | "full"))
    {
        *bodies.entry(call.reference.as_str()).or_default() += 1;
    }
    assert_eq!(bodies.len(), 220);
    assert!(bodies.values().all(|times| *times == 1), "{bodies:?}");
    // History runs Inbox first, then Sent, then Spam last.
    let position = |prefix: &str| -> f64 {
        let indexes: Vec<usize> = calls
            .iter()
            .filter(|call| call.kind == "full")
            .enumerate()
            .filter(|(_, call)| call.reference.starts_with(prefix))
            .map(|(index, _)| index)
            .collect();
        indexes.iter().sum::<usize>() as f64 / indexes.len() as f64
    };
    assert!(position("i") < position("s") && position("s") < position("x"));
    // Requests overlap, within the places a background lane may take.
    assert!(
        (2..=3).contains(&run.provider.most_in_flight()),
        "{} in flight",
        run.provider.most_in_flight()
    );
    run.stop().await;
    Ok(())
}

#[tokio::test]
async fn a_queued_change_reaches_the_provider_within_a_second_while_history_downloads() -> TestResult
{
    let run = start(
        SimGmail::new(1_500, 0, 0, Duration::from_millis(20), FAST),
        settings(),
    )
    .await?;
    holds_within(Duration::from_secs(30), || async {
        Ok(run.engine().stored_message_count(ACCOUNT).await? >= 200)
    })
    .await?
    .ok_or("downloading did not start")?;
    assert!(
        run.engine().sync_coverage(ACCOUNT).await? != SyncCoverage::Complete,
        "history is still downloading"
    );

    let before = Instant::now();
    record_change(run.engine()).await?;
    holds_within(Duration::from_secs(5), || async {
        Ok(!run.provider.applied_at().is_empty())
    })
    .await?
    .ok_or("the change never reached the provider")?;
    let waited = run.provider.applied_at()[0].duration_since(before);
    assert!(
        waited <= Duration::from_secs(1),
        "the change waited {waited:?} behind downloading"
    );
    run.stop().await;
    Ok(())
}

#[tokio::test]
async fn throttled_history_backs_off_alone_and_does_not_take_the_account_offline() -> TestResult {
    let mut run = start(
        SimGmail::new(1_500, 0, 0, Duration::from_millis(20), FAST),
        SyncSettings {
            max_backoff: Duration::from_millis(300),
            ..settings()
        },
    )
    .await?;
    holds_within(Duration::from_secs(30), || async {
        Ok(run.engine().stored_message_count(ACCOUNT).await? >= 200)
    })
    .await?
    .ok_or("downloading did not start")?;

    // The provider refuses history for a while.
    run.provider.throttle_backfill_for(Duration::from_secs(2));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let before = Instant::now();
    record_change(run.engine()).await?;
    holds_within(Duration::from_secs(5), || async {
        Ok(!run.provider.applied_at().is_empty())
    })
    .await?
    .ok_or("the change never reached the provider during the throttling")?;
    assert!(run.provider.applied_at()[0].duration_since(before) <= Duration::from_secs(1));

    // Afterwards history carries on from where it was.
    let stored = run.engine().stored_message_count(ACCOUNT).await?;
    holds_within(Duration::from_secs(30), || async {
        Ok(run.engine().stored_message_count(ACCOUNT).await? > stored + 300)
    })
    .await?
    .ok_or("history did not resume after the throttling")?;
    assert!(run.provider.throttled() > 0, "the provider did throttle");
    while let Ok(event) = run.events.try_recv() {
        assert_ne!(
            event,
            SyncEvent::Retrying,
            "throttled history is not the connection failing"
        );
    }
    run.stop().await;
    Ok(())
}

#[tokio::test]
async fn an_opened_message_downloads_its_body_ahead_of_history() -> TestResult {
    // Slow enough that the newest bodies are still downloading when the message is
    // opened: 20 times the quota is about two thousand units a second.
    let run = start(
        SimGmail::new(400, 0, 0, Duration::from_millis(100), 20),
        SyncSettings {
            first_batch_messages: 300,
            prioritized_bodies: 100,
            ..settings()
        },
    )
    .await?;
    holds_within(Duration::from_secs(30), || async {
        Ok(run.engine().stored_message_count(ACCOUNT).await? >= 300)
    })
    .await?
    .ok_or("the first batch was not listed")?;

    // The oldest of the three hundred is outside the newest hundred, which download
    // first, so only the person's request brings its body now.
    let oldest = oldest_message(run.engine()).await?;
    assert!(!run.engine().message(ACCOUNT, oldest).await?.body_complete);
    run.engine().request_body(ACCOUNT, oldest).await?;
    let waited = holds_within(Duration::from_secs(5), || async {
        Ok(run.engine().message(ACCOUNT, oldest).await?.body_complete)
    })
    .await?
    .ok_or("the opened message's body did not arrive")?;
    assert!(waited <= Duration::from_secs(2), "took {waited:?}");
    let foreground: Vec<_> = run
        .provider
        .calls()
        .into_iter()
        .filter(|call| call.lane == Lane::Foreground)
        .collect();
    assert_eq!(foreground.len(), 1, "one fetch, as the person's own work");
    assert_eq!(foreground[0].kind, "raw");
    run.stop().await;
    Ok(())
}
