use hotkey_relay::{Config, run};
use std::{net::SocketAddr, num::NonZeroUsize, path::PathBuf};

fn config() -> Option<Config> {
    Some(Config {
        listen: std::env::var("HOTKEY_RELAY_LISTEN")
            .unwrap_or_else(|_| "127.0.0.1:8787".into())
            .parse::<SocketAddr>()
            .ok()?,
        google_audience: std::env::var("HOTKEY_GOOGLE_CLIENT_ID").ok()?,
        subscription: std::env::var("HOTKEY_RELAY_SUBSCRIPTION").ok()?,
        subscriber_token_file: PathBuf::from(
            std::env::var("HOTKEY_RELAY_SUBSCRIBER_TOKEN_FILE").ok()?,
        ),
        max_sessions: NonZeroUsize::new(1000)?,
        max_per_account: NonZeroUsize::new(5)?,
    })
}

fn main() {
    let Some(config) = config().filter(|config| config.validate().is_ok()) else {
        eprintln!("invalid relay configuration");
        std::process::exit(1);
    };
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    else {
        eprintln!("relay runtime unavailable");
        std::process::exit(1);
    };
    let success = runtime.block_on(async {
        let (sender, stopped) = tokio::sync::watch::channel(false);
        let signal = tokio::spawn(async move {
            wait_for_shutdown().await;
            sender.send_replace(true);
        });
        let result = run(config, stopped).await;
        signal.abort();
        let _ = signal.await;
        result.is_ok()
    });
    runtime.shutdown_timeout(std::time::Duration::from_secs(35));
    if !success {
        eprintln!("relay stopped after a service failure");
        std::process::exit(1);
    }
}

#[cfg(unix)]
async fn wait_for_shutdown() {
    let Ok(mut terminate) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    else {
        return;
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {},
        _ = terminate.recv() => {},
    }
}
#[cfg(not(unix))]
async fn wait_for_shutdown() {
    let _ = tokio::signal::ctrl_c().await;
}
