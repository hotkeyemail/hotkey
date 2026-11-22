//! Fake providers for tests: scripted DNS and HTTP, with call records.
//!
//! These stand in for the network everywhere outside the production adapters.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::Notify;
use url::Url;

use crate::dns::{DnsError, TxtResolver};
use crate::fetch::{BodyLimit, FetchError, Fetched, Fetcher};

fn guard<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Scripted `TXT` answers by name. Unknown names are `NotFound`.
#[derive(Default)]
pub struct FakeDns {
    records: Mutex<HashMap<String, Result<Vec<String>, DnsError>>>,
    queries: Mutex<Vec<String>>,
}

impl FakeDns {
    /// A resolver that knows nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `TXT` records at `name`.
    #[must_use]
    pub fn with_txt(self, name: &str, records: &[&str]) -> Self {
        guard(&self.records).insert(
            name.to_owned(),
            Ok(records.iter().map(|record| (*record).to_owned()).collect()),
        );
        self
    }

    /// Publishes an enforcing DMARC policy (`p=reject`) for each of `names`, which a logo of
    /// any kind needs.
    #[must_use]
    pub fn with_enforcing_dmarc(mut self, names: &[&str]) -> Self {
        for name in names {
            self = self.with_txt(&format!("_dmarc.{name}"), &["v=DMARC1; p=reject"]);
        }
        self
    }

    /// Makes `name` fail with `error`.
    #[must_use]
    pub fn with_error(self, name: &str, error: DnsError) -> Self {
        guard(&self.records).insert(name.to_owned(), Err(error));
        self
    }

    /// Names queried so far.
    pub fn queries(&self) -> Vec<String> {
        guard(&self.queries).clone()
    }
}

impl TxtResolver for FakeDns {
    async fn txt(&self, name: &str) -> Result<Vec<String>, DnsError> {
        guard(&self.queries).push(name.to_owned());
        guard(&self.records)
            .get(name)
            .cloned()
            .unwrap_or(Err(DnsError::NotFound))
    }
}

/// Scripted HTTP responses by URL. Unknown URLs are `NotFound`.
#[derive(Default)]
pub struct FakeFetcher {
    responses: Mutex<HashMap<String, Result<Vec<u8>, FetchError>>>,
    calls: Mutex<Vec<String>>,
    delay: Mutex<Duration>,
    gate: Mutex<Option<Arc<Notify>>>,
}

impl FakeFetcher {
    /// A fetcher that serves nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Serves `body` at `url`.
    #[must_use]
    pub fn with_body(self, url: &str, body: &[u8]) -> Self {
        guard(&self.responses).insert(url.to_owned(), Ok(body.to_vec()));
        self
    }

    /// Fails `url` with `error`.
    #[must_use]
    pub fn with_error(self, url: &str, error: FetchError) -> Self {
        guard(&self.responses).insert(url.to_owned(), Err(error));
        self
    }

    /// Fails `url` from now on, for tests that take a site down mid-run.
    pub fn fail(&self, url: &str, error: FetchError) {
        guard(&self.responses).insert(url.to_owned(), Err(error));
    }

    /// Makes every fetch take this long on the (possibly paused) Tokio clock.
    #[must_use]
    pub fn with_delay(self, delay: Duration) -> Self {
        *guard(&self.delay) = delay;
        self
    }

    /// Holds every fetch until `gate` is notified.
    #[must_use]
    pub fn with_gate(self, gate: Arc<Notify>) -> Self {
        *guard(&self.gate) = Some(gate);
        self
    }

    /// URLs fetched so far, in order.
    pub fn calls(&self) -> Vec<String> {
        guard(&self.calls).clone()
    }
}

impl Fetcher for FakeFetcher {
    async fn get(&self, url: &Url, limit: BodyLimit) -> Result<Fetched, FetchError> {
        let gate = guard(&self.gate).clone();
        let notified = gate.as_ref().map(|gate| gate.notified());
        // Register before publishing the call so notify_waiters cannot be lost.
        tokio::pin!(notified);
        if let Some(wait) = notified.as_mut().as_pin_mut() {
            wait.enable();
        }
        guard(&self.calls).push(url.as_str().to_owned());
        let delay = *guard(&self.delay);
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        if let Some(wait) = notified.as_mut().as_pin_mut() {
            wait.await;
        }
        let response = guard(&self.responses).get(url.as_str()).cloned();
        match response {
            Some(Ok(body)) if body.len() > limit.max() && matches!(limit, BodyLimit::Reject(_)) => {
                Err(FetchError::TooLarge)
            }
            Some(Ok(mut body)) => {
                body.truncate(limit.max());
                Ok(Fetched {
                    url: url.clone(),
                    body,
                })
            }
            Some(Err(error)) => Err(error),
            None => Err(FetchError::NotFound),
        }
    }
}
