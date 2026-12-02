#![allow(clippy::unwrap_used)]

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::fake::{FakeBackend, Step};
use crate::schema::validates;
use crate::{
    Ai, AiError, Availability, BackendFailure, Capabilities, Case, Outcome, Task,
    UnavailableReason, run_conformance,
};

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Intent {
    None,
    OpenLink,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Reading {
    intent: Intent,
    phrase: Option<String>,
}

struct Read;

impl Task for Read {
    type Output = Reading;

    const ID: &'static str = "test.read";
    const VERSION: u32 = 1;

    fn instructions() -> &'static str {
        "Name the intent."
    }

    fn schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "intent": {"type": "string", "enum": ["none", "open_link"]},
                "phrase": {"type": "string"},
            },
            "required": ["intent"],
            "additionalProperties": false,
        })
    }

    fn accepts(output: &Reading, input: &str) -> bool {
        output
            .phrase
            .as_deref()
            .is_none_or(|phrase| input.contains(phrase))
    }

    fn describe(output: &Reading) -> String {
        format!("{:?}", output.intent)
    }
}

const BUDGET: Duration = Duration::from_secs(2);

fn service(backend: &FakeBackend) -> Ai {
    Ai::new(Arc::new(backend.clone()), BUDGET)
}

#[tokio::test]
async fn returns_the_validated_output() {
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"open_link","phrase":"sign in"}"#);

    let reading = service(&backend)
        .run::<Read>("Please sign in here")
        .await
        .unwrap();

    assert_eq!(reading.intent, Intent::OpenLink);
    assert_eq!(backend.completed(), 1);
}

#[tokio::test]
async fn sends_instructions_schema_and_input_to_the_backend() {
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"none"}"#);

    service(&backend).run::<Read>("hello").await.unwrap();

    let requests = backend.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].instructions, "Name the intent.");
    assert_eq!(requests[0].input, "hello");
    assert_eq!(requests[0].schema, Read::schema());
}

#[tokio::test]
async fn strips_reasoning_and_fences_before_parsing() {
    let backend = FakeBackend::new();
    backend.push_output("<think>hmm</think>\n```json\n{\"intent\":\"none\"}\n```");

    let reading = service(&backend).run::<Read>("hello").await.unwrap();

    assert_eq!(reading.intent, Intent::None);
}

#[tokio::test]
async fn rejects_output_that_is_not_json() {
    let backend = FakeBackend::new();
    backend.push_output("I think it is a link");

    let result = service(&backend).run::<Read>("hello").await;

    assert_eq!(result.unwrap_err(), AiError::InvalidOutput);
}

#[tokio::test]
async fn rejects_output_with_unknown_members_or_values() {
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"none","extra":1}"#);
    backend.push_output(r#"{"intent":"delete"}"#);
    let ai = service(&backend);

    assert_eq!(
        ai.run::<Read>("hello").await.unwrap_err(),
        AiError::InvalidOutput
    );
    assert_eq!(
        ai.run::<Read>("hello").await.unwrap_err(),
        AiError::InvalidOutput
    );
}

#[tokio::test]
async fn rejects_a_phrase_that_is_not_in_the_input() {
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"open_link","phrase":"click evil.example"}"#);

    let result = service(&backend).run::<Read>("Please sign in here").await;

    assert_eq!(result.unwrap_err(), AiError::Rejected);
}

#[tokio::test]
async fn maps_backend_failures_without_text() {
    let backend = FakeBackend::new();
    backend.push(Step::Fail(BackendFailure::Transport));
    backend.push(Step::Fail(BackendFailure::Unavailable(
        UnavailableReason::NotReady,
    )));
    let ai = service(&backend);

    assert_eq!(
        ai.run::<Read>("hello").await.unwrap_err(),
        AiError::Backend(BackendFailure::Transport)
    );
    assert_eq!(
        ai.run::<Read>("hello").await.unwrap_err(),
        AiError::Unavailable(UnavailableReason::NotReady)
    );
}

#[tokio::test]
async fn unavailable_backend_is_not_called() {
    let backend = FakeBackend::new()
        .with_availability(Availability::Unavailable(UnavailableReason::NotSupported));

    let result = service(&backend).run::<Read>("hello").await;

    assert_eq!(
        result.unwrap_err(),
        AiError::Unavailable(UnavailableReason::NotSupported)
    );
    assert!(backend.requests().is_empty());
}

