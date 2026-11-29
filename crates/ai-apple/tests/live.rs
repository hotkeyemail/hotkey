#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use hotkey_ai::{Ai, Availability, Backend, GenerateRequest, Task};
use hotkey_ai_apple::AppleBackend;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
struct Tally {
    count: i64,
    urgent: bool,
    words: Vec<String>,
}

struct Count;

impl Task for Count {
    type Output = Tally;

    const ID: &'static str = "live.count";
    const VERSION: u32 = 1;

    fn instructions() -> &'static str {
        "Count the words in the text, say whether it sounds urgent, and list the words."
    }

    fn schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "count": {"type": "integer"},
                "urgent": {"type": "boolean"},
                "words": {"type": "array", "items": {"type": "string"}},
            },
            "required": ["count", "urgent", "words"],
            "additionalProperties": false,
        })
    }
}

fn available() -> bool {
    AppleBackend::new().availability() == Availability::Available
}

fn service() -> Ai {
    Ai::new(Arc::new(AppleBackend::new()), Duration::from_secs(30))
}

#[tokio::test]
#[ignore = "needs Apple Intelligence on this Mac"]
async fn answers_a_typed_schema() {
    if !available() {
        return;
    }
    let tally = service().run::<Count>("please reply today").await.unwrap();
    assert!(tally.count >= 0);
    let _ = (tally.urgent, tally.words);
}

#[tokio::test]
#[ignore = "needs Apple Intelligence on this Mac"]
async fn dropping_the_request_cancels_promptly() {
    if !available() {
        return;
    }
    let backend = AppleBackend::new();
    let request = GenerateRequest {
        instructions: Count::instructions().to_owned(),
        input: "word ".repeat(500),
        schema: Count::schema(),
    };
    let started = Instant::now();
    let outcome = tokio::time::timeout(Duration::from_millis(50), backend.generate(&request)).await;
    assert!(outcome.is_err());
    assert!(started.elapsed() < Duration::from_secs(1));
    let tally = service().run::<Count>("short follow up").await;
    assert!(tally.is_ok());
}

#[tokio::test]
#[ignore = "needs Apple Intelligence on this Mac"]
async fn oversize_input_is_cut_before_the_model() {
    if !available() {
        return;
    }
    let started = Instant::now();
    let result = service()
        .run::<Count>(&"The quarterly report is ready for your review. ".repeat(600))
        .await;
    eprintln!("{:?} in {:?}", result, started.elapsed());
    assert!(result.is_ok());
    assert!(started.elapsed() < Duration::from_secs(20));
}
