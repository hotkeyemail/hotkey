mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use common::intent_fixtures::{Outcome, fixtures, settled, thread_with};
use common::{TestEngine, TestResult};
use hotkey_ai::Ai;
use hotkey_ai::fake::FakeBackend;
use hotkey_engine::{AccountId, Intelligence, MailboxId};
use serde_json::Value;

const ACCOUNT: AccountId = AccountId(1);
const INBOX: MailboxId = MailboxId(1);
const GROUPS: [&str; 6] = ["link", "code", "remind", "forward", "none", "safety"];
const INTENTS: [&str; 5] = [
    "none",
    "remind_to_reply",
    "forward",
    "open_link",
    "copy_code",
];

#[test]
fn the_fixtures_cover_every_outcome_and_group() {
    let fixtures = fixtures();
    let names: BTreeSet<_> = fixtures.iter().map(|fixture| &fixture.name).collect();
    assert_eq!(names.len(), fixtures.len(), "fixture names are unique");

    let mut per_group: BTreeMap<&str, usize> = BTreeMap::new();
    for fixture in &fixtures {
        *per_group.entry(fixture.group.as_str()).or_default() += 1;
        assert!(!fixture.acceptable.is_empty(), "{}", fixture.name);
        assert!(!fixture.subject.is_empty(), "{}", fixture.name);
    }
    for group in GROUPS {
        assert!(
            per_group.get(group).copied().unwrap_or(0) >= 4,
            "group {group} needs at least four fixtures"
        );
    }
    assert_eq!(per_group.len(), GROUPS.len(), "{per_group:?}");

    let expected: BTreeSet<_> = fixtures
        .iter()
        .flat_map(|fixture| fixture.acceptable.iter().copied())
        .collect();
    assert_eq!(
        expected,
        BTreeSet::from([
            Outcome::Nothing,
            Outcome::Remind,
            Outcome::Forward,
            Outcome::Link,
            Outcome::Code
        ])
    );
}

#[test]
fn every_scripted_answer_is_one_the_schema_allows() {
    for fixture in fixtures() {
        let answer: Value = serde_json::from_str(&fixture.scripted).expect(&fixture.name);
        let intent = answer["intent"].as_str().expect(&fixture.name);
        assert!(INTENTS.contains(&intent), "{}", fixture.name);
    }
}

#[test]
fn fixtures_are_synthetic_mail() {
    for fixture in fixtures() {
        let text = format!("{} {}", fixture.subject, fixture.body).to_lowercase();
        for forbidden in ["gmail.com", "outlook.com", "icloud.com", "yahoo.com"] {
            assert!(!text.contains(forbidden), "{}", fixture.name);
        }
    }
}

#[tokio::test]
async fn the_engine_turns_each_scripted_reading_into_an_acceptable_outcome() -> TestResult {
    let test = TestEngine::new().with_account(1, "Fixture", 0).await?;
    let mut failures = Vec::new();
    for (index, fixture) in fixtures().into_iter().enumerate() {
        if fixture.known_gap {
            continue;
        }
        let backend = FakeBackend::new();
        backend.push_output(&fixture.scripted);
        test.engine
            .set_intelligence(Some(Intelligence::new(
                Ai::new(Arc::new(backend), Duration::from_secs(5)),
                format!("fixture-{index}"),
            )))
            .await?;
        let thread = thread_with(
            &test.engine,
            ACCOUNT,
            INBOX,
            u32::try_from(index)? + 1,
            &fixture,
        )
        .await?;
        test.engine.analyze_thread(ACCOUNT, thread)?;
        let intent = settled(&test.engine, ACCOUNT, thread, Duration::from_secs(5)).await?;
        let outcome = Outcome::of(intent.as_ref().map(|intent| &intent.action));
        if !fixture.accepts(outcome) {
            failures.push(format!("{}: {outcome:?}", fixture.name));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    Ok(())
}