#[tokio::test]
async fn blank_input_is_not_sent() {
    let backend = FakeBackend::new();

    let result = service(&backend).run::<Read>("  \n ").await;

    assert_eq!(result.unwrap_err(), AiError::EmptyInput);
    assert!(backend.requests().is_empty());
}

#[tokio::test]
async fn input_is_cut_to_the_context_window() {
    let backend = FakeBackend::new().with_capabilities(Capabilities {
        context_tokens: NonZeroUsize::new(600).unwrap(),
        max_concurrency: NonZeroUsize::MIN,
    });
    backend.push_output(r#"{"intent":"none"}"#);

    service(&backend)
        .run::<Read>(&"a".repeat(10_000))
        .await
        .unwrap();

    let sent = &backend.requests()[0].input;
    assert!(sent.len() < 1032);
    assert!(!sent.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_slow_backend_exceeds_the_budget() {
    let backend = FakeBackend::new();
    backend.push(Step::Delayed(
        Duration::from_secs(5),
        r#"{"intent":"none"}"#.to_owned(),
    ));

    let result = service(&backend).run::<Read>("hello").await;

    assert_eq!(result.unwrap_err(), AiError::BudgetExceeded);
    assert_eq!(backend.cancelled(), 1);
}

#[tokio::test(start_paused = true)]
async fn dropping_the_request_cancels_the_backend() {
    let backend = FakeBackend::new();
    backend.push(Step::Hang);
    let ai = service(&backend);

    let request = ai.run::<Read>("hello");
    let outcome = tokio::time::timeout(Duration::from_millis(10), request).await;

    assert!(outcome.is_err());
    assert_eq!(backend.cancelled(), 1);
    assert_eq!(backend.completed(), 0);
}

#[tokio::test(start_paused = true)]
async fn requests_run_one_at_a_time_when_the_backend_allows_one() {
    let backend = FakeBackend::new();
    for _ in 0..2 {
        backend.push(Step::Delayed(
            Duration::from_millis(100),
            r#"{"intent":"none"}"#.to_owned(),
        ));
    }
    let ai = service(&backend);
    let started = Instant::now();

    let (first, second) = tokio::join!(ai.run::<Read>("one"), ai.run::<Read>("two"));

    assert!(first.is_ok() && second.is_ok());
    assert!(started.elapsed() >= Duration::from_millis(200));
}

#[test]
fn schema_and_serde_type_agree() {
    let schema = Read::schema();
    let samples = [
        (json!({"intent": "none"}), true),
        (json!({"intent": "open_link", "phrase": "x"}), true),
        (json!({"intent": "delete"}), false),
        (json!({"phrase": "x"}), false),
        (json!({"intent": "none", "extra": 1}), false),
        (json!({"intent": "none", "phrase": 3}), false),
    ];
    for (sample, expected) in samples {
        assert_eq!(validates(&schema, &sample), expected, "{sample}");
        assert_eq!(
            serde_json::from_value::<Reading>(sample.clone()).is_ok(),
            expected,
            "{sample}"
        );
    }
}

#[tokio::test]
async fn conformance_reports_each_case() {
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"open_link"}"#);
    backend.push_output(r#"{"intent":"none"}"#);
    backend.push_output("nonsense");
    let cases = [
        Case::<Read> {
            name: "login link",
            input: "Sign in: https://example.com/login".to_owned(),
            expect: |reading| reading.intent == Intent::OpenLink,
        },
        Case::<Read> {
            name: "plain fyi",
            input: "Lunch moved to noon".to_owned(),
            expect: |reading| reading.intent == Intent::OpenLink,
        },
        Case::<Read> {
            name: "garbage",
            input: "anything".to_owned(),
            expect: |_| true,
        },
    ];

    let report = run_conformance::<Read>(&service(&backend), &cases).await;

    assert!(!report.passed());
    let outcomes: Vec<_> = report.cases.iter().map(|case| case.outcome).collect();
    assert_eq!(
        outcomes,
        [
            Outcome::Passed,
            Outcome::WrongOutput,
            Outcome::Failed(AiError::InvalidOutput)
        ]
    );
    assert_eq!(report.failures().count(), 2);
}

#[tokio::test(start_paused = true)]
async fn conformance_fails_a_case_that_hits_the_budget() {
    let backend = FakeBackend::new();
    backend.push(Step::Hang);
    let cases = [Case::<Read> {
        name: "slow",
        input: "hello".to_owned(),
        expect: |_| true,
    }];

    let report = run_conformance::<Read>(&service(&backend), &cases).await;

    assert_eq!(
        report.cases[0].outcome,
        Outcome::Failed(AiError::BudgetExceeded)
    );
}

#[tokio::test(start_paused = true)]
async fn the_budget_includes_waiting_for_a_slot() {
    let backend = FakeBackend::new();
    for _ in 0..2 {
        backend.push(Step::Delayed(
            Duration::from_millis(1500),
            r#"{"intent":"none"}"#.to_owned(),
        ));
    }
    let ai = service(&backend);

    let (first, second) = tokio::join!(ai.run::<Read>("one"), ai.run::<Read>("two"));

    assert!(first.is_ok());
    assert_eq!(second.unwrap_err(), AiError::BudgetExceeded);
}

#[tokio::test]
async fn journals_a_success_without_the_input_text() {
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"open_link","phrase":"sign in"}"#);
    let ai = service(&backend).capturing_detail(false);

    ai.run::<Read>("Please sign in here").await.unwrap();

    let runs = ai.recent_runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].task, "test.read");
    assert_eq!(runs[0].task_version, 1);
    assert_eq!(runs[0].outcome, Ok("OpenLink".to_owned()));
    assert_eq!(runs[0].input_chars, 19);
    assert_eq!(runs[0].sent_chars, 19);
    assert!(!runs[0].truncated());
}

