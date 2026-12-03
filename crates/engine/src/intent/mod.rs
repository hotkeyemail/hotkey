mod check;
mod clean;
mod links;
mod task;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use hotkey_ai::{Ai, AiError, BackendFailure, Task as _};
use tokio::task::JoinHandle;

pub use check::ModelCheck;
pub(crate) use task::{Intent, Reading};

use crate::signals::SignalKind;
use crate::store::AccountStore;
use crate::{AccountId, Engine, Error, ThreadId};

const SETTLE: Duration = Duration::from_millis(150);
const MODEL_INPUT_CHARS: usize = 1500;

/// A configured on-device model: the service that runs tasks and a fingerprint of the
/// backend and model, which keys cached results so changing either recomputes them.
#[derive(Clone)]
pub struct Intelligence {
    ai: Arc<Ai>,
    fingerprint: Arc<str>,
}

impl Intelligence {
    fn same_service(&self, other: &Self) -> bool {
        self.fingerprint == other.fingerprint && self.ai.budget() == other.ai.budget()
    }

    pub fn new(ai: Ai, fingerprint: impl Into<String>) -> Self {
        Self {
            ai: Arc::new(ai),
            fingerprint: fingerprint.into().into(),
        }
    }
}

/// What the model suggests doing with a conversation's newest message. Payloads come
/// from deterministic code; the model only names the intent and the words behind it.
#[derive(Clone, PartialEq, Eq)]
pub enum IntentAction {
    RemindToReply,
    Forward,
    OpenLink(String),
    CopyCode(String),
}

#[derive(Clone, PartialEq, Eq)]
pub struct ThreadIntent {
    pub action: IntentAction,
    pub evidence: String,
}

impl fmt::Debug for IntentAction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::RemindToReply => "RemindToReply",
            Self::Forward => "Forward",
            Self::OpenLink(_) => "OpenLink",
            Self::CopyCode(_) => "CopyCode",
        })
    }
}

impl fmt::Debug for ThreadIntent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ThreadIntent")
            .field("action", &self.action)
            .finish_non_exhaustive()
    }
}

/// Where the model stands on a conversation's newest message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntentReading {
    /// No model is configured.
    Off,
    /// The message is waiting for, or being read by, the model.
    Pending,
    /// The model finished, or failed, and this is the suggestion if there is one.
    Settled(Option<ThreadIntent>),
}

impl IntentReading {
    #[must_use]
    pub fn intent(self) -> Option<ThreadIntent> {
        match self {
            Self::Settled(intent) => intent,
            Self::Off | Self::Pending => None,
        }
    }
}

const MAX_REMEMBERED_FAILURES: usize = 256;

#[derive(Default)]
pub(crate) struct Failures(std::sync::Mutex<std::collections::HashMap<(u32, i64), bool>>);

impl Failures {
    fn remember(&self, account: AccountId, message: i64, error: AiError) {
        let repeatable = matches!(
            error,
            AiError::Unavailable(_)
                | AiError::Backend(BackendFailure::Unavailable(_) | BackendFailure::Transport)
        );
        if let Ok(mut failed) = self.0.lock() {
            if failed.len() >= MAX_REMEMBERED_FAILURES {
                failed.clear();
            }
            failed.insert((account.0, message), !repeatable);
        }
    }

    fn is_final(&self, account: AccountId, message: i64) -> bool {
        self.0
            .lock()
            .is_ok_and(|failed| failed.get(&(account.0, message)) == Some(&true))
    }

    fn contains(&self, account: AccountId, message: i64) -> bool {
        self.0
            .lock()
            .is_ok_and(|failed| failed.contains_key(&(account.0, message)))
    }

    fn forget_all(&self) {
        if let Ok(mut failed) = self.0.lock() {
            failed.clear();
        }
    }
}

#[derive(Default)]
pub(crate) struct IntentState {
    configured: Option<Intelligence>,
    running: Option<JoinHandle<()>>,
    failures: Arc<Failures>,
}

impl IntentState {
    fn cancel(&mut self) {
        if let Some(job) = self.running.take() {
            job.abort();
        }
    }
}

fn message_text(subject: &str, body: &str) -> String {
    format!("{}\n\n{}", subject.trim(), clean::clean(body))
}

