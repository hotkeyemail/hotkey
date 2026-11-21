use hotkey_updater::{
    manifest,
    polling::{self, PollConfig},
    server::{self, ServerState},
};
use std::{env, net::SocketAddr, sync::Arc, time::Duration};
use tokio::sync::{Semaphore, watch};

fn setting<T: std::str::FromStr>(name: &str, default: T) -> Result<T, &'static str> {
    match env::var(name) {
        Ok(value) => value.parse().map_err(|_| "invalid updater configuration"),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(_) => Err("invalid updater configuration"),
    }
}
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! { _ = terminate.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address: SocketAddr = setting("UPDATER_BIND", "127.0.0.1:8090".parse::<SocketAddr>()?)?;
    if !address.ip().is_loopback() {
        return Err("updater must bind to loopback".into());
    }
    let config = PollConfig {
        url: env::var("UPDATER_MANIFEST_URL").map_err(|_| "UPDATER_MANIFEST_URL is required")?,
        interval: Duration::from_secs(setting("UPDATER_POLL_SECONDS", 60)?),
        timeout: Duration::from_secs(setting("UPDATER_FETCH_TIMEOUT_SECONDS", 10)?),
        max_bytes: setting("UPDATER_MAX_MANIFEST_BYTES", manifest::DEFAULT_MAX_BYTES)?,
        max_releases: setting("UPDATER_MAX_RELEASES", manifest::DEFAULT_MAX_RELEASES)?,
    };
    // Validate before spawning so malformed configuration cannot leave an unhealthy process running.
    config.validate_url()?;
    let (sender, receiver) = watch::channel(None);
    let (stop_sender, stop_receiver) = watch::channel(false);
    let mut state = ServerState::new(receiver);
    state.max_age = Duration::from_secs(setting("UPDATER_MAX_AGE_SECONDS", 86400)?);
    state.max_path_bytes = setting("UPDATER_MAX_PATH_BYTES", 2048)?;
    let concurrency = setting("UPDATER_MAX_REQUESTS", 64)?;
    if config.interval.is_zero()
        || config.timeout.is_zero()
        || config.max_bytes == 0
        || config.max_releases == 0
        || state.max_age.is_zero()
        || state.max_path_bytes == 0
        || concurrency == 0
        || concurrency > Semaphore::MAX_PERMITS
    {
        return Err("updater limits must be positive and supported".into());
    }
    state.requests = Arc::new(Semaphore::new(concurrency));
    let listener = tokio::net::TcpListener::bind(address).await?;
    let polling = tokio::spawn(polling::run(config, sender, stop_receiver));
    let shutdown_sender = stop_sender.clone();
    let serve = axum::serve(listener, server::router(state)).with_graceful_shutdown(async move {
        shutdown_signal().await;
        shutdown_sender.send_replace(true);
    });
    let mut stopped = stop_sender.subscribe();
    let mut serving = tokio::spawn(async move { serve.await });
    let result = tokio::select! {
        result = &mut serving => result?,
        _ = stopped.changed() => {
            match tokio::time::timeout(Duration::from_secs(5), &mut serving).await {
                Ok(result) => result?,
                Err(_) => { serving.abort(); Ok(()) },
            }
        }
    };
    stop_sender.send_replace(true);
    polling.await?;
    result?;
    Ok(())
}