#[tokio::test]
async fn journals_the_prompt_and_response_when_capturing() {
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"open_link","phrase":"sign in"}"#);
    let ai = service(&backend).capturing_detail(true);

    ai.run::<Read>("Please sign in here").await.unwrap();

    let detail = ai.recent_runs()[0].detail.clone().unwrap();
    assert_eq!(detail.instructions, "Name the intent.");
    assert_eq!(detail.input, "Please sign in here");
    assert_eq!(detail.schema, Read::schema().to_string());
    assert_eq!(
        detail.response.as_deref(),
        Some(r#"{"intent":"open_link","phrase":"sign in"}"#)
    );
}

#[tokio::test]
async fn keeps_the_response_of_a_rejected_answer() {
    let backend = FakeBackend::new();
    backend.push_output("I think it is a link");
    let ai = service(&backend).capturing_detail(true);

    ai.run::<Read>("hello").await.unwrap_err();

    let detail = ai.recent_runs()[0].detail.clone().unwrap();
    assert_eq!(detail.response.as_deref(), Some("I think it is a link"));
}

#[tokio::test]
async fn keeps_no_text_unless_capturing() {
    let backend = FakeBackend::new();
    backend.push_output(r#"{"intent":"none"}"#);
    let ai = service(&backend).capturing_detail(false);

    ai.run::<Read>("hello").await.unwrap();

    assert_eq!(ai.recent_runs()[0].detail, None);
}

#[tokio::test]
async fn journals_each_failure_kind() {
    let backend = FakeBackend::new();
    backend.push_output("not json");
    backend.push_output(r#"{"intent":"open_link","phrase":"click evil.example"}"#);
    let ai = service(&backend);

    ai.run::<Read>("hello").await.unwrap_err();
    ai.run::<Read>("hello").await.unwrap_err();
    ai.run::<Read>("   ").await.unwrap_err();

    let outcomes: Vec<_> = ai
        .recent_runs()
        .into_iter()
        .map(|run| run.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [
            Err(AiError::EmptyInput),
            Err(AiError::Rejected),
            Err(AiError::InvalidOutput)
        ]
    );
}

#[tokio::test]
async fn journal_keeps_only_the_newest_runs() {
    let backend = FakeBackend::new();
    let ai = service(&backend);
    for _ in 0..60 {
        backend.push_output(r#"{"intent":"none"}"#);
        ai.run::<Read>("hello").await.unwrap();
    }

    let runs = ai.recent_runs();
    assert_eq!(runs.len(), 50);
    assert_eq!(runs[0].sequence, 59);
    assert_eq!(runs[49].sequence, 10);
}
