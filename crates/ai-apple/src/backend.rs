use std::num::NonZeroUsize;
use std::time::Duration;

#[cfg(not(apple_native))]
use hotkey_ai::UnavailableReason;
use hotkey_ai::{
    Availability, Backend, BackendFailure, BoxFuture, Capabilities, GenerateRequest, RawOutput,
};

#[cfg(apple_native)]
use crate::status;

pub const DEFAULT_BUDGET: Duration = Duration::from_secs(5);

const CONTEXT_TOKENS: NonZeroUsize = NonZeroUsize::new(4096).unwrap();

#[derive(Debug, Default, Clone, Copy)]
pub struct AppleBackend;

impl AppleBackend {
    pub fn new() -> Self {
        Self
    }

    pub fn prewarm(&self) {
        #[cfg(apple_native)]
        crate::ffi::prewarm();
    }
}

impl Backend for AppleBackend {
    fn availability(&self) -> Availability {
        #[cfg(apple_native)]
        {
            status::availability(crate::ffi::availability())
        }
        #[cfg(not(apple_native))]
        {
            Availability::Unavailable(UnavailableReason::NotSupported)
        }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            context_tokens: CONTEXT_TOKENS,
            max_concurrency: NonZeroUsize::MIN,
        }
    }

    fn generate<'a>(
        &'a self,
        request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<RawOutput, BackendFailure>> {
        Box::pin(generate(request))
    }
}

#[cfg(apple_native)]
async fn generate(request: &GenerateRequest) -> Result<RawOutput, BackendFailure> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let schema = request.schema.to_string();
    let _job = crate::ffi::Job::start(&request.instructions, &request.input, &schema, sender)
        .ok_or(BackendFailure::Transport)?;
    let (code, text) = receiver.await.map_err(|_| BackendFailure::Transport)?;
    status::reply(code, text)
}

#[cfg(not(apple_native))]
async fn generate(_request: &GenerateRequest) -> Result<RawOutput, BackendFailure> {
    Err(BackendFailure::Unavailable(UnavailableReason::NotSupported))
}

#[cfg(all(test, not(apple_native)))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stub_reports_unsupported() {
        let backend = AppleBackend::new();
        assert_eq!(
            backend.availability(),
            Availability::Unavailable(UnavailableReason::NotSupported)
        );
    }
}
