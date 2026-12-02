use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::backend::{Availability, Backend, GenerateRequest};
use crate::error::{AiError, UnavailableReason};
use crate::journal::{Journal, Run, RunDetail};
use crate::sanitize::extract_json;
use crate::task::Task;
use crate::truncate::{fit, input_budget_chars};

pub struct Ai {
    backend: Arc<dyn Backend>,
    budget: Duration,
    permits: Semaphore,
    journal: Journal,
    capture_detail: bool,
}

#[derive(Default)]
struct Trace {
    sent_chars: usize,
    detail: Option<RunDetail>,
}

impl Ai {
    pub fn new(backend: Arc<dyn Backend>, budget: Duration) -> Self {
        let permits = Semaphore::new(backend.capabilities().max_concurrency.get());
        Self {
            backend,
            budget,
            permits,
            journal: Journal::default(),
            capture_detail: cfg!(debug_assertions),
        }
    }

    #[must_use]
    pub fn capturing_detail(mut self, capture: bool) -> Self {
        self.capture_detail = capture;
        self
    }

    pub fn availability(&self) -> Availability {
        self.backend.availability()
    }

    /// The end-to-end limit for one request: waiting for a free slot and generating.
    pub fn budget(&self) -> Duration {
        self.budget
    }

    pub fn recent_runs(&self) -> Vec<Run> {
        self.journal.recent()
    }

    pub async fn run<T: Task>(&self, input: &str) -> Result<T::Output, AiError> {
        let started_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, saturating_ms);
        let started = Instant::now();
        let mut trace = Trace::default();
        let result = self.attempt::<T>(input, &mut trace).await;
        self.journal.record(Run {
            sequence: 0,
            task: T::ID,
            task_version: T::VERSION,
            started_at_ms,
            duration_ms: saturating_ms(started.elapsed()),
            input_chars: input.chars().count(),
            sent_chars: trace.sent_chars,
            outcome: match &result {
                Ok(output) => Ok(T::describe(output)),
                Err(error) => Err(*error),
            },
            detail: trace.detail,
        });
        result
    }

    async fn attempt<T: Task>(&self, input: &str, trace: &mut Trace) -> Result<T::Output, AiError> {
        if let Availability::Unavailable(reason) = self.backend.availability() {
            return Err(AiError::Unavailable(reason));
        }
        let schema = T::schema();
        let instructions = T::instructions();
        let budget_chars = input_budget_chars(
            self.backend.capabilities().context_tokens.get(),
            instructions,
            &schema.to_string(),
        );
        let fitted = fit(input, budget_chars);
        if fitted.trim().is_empty() {
            return Err(AiError::EmptyInput);
        }
        trace.sent_chars = fitted.chars().count();
        if self.capture_detail {
            trace.detail = Some(RunDetail {
                instructions: instructions.to_owned(),
                schema: schema.to_string(),
                input: fitted.to_owned(),
                response: None,
            });
        }
        let request = GenerateRequest {
            instructions: instructions.to_owned(),
            input: fitted.to_owned(),
            schema,
        };
        let raw = timeout(self.budget, async {
            let _permit = self
                .permits
                .acquire()
                .await
                .map_err(|_| AiError::Unavailable(UnavailableReason::NotReady))?;
            self.backend.generate(&request).await.map_err(AiError::from)
        })
        .await
        .map_err(|_| AiError::BudgetExceeded)??;
        if let Some(detail) = trace.detail.as_mut() {
            detail.response = Some(raw.0.clone());
        }
        let json = extract_json(&raw.0).ok_or(AiError::InvalidOutput)?;
        let output: T::Output = serde_json::from_str(json).map_err(|_| AiError::InvalidOutput)?;
        if T::accepts(&output, fitted) {
            Ok(output)
        } else {
            Err(AiError::Rejected)
        }
    }
}

fn saturating_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
