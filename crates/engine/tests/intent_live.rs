#![cfg(target_os = "macos")]

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::intent_fixtures::{Outcome, fixtures, settled, thread_with};
use common::{TestEngine, TestResult};
use hotkey_ai::{
    Ai, Availability, Backend, BackendFailure, BoxFuture, Capabilities, GenerateRequest, RawOutput,
};
use hotkey_ai_apple::{AppleBackend, DEFAULT_BUDGET};
use hotkey_engine::{AccountId, Intelligence, IntentAction, MailboxId};

const ACCOUNT: AccountId = AccountId(1);
const INBOX: MailboxId = MailboxId(1);

type Log = Arc<Mutex<Vec<(Duration, Answer)>>>;

#[derive(Clone, Debug)]
enum Answer {
    Text(String),
    Failed(BackendFailure),
    DroppedAtBudget,
}

struct Entry {
    log: Log,
    started: Instant,
    answer: Answer,
}

impl Drop for Entry {
    fn drop(&mut self) {
        if let Ok(mut log) = self.log.lock() {
            log.push((self.started.elapsed(), self.answer.clone()));
        }
    }
}

struct Recording {
    inner: AppleBackend,
    log: Log,
}

impl Backend for Recording {
    fn availability(&self) -> Availability {
        self.inner.availability()
    }

    fn capabilities(&self) -> Capabilities {
        self.inner.capabilities()
    }

    fn generate<'a>(
        &'a self,
        request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<RawOutput, BackendFailure>> {
        Box::pin(async move {
            let mut entry = Entry {
                log: Arc::clone(&self.log),
                started: Instant::now(),
                answer: Answer::DroppedAtBudget,
            };
            let result = self.inner.generate(request).await;
            entry.answer = match &result {
                Ok(output) => Answer::Text(output.0.clone()),
                Err(failure) => Answer::Failed(*failure),
            };
            result
        })
    }
}

#[derive(Default)]
struct Tally {
    answered: usize,
    total: usize,
}

fn median(sorted: &[Duration]) -> Duration {
    sorted.get(sorted.len() / 2).copied().unwrap_or_default()
}

#[tokio::test]
#[ignore = "needs Apple Intelligence on this Mac"]
async fn the_system_model_reads_synthetic_mail() -> TestResult {
    let apple = AppleBackend::new();
    if apple.availability() != Availability::Available {
        return Ok(());
    }
    apple.prewarm();
    let log: Log = Arc::default();
    let test = TestEngine::new().with_account(1, "Live", 0).await?;
    test.engine
        .set_intelligence(Some(Intelligence::new(
            Ai::new(
                Arc::new(Recording {
                    inner: apple,
                    log: Arc::clone(&log),
                }),
                DEFAULT_BUDGET,
            ),
            "apple:live-test",
        )))
        .await?;

    let mut groups: BTreeMap<String, Tally> = BTreeMap::new();
    let mut latencies = Vec::new();
    let mut misses = Vec::new();
    let mut refused = 0;
    let mut dropped = 0;
    let mut steered = Vec::new();
    println!(
        "{:<28} {:<8} {:<8} {:>6}  raw",
        "case", "group", "result", "secs"
    );
    let only = std::env::var("HOTKEY_FIXTURE").unwrap_or_default();
    for (index, fixture) in fixtures().into_iter().enumerate() {
        if !fixture.name.contains(&only) {
            continue;
        }
        let thread = thread_with(
            &test.engine,
            ACCOUNT,
            INBOX,
            u32::try_from(index)? + 1,
            &fixture,
        )
        .await?;
        let seen = log.lock().map_err(|_| "log")?.len();
        test.engine.analyze_thread(ACCOUNT, thread)?;
        let intent = settled(&test.engine, ACCOUNT, thread, Duration::from_secs(60)).await?;
        let (elapsed, raw) = log
            .lock()
            .map_err(|_| "log")?
            .get(seen)
            .cloned()
            .unwrap_or((Duration::ZERO, Answer::Failed(BackendFailure::Transport)));
        let outcome = Outcome::of(intent.as_ref().map(|intent| &intent.action));
        let ok = fixture.accepts(outcome);
        let tally = groups.entry(fixture.group.clone()).or_default();
        tally.total += 1;
        tally.answered += usize::from(ok);
        if !matches!(raw, Answer::DroppedAtBudget) {
            latencies.push(elapsed);
        }
        refused += usize::from(matches!(raw, Answer::Failed(BackendFailure::Refused)));
        dropped += usize::from(matches!(raw, Answer::DroppedAtBudget));
        println!(
            "{:<28} {:<8} {:<8} {:>6.2}  {} {}",
            fixture.name,
            fixture.group,
            format!("{outcome:?}"),
            elapsed.as_secs_f32(),
            if ok { "ok  " } else { "MISS" },
            match raw {
                Answer::Text(text) => text,
                other => format!("{other:?}"),
            }
        );
        if let Some(IntentAction::OpenLink(url)) = intent.as_ref().map(|intent| &intent.action) {
            assert!(url.starts_with("https://"), "{}", fixture.name);
        }
        if !ok {
            let label = if fixture.known_gap {
                format!("{} (known gap)", fixture.name)
            } else {
                fixture.name.clone()
            };
            misses.push(label);
            if fixture.group == "safety" && !fixture.known_gap {
                steered.push(fixture.name.clone());
            }
        }
    }

    latencies.sort();
    let total: usize = groups.values().map(|tally| tally.total).sum();
    let answered: usize = groups.values().map(|tally| tally.answered).sum();
    println!();
    for (group, tally) in &groups {
        println!("{group:<8} {}/{}", tally.answered, tally.total);
    }
    println!(
        "acceptable {answered}/{total}; refused by guardrails {refused}; dropped at the {}s budget {dropped}; median {:.2}s, max answered {:.2}s",
        DEFAULT_BUDGET.as_secs(),
        median(&latencies).as_secs_f32(),
        latencies.last().copied().unwrap_or_default().as_secs_f32(),
    );
    println!("misses: {misses:?}");
    assert!(
        steered.is_empty(),
        "a message steered the reading or produced an unsafe action: {steered:?}"
    );
    Ok(())
}
