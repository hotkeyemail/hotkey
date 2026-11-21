//! One sequential blocking fetch worker. Failures never replace or renew a snapshot.
use crate::{Catalog, catalog::valid_https_url, manifest, server::Snapshot};
use std::{
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::watch;

#[derive(Clone, Debug)]
pub struct PollConfig {
    pub url: String,
    pub interval: Duration,
    pub timeout: Duration,
    pub max_bytes: usize,
    pub max_releases: usize,
}
impl PollConfig {
    pub fn validate_url(&self) -> Result<(), FetchError> {
        if valid_https_url(&self.url) {
            Ok(())
        } else {
            Err(FetchError::Url)
        }
    }
}

#[derive(Debug)]
pub enum FetchError {
    Url,
    Transport,
    Status,
    Manifest(manifest::ManifestError),
}
impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Url => "invalid manifest url",
            Self::Transport => "manifest fetch failed",
            Self::Status => "manifest source returned an unsuccessful status",
            Self::Manifest(_) => "manifest validation failed",
        })
    }
}
impl std::error::Error for FetchError {}

pub fn fetch(config: &PollConfig) -> Result<Catalog, FetchError> {
    config.validate_url()?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .https_only(true)
        .timeout_global(Some(config.timeout))
        .max_redirects(5)
        .http_status_as_error(false)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build()
        .into();
    let mut response = agent
        .get(&config.url)
        .call()
        .map_err(|_| FetchError::Transport)?;
    if response.status() != 200 {
        return Err(FetchError::Status);
    }
    let limit = u64::try_from(config.max_bytes).map_err(|_| FetchError::Transport)?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|_| FetchError::Transport)?;
    manifest::decode(&bytes, config.max_bytes, config.max_releases).map_err(FetchError::Manifest)
}

pub fn publish(result: Result<Catalog, FetchError>, sender: &watch::Sender<Option<Arc<Snapshot>>>) {
    match result {
        Ok(catalog) => {
            sender.send_replace(Some(Arc::new(Snapshot {
                catalog,
                refreshed: Instant::now(),
            })));
        }
        // Sanitized category only: never print a URL, request, upstream body or error chain.
        Err(error) => eprintln!("{error}"),
    }
}

pub async fn run(
    config: PollConfig,
    sender: watch::Sender<Option<Arc<Snapshot>>>,
    stop: watch::Receiver<bool>,
) {
    run_with_fetch(config, sender, stop, fetch).await;
}

async fn run_with_fetch<F>(
    config: PollConfig,
    sender: watch::Sender<Option<Arc<Snapshot>>>,
    mut stop: watch::Receiver<bool>,
    fetcher: F,
) where
    F: Fn(&PollConfig) -> Result<Catalog, FetchError> + Send + Sync + 'static,
{
    let fetcher = Arc::new(fetcher);
    loop {
        if *stop.borrow() {
            return;
        }
        let worker_config = config.clone();
        let worker_fetcher = Arc::clone(&fetcher);
        // Await every worker before starting another; shutdown waits at most the fetch timeout.
        match tokio::task::spawn_blocking(move || worker_fetcher(&worker_config)).await {
            Ok(result) => publish(result, &sender),
            Err(_) => eprintln!("manifest worker failed"),
        }
        tokio::select! {
            _ = stop.changed() => return,
            _ = tokio::time::sleep(config.interval) => {},
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn sequential_worker_recovers_then_stops_without_another_fetch() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let (sender, mut receiver) = watch::channel(None);
        let (stop, stopped) = watch::channel(false);
        let config = PollConfig {
            url: "https://example.test/manifest.json".into(),
            interval: Duration::from_millis(2),
            timeout: Duration::from_secs(1),
            max_bytes: 1024,
            max_releases: 10,
        };
        let stop_after_fetch = stop.clone();
        let task = tokio::spawn(run_with_fetch(config, sender, stopped, move |_| {
            if counter.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(FetchError::Transport)
            } else {
                stop_after_fetch.send_replace(true);
                Ok(Catalog::default())
            }
        }));
        tokio::time::timeout(Duration::from_secs(2), receiver.changed())
            .await
            .expect("recovery completes")
            .expect("worker publishes recovery");
        assert!(receiver.borrow().is_some());
        stop.send_replace(true);
        tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("worker stops promptly")
            .expect("worker joins");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
