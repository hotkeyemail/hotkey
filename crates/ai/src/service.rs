use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::backend::{Availability, Backend, GenerateRequest};
use crate::error::{AiError, UnavailableReason};
use crate::sanitize::extract_json;
use crate::task::Task;
use crate::truncate::{fit, input_budget_chars};

pub struct Ai {
    backend: Arc<dyn Backend>,
    budget: Duration,
    permits: Semaphore,
}

impl Ai {
    pub fn new(backend: Arc<dyn Backend>, budget: Duration) -> Self {
        let permits = Semaphore::new(backend.capabilities().max_concurrency.get());
        Self {
            backend,
            budget,
            permits,
        }
    }

    pub fn availability(&self) -> Availability {
        self.backend.availability()
    }

    /// The end-to-end limit for one request: waiting for a free slot and generating.
    pub fn budget(&self) -> Duration {
        self.budget
    }

    pub async fn run<T: Task>(&self, input: &str) -> Result<T::Output, AiError> {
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
        let json = extract_json(&raw.0).ok_or(AiError::InvalidOutput)?;
        let output: T::Output = serde_json::from_str(json).map_err(|_| AiError::InvalidOutput)?;
        if T::accepts(&output, fitted) {
            Ok(output)
        } else {
            Err(AiError::Rejected)
        }
    }
}
