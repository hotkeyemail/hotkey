//! Composition: the production providers, both listeners and shutdown.

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::build_info::BUILD;
use crate::clock::{Clock, MonotonicClock};
use crate::config::Config;
use crate::dns::{SystemDns, TxtResolver};
use crate::export::{self, ExportSettings, Exporter};
use crate::fetch::{Fetcher, SafeFetcher, TransportConfig, UreqTransport};
use crate::http::{PublicApp, PublicConfig};
use crate::limits::RateLimiter;
use crate::lookup::Service;
use crate::metrics::Metrics;
use crate::ops::{GaugeSource, OpsApp};
use crate::serve::{ServerLimits, serve};

/// Redirects followed per outbound fetch.
const MAX_REDIRECTS: u32 = 3;

/// Why the server could not start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartError {
    /// The system DNS configuration could not be read.
    Dns,
    /// A listener could not bind.
    Bind(std::io::ErrorKind),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Dns => f.write_str(
                "cannot set up dns; the system configuration could not be read, so set GLYPHS_DNS_SERVERS to the resolvers to use",
            ),
            Self::Bind(kind) => write!(f, "cannot bind a listener ({kind})"),
        }
    }
}

impl std::error::Error for StartError {}

/// Settings for the two listeners, apart from the lookup service.
#[derive(Clone, Debug)]
pub struct ServerSettings {
    /// Client wall and proxy header for the public listener.
    pub public: PublicConfig,
    /// Requests per client per minute.
    pub rate_per_minute: u32,
    /// Clients the rate limiter tracks at once.
    pub rate_tracked_clients: usize,
    /// Bearer token for `/metrics`.
    pub ops_token: Option<String>,
    pub export: Option<ExportSettings>,
    /// Connection limits for both listeners.
    pub limits: ServerLimits,
}

/// Both listeners, running.
pub struct Server {
    public_addr: SocketAddr,
    ops_addr: SocketAddr,
    shutdown: watch::Sender<bool>,
    tasks: JoinSet<()>,
    exporter: Option<Exporter>,
}

impl Server {
    /// Starts serving on already bound listeners.
    pub fn start<D, F, C>(
        service: Arc<Service<D, F, C>>,
        settings: ServerSettings,
        public: TcpListener,
        ops: TcpListener,
    ) -> Result<Self, StartError>
    where
        D: TxtResolver + 'static,
        F: Fetcher + 'static,
        C: Clock + 'static,
    {
        let bind_error = |error: std::io::Error| StartError::Bind(error.kind());
        let public_addr = public.local_addr().map_err(bind_error)?;
        let ops_addr = ops.local_addr().map_err(bind_error)?;
        let limiter = RateLimiter::new(
            settings.rate_per_minute,
            Duration::from_secs(60),
            settings.rate_tracked_clients,
        );
        let app = Arc::new(PublicApp::new(service, limiter, settings.public));
        let ops_app = Arc::new(OpsApp::new(Arc::clone(&app), settings.ops_token));
        let source: Arc<dyn GaugeSource> = Arc::clone(&app) as _;
        let exporter = settings
            .export
            .and_then(|export| Exporter::start(export, &source));
        let (shutdown, signal) = watch::channel(false);
        let mut tasks = JoinSet::new();
        tasks.spawn(serve(public, app, settings.limits, signal.clone()));
        tasks.spawn(serve(ops, ops_app, settings.limits, signal));
        Ok(Self {
            public_addr,
            ops_addr,
            shutdown,
            tasks,
            exporter,
        })
    }

    /// The public listener's address.
    #[must_use]
    pub fn public_addr(&self) -> SocketAddr {
        self.public_addr
    }

    /// The ops listener's address.
    #[must_use]
    pub fn ops_addr(&self) -> SocketAddr {
        self.ops_addr
    }

    /// Stops accepting, drains in-flight requests for the grace period, then returns.
    pub async fn stop(mut self) {
        self.shutdown.send_replace(true);
        while self.tasks.join_next().await.is_some() {}
        if let Some(exporter) = self.exporter {
            exporter.stop().await;
        }
    }
}

fn log(line: &str) {
    eprintln!("glyphs: {line}");
}

/// Runs the production server until `shutdown` completes.
///
/// # Errors
/// Returns a [`StartError`] when DNS or a listener cannot be set up.
pub async fn run(config: Config, shutdown: impl Future<Output = ()>) -> Result<(), StartError> {
    let dns = Arc::new(
        SystemDns::new(config.dns_timeout, &config.dns_servers).map_err(|_| StartError::Dns)?,
    );
    let transport = UreqTransport::new(
        TransportConfig {
            connect_timeout: config.connect_timeout,
            total_timeout: config.fetch_timeout,
            user_agent: config.outbound_user_agent(),
        },
        config.lookup.max_concurrent,
    );
    let fetcher = SafeFetcher::new(Arc::clone(&dns), transport, MAX_REDIRECTS);
    let service = Arc::new(Service::new(
        dns,
        fetcher,
        MonotonicClock::new(),
        config.cache,
        config.lookup,
        Arc::new(Metrics::new()),
    ));
    let bind = |addr: SocketAddr| async move {
        TcpListener::bind(addr)
            .await
            .map_err(|error| StartError::Bind(error.kind()))
    };
    let public = bind(config.public_bind).await?;
    let ops = bind(config.ops_bind).await?;
    let settings = ServerSettings {
        public: PublicConfig {
            product_token: config.client_product.clone(),
            trusted_proxy_header: config.trusted_proxy_header.clone(),
        },
        rate_per_minute: config.rate_per_minute,
        rate_tracked_clients: config.rate_tracked_clients,
        ops_token: config.ops_token.clone(),
        export: config.export.as_ref().map(|target| ExportSettings {
            url: target.url.clone(),
            token: target.token.clone(),
            interval: export::INTERVAL,
        }),
        limits: ServerLimits {
            max_connections: config.max_connections,
            ..ServerLimits::default()
        },
    };
    let server = Server::start(service, settings, public, ops)?;
    log(&format!(
        "version={} commit={}",
        BUILD.version, BUILD.commit
    ));
    log(&format!(
        "listening public={} ops={}",
        server.public_addr(),
        server.ops_addr()
    ));
    shutdown.await;
    log("shutting down");
    server.stop().await;
    log("stopped");
    Ok(())
}
