use std::io::ErrorKind;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hotkey_ai::{
    Availability, Backend, BackendFailure, BoxFuture, Capabilities, GenerateRequest, RawOutput,
    UnavailableReason,
};
use ureq::Agent;
use ureq::config::Config as AgentConfig;

use crate::config::Config;
use crate::endpoint::ResolveFailure;
use crate::wire::{parse_response, request_body};

const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;

#[derive(Clone)]
pub struct OpenAiCompatBackend {
    config: Arc<Config>,
    busy: Arc<AtomicBool>,
}

impl OpenAiCompatBackend {
    pub fn new(config: Config) -> Self {
        Self {
            config: Arc::new(config),
            busy: Arc::new(AtomicBool::new(false)),
        }
    }
}

struct InFlight(Arc<AtomicBool>);

impl InFlight {
    fn begin(busy: &Arc<AtomicBool>) -> Option<Self> {
        busy.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
            .then(|| Self(Arc::clone(busy)))
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Backend for OpenAiCompatBackend {
    fn availability(&self) -> Availability {
        Availability::Available
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            context_tokens: self.config.context_tokens,
            max_concurrency: NonZeroUsize::MIN,
        }
    }

    fn generate<'a>(
        &'a self,
        request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<RawOutput, BackendFailure>> {
        let config = Arc::clone(&self.config);
        let body = request_body(&config, request);
        let busy = Arc::clone(&self.busy);
        Box::pin(async move {
            let in_flight = InFlight::begin(&busy).ok_or(BackendFailure::Transport)?;
            tokio::task::spawn_blocking(move || {
                let _held = in_flight;
                post(&config, &body)
            })
            .await
            .map_err(|_| BackendFailure::Transport)?
        })
    }
}

fn post(config: &Config, body: &str) -> Result<RawOutput, BackendFailure> {
    let addresses = config.endpoint.resolve().map_err(|failure| match failure {
        ResolveFailure::Unresolved => BackendFailure::Unavailable(UnavailableReason::Unreachable),
        ResolveFailure::NotLoopback => BackendFailure::Refused,
    })?;
    let mut last = BackendFailure::Unavailable(UnavailableReason::Unreachable);
    for address in addresses {
        match post_to(config, body, address) {
            Err(failure @ BackendFailure::Unavailable(UnavailableReason::Unreachable)) => {
                last = failure;
            }
            result => return result,
        }
    }
    Err(last)
}

fn post_to(
    config: &Config,
    body: &str,
    address: std::net::SocketAddr,
) -> Result<RawOutput, BackendFailure> {
    let agent: Agent = agent_config(config.budget).into();
    let mut request = agent
        .post(config.endpoint.chat_url(address))
        .header("Content-Type", "application/json");
    if let Some(key) = &config.api_key {
        request = request.header("Authorization", format!("Bearer {}", key.expose()));
    }
    let mut response = request.send(body).map_err(classify_error)?;
    classify_status(response.status().as_u16())?;
    let text = response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_string()
        .map_err(classify_error)?;
    parse_response(&text)
}

fn agent_config(budget: Duration) -> AgentConfig {
    AgentConfig::builder()
        .proxy(None)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_global(Some(budget))
        .build()
}

fn classify_status(status: u16) -> Result<(), BackendFailure> {
    match status {
        200..=299 => Ok(()),
        400 | 401 | 403 | 404 | 422 => Err(BackendFailure::Refused),
        500..=599 => Err(BackendFailure::Transport),
        _ => Err(BackendFailure::Protocol),
    }
}

fn classify_error(error: ureq::Error) -> BackendFailure {
    match error {
        ureq::Error::ConnectionFailed => {
            BackendFailure::Unavailable(UnavailableReason::Unreachable)
        }
        ureq::Error::Io(io) if io.kind() == ErrorKind::ConnectionRefused => {
            BackendFailure::Unavailable(UnavailableReason::Unreachable)
        }
        _ => BackendFailure::Transport,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_never_use_a_proxy_or_follow_redirects() {
        let config = agent_config(Duration::from_secs(1));

        assert!(config.proxy().is_none());
        assert_eq!(config.max_redirects(), 0);
        assert!(!config.http_status_as_error());
        assert_eq!(config.timeouts().global, Some(Duration::from_secs(1)));
    }
}
