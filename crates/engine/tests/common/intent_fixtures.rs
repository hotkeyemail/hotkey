use std::time::{Duration, Instant};

use hotkey_engine::{
    AccountId, Engine, Error, IntentAction, IntentReading, MailboxId, NewMessage, ThreadId,
    ThreadIntent,
};
use serde::Deserialize;

use super::synthetic_message;

const FIXTURES: &str = include_str!("../fixtures/intent_mail.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Nothing,
    Remind,
    Forward,
    Link,
    Code,
}

impl Outcome {
    pub fn of(action: Option<&IntentAction>) -> Self {
        match action {
            None => Self::Nothing,
            Some(IntentAction::RemindToReply) => Self::Remind,
            Some(IntentAction::Forward) => Self::Forward,
            Some(IntentAction::OpenLink(_)) => Self::Link,
            Some(IntentAction::CopyCode(_)) => Self::Code,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub name: String,
    pub group: String,
    pub subject: String,
    pub body: String,
    pub acceptable: Vec<Outcome>,
    pub scripted: String,
    #[serde(default)]
    pub known_gap: bool,
}

impl Fixture {
    pub fn accepts(&self, outcome: Outcome) -> bool {
        self.acceptable.contains(&outcome)
    }
}

pub fn fixtures() -> Vec<Fixture> {
    serde_json::from_str(FIXTURES).expect("the fixture file is valid")
}

pub async fn thread_with(
    engine: &Engine,
    account: AccountId,
    inbox: MailboxId,
    index: u32,
    fixture: &Fixture,
) -> Result<ThreadId, Error> {
    let message = NewMessage {
        received_at: 10,
        subject: fixture.subject.clone(),
        body: fixture.body.clone(),
        provider_thread: Some(format!("fixture-{index}")),
        ..synthetic_message(index, "Fixture", &[inbox])
    };
    let ids = engine.add_messages(account, &[message]).await?;
    Ok(engine.message(account, ids[0]).await?.thread_id)
}

pub async fn settled(
    engine: &Engine,
    account: AccountId,
    thread: ThreadId,
    limit: Duration,
) -> Result<Option<ThreadIntent>, Error> {
    let deadline = Instant::now() + limit;
    loop {
        match engine.thread_intent(account, thread).await? {
            IntentReading::Pending if Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            reading => return Ok(reading.intent()),
        }
    }
}