fn model_input(text: &str) -> &str {
    match text.char_indices().nth(MODEL_INPUT_CHARS) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

impl Engine {
    /// Turns the on-device model on with the given service, or off with `None`. Turning
    /// it off or replacing it cancels the running request; turning it off also deletes
    /// every cached reading in every readable account, trying them all even after a failure.
    /// Asking again deletes what is left; the deletion runs on the writer, so it also
    /// catches a reading that finished while the model was being turned off. Giving the
    /// service that is already running changes nothing, so a saved setting that does not
    /// touch the model never cancels a read. Turning it off again retries a deletion.
    ///
    /// # Errors
    /// Returns an error if a cached reading could not be deleted; the model is off anyway.
    pub async fn set_intelligence(&self, intelligence: Option<Intelligence>) -> Result<(), Error> {
        let disabled = intelligence.is_none();
        {
            let mut state = self.intent_state()?;
            if let (Some(new), Some(current)) = (&intelligence, &state.configured)
                && new.same_service(current)
            {
                return Ok(());
            }
            state.cancel();
            state.failures.forget_all();
            state.configured = intelligence;
        }
        if disabled {
            let mut result = Ok(());
            for (_, store) in self.readable_stores() {
                match store.purge_readings().await {
                    Ok(0) => {}
                    Ok(_) => store.announce_readings(),
                    Err(error) => {
                        result = Err(Error::from(error));
                        store.announce_readings();
                    }
                }
            }
            return result;
        }
        Ok(())
    }

    /// Asks the model to read the conversation's newest message after the selection has
    /// rested briefly. A newer request, or turning the model off, cancels this one. The
    /// result is cached and announced as a mail change; a failed or invalid answer
    /// produces nothing.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub fn analyze_thread(&self, account: AccountId, thread: ThreadId) -> Result<(), Error> {
        let store = self.readable(account)?;
        let mut state = self.intent_state()?;
        state.cancel();
        let Some(intelligence) = state.configured.clone() else {
            return Ok(());
        };
        let failures = Arc::clone(&state.failures);
        state.running = Some(tokio::spawn(async move {
            tokio::time::sleep(SETTLE).await;
            let _ = read_newest(&store, &intelligence, &failures, account, thread).await;
        }));
        Ok(())
    }

    /// What the model made of the conversation's newest message: pending while it waits
    /// to be read, otherwise settled with the suggestion and its payload resolved, or
    /// with nothing when the model chose nothing, failed, or no payload can be found
    /// deterministically.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn thread_intent(
        &self,
        account: AccountId,
        thread: ThreadId,
    ) -> Result<IntentReading, Error> {
        let store = self.readable(account)?;
        let (configured, failures) = {
            let state = self.intent_state()?;
            (state.configured.clone(), Arc::clone(&state.failures))
        };
        let Some(intelligence) = configured else {
            return Ok(IntentReading::Off);
        };
        let Some(newest) = store.newest_complete_message(thread).await? else {
            return Ok(IntentReading::Settled(None));
        };
        if !newest.complete {
            return Ok(IntentReading::Settled(None));
        }
        let Some(stored) = store
            .stored_reading(
                newest.message,
                task::ReadIntent::VERSION,
                &intelligence.fingerprint,
            )
            .await?
        else {
            return Ok(if failures.contains(account, newest.message) {
                IntentReading::Settled(None)
            } else {
                IntentReading::Pending
            });
        };
        let text = message_text(&newest.subject, &newest.body);
        let signals = store.message_signals(newest.message).await?;
        Ok(IntentReading::Settled(resolve(&stored, &text, &signals)))
    }

    fn intent_state(&self) -> Result<std::sync::MutexGuard<'_, IntentState>, Error> {
        self.intent.lock().map_err(|_| Error::SourceUnavailable)
    }
}

async fn read_newest(
    store: &AccountStore,
    intelligence: &Intelligence,
    failures: &Failures,
    account: AccountId,
    thread: ThreadId,
) -> Result<(), Error> {
    let Some(newest) = store.newest_complete_message(thread).await? else {
        return Ok(());
    };
    if !newest.complete {
        return Ok(());
    }
    let cached = store
        .stored_reading(
            newest.message,
            task::ReadIntent::VERSION,
            &intelligence.fingerprint,
        )
        .await?;
    if cached.is_some() {
        return Ok(());
    }
    if failures.is_final(account, newest.message) {
        return Ok(());
    }
    let text = message_text(&newest.subject, &newest.body);
    let reading = match intelligence
        .ai
        .run::<task::ReadIntent>(model_input(&text))
        .await
    {
        Ok(reading) => reading,
        Err(error) => {
            failures.remember(account, newest.message, error);
            store.announce_readings();
            return Ok(());
        }
    };
    let recorded = store
        .record_reading(
            newest.message,
            task::ReadIntent::VERSION,
            &intelligence.fingerprint,
            &reading,
        )
        .await;
    if recorded.is_err() {
        failures.remember(
            account,
            newest.message,
            AiError::Backend(BackendFailure::Transport),
        );
    }
    store.announce_readings();
    Ok(recorded?)
}

fn resolve(
    reading: &Reading,
    input: &str,
    signals: &[crate::signals::Signal],
) -> Option<ThreadIntent> {
    let phrase = reading.phrase.as_deref()?.trim();
    let action = match reading.intent {
        Intent::None => return None,
        Intent::RemindToReply => IntentAction::RemindToReply,
        Intent::Forward => IntentAction::Forward,
        Intent::OpenLink => IntentAction::OpenLink(links::link_near(input, phrase)?),
        Intent::CopyCode => IntentAction::CopyCode(
            signals
                .iter()
                .find(|signal| signal.kind == SignalKind::VerificationCode)?
                .value
                .clone(),
        ),
    };
    Some(ThreadIntent {
        action,
        evidence: phrase.to_owned(),
    })
}
