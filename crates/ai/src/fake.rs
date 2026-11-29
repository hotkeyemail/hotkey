use std::collections::VecDeque;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::sleep;

use crate::backend::{Availability, Backend, BoxFuture, Capabilities, GenerateRequest, RawOutput};
use crate::error::BackendFailure;

#[derive(Debug, Clone)]
pub enum Step {
    Output(String),
    Fail(BackendFailure),
    Delayed(Duration, String),
    Hang,
}

#[derive(Default)]
struct State {
    script: VecDeque<Step>,
    requests: Vec<GenerateRequest>,
    completed: usize,
    cancelled: usize,
}

#[derive(Clone)]
pub struct FakeBackend {
    state: Arc<Mutex<State>>,
    availability: Availability,
    capabilities: Capabilities,
}

impl FakeBackend {
    pub fn new() -> Self {
        Self {
            state: Arc::default(),
            availability: Availability::Available,
            capabilities: Capabilities {
                context_tokens: NonZeroUsize::MIN.saturating_add(4095),
                max_concurrency: NonZeroUsize::MIN,
            },
        }
    }

    pub fn with_availability(mut self, availability: Availability) -> Self {
        self.availability = availability;
        self
    }

    pub fn with_capabilities(mut self, capabilities: Capabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    pub fn push(&self, step: Step) {
        lock(&self.state).script.push_back(step);
    }

    pub fn push_output(&self, output: &str) {
        self.push(Step::Output(output.to_owned()));
    }

    pub fn requests(&self) -> Vec<GenerateRequest> {
        lock(&self.state).requests.clone()
    }

    pub fn completed(&self) -> usize {
        lock(&self.state).completed
    }

    pub fn cancelled(&self) -> usize {
        lock(&self.state).cancelled
    }
}

impl Default for FakeBackend {
    fn default() -> Self {
        Self::new()
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

struct CancelGuard<'a> {
    state: &'a Mutex<State>,
    finished: bool,
}

impl Drop for CancelGuard<'_> {
    fn drop(&mut self) {
        if !self.finished {
            lock(self.state).cancelled += 1;
        }
    }
}

impl Backend for FakeBackend {
    fn availability(&self) -> Availability {
        self.availability
    }

    fn capabilities(&self) -> Capabilities {
        self.capabilities
    }

    fn generate<'a>(
        &'a self,
        request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<RawOutput, BackendFailure>> {
        Box::pin(async move {
            let step = {
                let mut state = lock(&self.state);
                state.requests.push(request.clone());
                state.script.pop_front()
            };
            let mut guard = CancelGuard {
                state: &self.state,
                finished: false,
            };
            let result = match step {
                Some(Step::Output(text)) => Ok(RawOutput(text)),
                Some(Step::Fail(failure)) => Err(failure),
                Some(Step::Delayed(delay, text)) => {
                    sleep(delay).await;
                    Ok(RawOutput(text))
                }
                Some(Step::Hang) => std::future::pending().await,
                None => Err(BackendFailure::Protocol),
            };
            guard.finished = true;
            lock(&self.state).completed += 1;
            result
        })
    }
}
