//! The public listener: the client wall, rate limit, routing and replies.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use hyper::Method;
use hyper::http::request::Parts;

use crate::clock::Clock;
use crate::dns::TxtResolver;
use crate::domain::Domain;
use crate::fetch::Fetcher;
use crate::limits::RateLimiter;
use crate::lookup::{Answer, AnswerKind, Service};
use crate::metrics::{CacheResult, Gauges, Outcome, RequestRecord, Source};
use crate::ops::GaugeSource;
use crate::serve::{Handler, Reply};

/// How the public listener recognizes clients and limits them.
#[derive(Clone, Debug)]
pub struct PublicConfig {
    /// The `User-Agent` prefix a Hotkey client sends, such as `Hotkey Email/`.
    pub product_token: String,
    /// A header carrying the client address when behind a trusted proxy.
    pub trusted_proxy_header: Option<String>,
}

/// The public icon endpoint over a lookup service.
pub struct PublicApp<D, F, C> {
    service: Arc<Service<D, F, C>>,
    limiter: RateLimiter,
    config: PublicConfig,
}

/// A client's major version from a `User-Agent` that starts with the product token.
fn client_major(user_agent: &str, product_token: &str) -> Option<Option<u32>> {
    let rest = user_agent.strip_prefix(product_token)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    Some(digits.parse().ok())
}

fn health_reply() -> Reply {
    Reply {
        status: 200,
        headers: vec![
            ("content-type", "text/plain; charset=utf-8".to_owned()),
            ("cache-control", "no-store".to_owned()),
            ("x-content-type-options", "nosniff".to_owned()),
        ],
        body: b"ok\n".to_vec(),
    }
}

fn png_reply(png: &[u8], resolved: &Domain, max_age: Duration) -> Reply {
    Reply {
        status: 200,
        headers: vec![
            ("content-type", "image/png".to_owned()),
            ("content-location", format!("/v1/{resolved}")),
            (
                "cache-control",
                format!("public, max-age={}", max_age.as_secs()),
            ),
            ("x-content-type-options", "nosniff".to_owned()),
        ],
        body: png.to_vec(),
    }
}

fn miss_reply(max_age: Duration) -> Reply {
    Reply {
        status: 404,
        headers: vec![
            (
                "cache-control",
                format!("public, max-age={}", max_age.as_secs()),
            ),
            ("x-content-type-options", "nosniff".to_owned()),
        ],
        body: Vec::new(),
    }
}

impl<D: TxtResolver, F: Fetcher, C: Clock> PublicApp<D, F, C> {
    /// Builds the app over a service, limiter and client policy.
    pub fn new(service: Arc<Service<D, F, C>>, limiter: RateLimiter, config: PublicConfig) -> Self {
        Self {
            service,
            limiter,
            config,
        }
    }

    /// The address the rate limiter counts: a trusted proxy's value, else the peer.
    fn client_address(&self, request: &Parts, peer: SocketAddr) -> IpAddr {
        self.config
            .trusted_proxy_header
            .as_deref()
            .and_then(|name| request.headers.get_all(name).iter().next_back())
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.rsplit(',').next())
            .and_then(|last| last.trim().parse().ok())
            .unwrap_or_else(|| peer.ip())
    }

    fn record(
        &self,
        started: Duration,
        outcome: Outcome,
        source: Source,
        cache: Option<CacheResult>,
        major: Option<u32>,
    ) {
        let now = self.service.clock().now();
        self.service.metrics().record_request(
            now,
            RequestRecord {
                outcome,
                source,
                cache,
                latency: now.saturating_sub(started),
                client_major: major,
            },
        );
    }

    async fn respond(&self, request: &Parts, peer: SocketAddr) -> Reply {
        if request.method == Method::GET && request.uri.path() == "/healthz" {
            return health_reply();
        }
        let started = self.service.clock().now();
        let user_agent = request
            .headers
            .get(hyper::header::USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        let Some(major) = client_major(user_agent, &self.config.product_token) else {
            self.record(started, Outcome::BlockedClient, Source::None, None, None);
            return Reply::no_store(403);
        };
        let client = self.client_address(request, peer);
        if !self.limiter.check(client, started) {
            self.record(started, Outcome::RateLimited, Source::None, None, major);
            return Reply::no_store(429);
        }
        let domain = (request.method == Method::GET)
            .then(|| request.uri.path().strip_prefix("/v1/"))
            .flatten()
            .and_then(|name| Domain::parse(name).ok());
        let Some(domain) = domain else {
            self.record(started, Outcome::Invalid, Source::None, None, major);
            return if request.method == Method::GET {
                Reply::no_store(400)
            } else {
                let mut reply = Reply::no_store(405);
                reply.headers.push(("allow", "GET".to_owned()));
                reply
            };
        };
        let Answer { kind, cache } = self.service.lookup(&domain).await;
        match kind {
            AnswerKind::Icon {
                png,
                resolved,
                source,
                max_age,
            } => {
                self.record(started, Outcome::Hit, source, cache, major);
                png_reply(&png, &resolved, max_age)
            }
            AnswerKind::Miss { max_age } => {
                self.record(started, Outcome::Miss, Source::None, cache, major);
                miss_reply(max_age)
            }
            AnswerKind::Unavailable => {
                self.record(
                    started,
                    Outcome::UpstreamFailure,
                    Source::None,
                    cache,
                    major,
                );
                Reply::no_store(503)
            }
        }
    }
}

impl<D: TxtResolver + 'static, F: Fetcher + 'static, C: Clock + 'static> Handler
    for PublicApp<D, F, C>
{
    fn handle(
        &self,
        request: &Parts,
        peer: SocketAddr,
    ) -> impl std::future::Future<Output = Reply> + Send {
        self.respond(request, peer)
    }
}

impl<D: TxtResolver + 'static, F: Fetcher + 'static, C: Clock + 'static> GaugeSource
    for PublicApp<D, F, C>
{
    fn now(&self) -> Duration {
        self.service.clock().now()
    }

    fn gauges(&self) -> Gauges {
        self.service.gauges(self.limiter.tracked())
    }

    fn metrics(&self) -> &Arc<crate::metrics::Metrics> {
        self.service.metrics()
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;
    use std::sync::Arc;
    use std::time::Duration;

    use hyper::Request;
    use hyper::http::request::Parts;
    use image::{Rgba, RgbaImage};

    use super::{PublicApp, PublicConfig, client_major};
    use crate::cache::CachePolicy;
    use crate::clock::ManualClock;
    use crate::limits::RateLimiter;
    use crate::lookup::{LookupConfig, Service};
    use crate::metrics::{Gauges, Metrics};
    use crate::ops::GaugeSource;
    use crate::raster::encode_png;
    use crate::serve::Reply;
    use crate::testing::{FakeDns, FakeFetcher};

    const AGENT: &str = "Hotkey Email/1.4.2 (macOS)";

    type App = PublicApp<Arc<FakeDns>, Arc<FakeFetcher>, Arc<ManualClock>>;

    fn app(
        per_window: u32,
        proxy_header: Option<&str>,
    ) -> (App, Arc<FakeFetcher>, Arc<ManualClock>) {
        let png = encode_png(&RgbaImage::from_pixel(128, 128, Rgba([10, 90, 200, 255])))
            .expect("synthetic png");
        let fetcher = Arc::new(
            FakeFetcher::new()
                .with_body(
                    "https://brand.com/",
                    br#"<link rel="icon" href="/i.png" sizes="128x128">"#,
                )
                .with_body("https://brand.com/i.png", &png),
        );
        let clock = Arc::new(ManualClock::new());
        let service = Arc::new(Service::new(
            Arc::new(FakeDns::new().with_enforcing_dmarc(&[
                "brand.com",
                "nowhere.com",
                "flaky.com",
            ])),
            Arc::clone(&fetcher),
            Arc::clone(&clock),
            CachePolicy::default(),
            LookupConfig::default(),
            Arc::new(Metrics::new()),
        ));
        let config = PublicConfig {
            product_token: "Hotkey Email/".to_owned(),
            trusted_proxy_header: proxy_header.map(str::to_owned),
        };
        (
            PublicApp::new(
                service,
                RateLimiter::new(per_window, Duration::from_secs(60), 100),
                config,
            ),
            fetcher,
            clock,
        )
    }

    fn parts(method: &str, path: &str, headers: &[(&str, &str)]) -> Parts {
        let mut builder = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(()).expect("synthetic request").into_parts().0
    }

    fn peer() -> SocketAddr {
        "198.51.100.7:4000".parse().expect("synthetic peer")
    }

    async fn get(app: &App, path: &str, agent: Option<&str>) -> Reply {
        let headers: Vec<(&str, &str)> = agent
            .map(|value| ("user-agent", value))
            .into_iter()
            .collect();
        app.respond(&parts("GET", path, &headers), peer()).await
    }

    #[test]
    fn reads_the_client_version_from_the_user_agent() {
        assert_eq!(
            client_major("Hotkey Email/1.4.2 (macOS)", "Hotkey Email/"),
            Some(Some(1))
        );
        assert_eq!(
            client_major("Hotkey Email/12", "Hotkey Email/"),
            Some(Some(12))
        );
        assert_eq!(
            client_major("Hotkey Email/nightly", "Hotkey Email/"),
            Some(None)
        );
        assert_eq!(client_major("Mozilla/5.0", "Hotkey Email/"), None);
        assert_eq!(client_major("hotkey email/1", "Hotkey Email/"), None);
        assert_eq!(client_major("", "Hotkey Email/"), None);
    }

    #[tokio::test]
    async fn the_wall_refuses_other_agents_before_any_lookup() {
        let (app, fetcher, _) = app(100, None);
        for agent in [None, Some("curl/8.0"), Some("Mozilla/5.0 Hotkey Email/1")] {
            let reply = get(&app, "/v1/brand.com", agent).await;
            assert_eq!(reply.status, 403, "{agent:?}");
            assert_eq!(reply.header("cache-control"), Some("no-store"));
        }
        assert!(
            fetcher.calls().is_empty(),
            "no outbound work for a blocked client"
        );
    }

    #[tokio::test]
    async fn serves_a_png_with_the_resolved_domain_and_cache_headers() {
        let (app, _, _) = app(100, None);
        let reply = get(&app, "/v1/e.news.brand.com", Some(AGENT)).await;
        assert_eq!(reply.status, 200);
        assert_eq!(reply.header("content-type"), Some("image/png"));
        assert_eq!(reply.header("content-location"), Some("/v1/brand.com"));
        assert_eq!(
            reply.header("cache-control"),
            Some("public, max-age=604800")
        );
        assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
        assert!(reply.body.starts_with(b"\x89PNG"));
    }

    #[tokio::test]
    async fn misses_invalid_names_and_unknown_routes_have_their_own_statuses() {
        let (app, _, _) = app(100, None);
        let miss = get(&app, "/v1/nowhere.com", Some(AGENT)).await;
        assert_eq!(
            (miss.status, miss.header("cache-control")),
            (404, Some("public, max-age=86400"))
        );
        assert!(miss.body.is_empty());
        for path in ["/v1/127.0.0.1", "/v1/localhost", "/v1/", "/v1/a/b.com"] {
            assert_eq!(get(&app, path, Some(AGENT)).await.status, 400, "{path}");
        }
        assert_eq!(get(&app, "/", Some(AGENT)).await.status, 400);
        let post = app
            .respond(
                &parts("POST", "/v1/brand.com", &[("user-agent", AGENT)]),
                peer(),
            )
            .await;
        assert_eq!(post.status, 405);
        assert_eq!(post.header("allow"), Some("GET"));
    }

    #[tokio::test]
    async fn a_failing_upstream_is_a_503_that_is_not_cacheable() {
        let (app, fetcher, _) = app(100, None);
        fetcher.fail("https://flaky.com/", crate::fetch::FetchError::Transient);
        fetcher.fail("http://flaky.com/", crate::fetch::FetchError::Transient);
        let reply = get(&app, "/v1/flaky.com", Some(AGENT)).await;
        assert_eq!(reply.status, 503);
        assert_eq!(reply.header("cache-control"), Some("no-store"));
    }

    #[tokio::test]
    async fn rate_limits_per_client_and_honors_a_trusted_proxy_header() {
        let (app, _, _) = app(2, Some("x-forwarded-for"));
        let request = |forwarded: &'static str| {
            parts(
                "GET",
                "/v1/brand.com",
                &[("user-agent", AGENT), ("x-forwarded-for", forwarded)],
            )
        };
        assert_eq!(
            app.respond(&request("203.0.113.1"), peer()).await.status,
            200
        );
        assert_eq!(
            app.respond(&request("203.0.113.1"), peer()).await.status,
            200
        );
        let limited = app.respond(&request("203.0.113.1"), peer()).await;
        assert_eq!(
            (limited.status, limited.header("cache-control")),
            (429, Some("no-store"))
        );
        assert_eq!(
            app.respond(&request("203.0.113.2"), peer()).await.status,
            200,
            "another forwarded client has its own allowance"
        );
        // The last entry is the one our own proxy appended; earlier ones are client-supplied.
        assert_eq!(
            app.respond(&request("1.2.3.4, 203.0.113.1"), peer())
                .await
                .status,
            429
        );
        // A malformed header falls back to the peer address.
        assert_eq!(app.respond(&request("not-an-ip"), peer()).await.status, 200);
    }

    #[tokio::test]
    async fn a_client_supplied_header_line_cannot_replace_the_proxy_line() {
        let (app, _, _) = app(1, Some("x-forwarded-for"));
        let request = |spoofed: &'static str| {
            parts(
                "GET",
                "/v1/brand.com",
                &[
                    ("user-agent", AGENT),
                    ("x-forwarded-for", spoofed),
                    ("x-forwarded-for", "203.0.113.9"),
                ],
            )
        };
        assert_eq!(
            app.respond(&request("203.0.113.1"), peer()).await.status,
            200
        );
        assert_eq!(
            app.respond(&request("203.0.113.2"), peer()).await.status,
            429
        );
    }

    #[tokio::test]
    async fn the_header_is_ignored_unless_a_proxy_is_trusted() {
        let (app, _, _) = app(1, None);
        let spoofed = |ip: &'static str| {
            parts(
                "GET",
                "/v1/brand.com",
                &[("user-agent", AGENT), ("x-forwarded-for", ip)],
            )
        };
        assert_eq!(
            app.respond(&spoofed("203.0.113.1"), peer()).await.status,
            200
        );
        assert_eq!(
            app.respond(&spoofed("203.0.113.2"), peer()).await.status,
            429
        );
    }

    #[tokio::test]
    async fn health_answers_any_client_without_a_limit_or_a_metric() {
        let (limited, _, _) = app(1, None);
        for agent in [None, Some("curl/8"), Some(AGENT)] {
            let reply = get(&limited, "/healthz", agent).await;
            assert_eq!(reply.status, 200);
            assert_eq!(reply.body, b"ok\n");
            assert_eq!(reply.header("cache-control"), Some("no-store"));
        }
        assert_eq!(
            get(&limited, "/v1/brand.com", Some(AGENT)).await.status,
            200
        );
        let snapshot = limited
            .metrics()
            .snapshot(limited.now(), Gauges::default(), 12);
        let view: serde_json::Value = serde_json::to_value(&snapshot).expect("snapshot serializes");
        assert_eq!(view["totals"]["outcomes"]["hit"], 1);
        assert_eq!(view["totals"]["outcomes"]["blocked_client"], 0);
        assert_eq!(view["totals"]["outcomes"]["rate_limited"], 0);
        let (roomy, _, _) = app(100, None);
        let post = roomy
            .respond(&parts("POST", "/healthz", &[("user-agent", AGENT)]), peer())
            .await;
        assert_eq!(post.status, 405);
    }

    #[tokio::test]
    async fn metrics_record_outcomes_but_never_domains_or_addresses() {
        let (app, _, clock) = app(100, Some("x-forwarded-for"));
        get(&app, "/v1/brand.com", Some(AGENT)).await;
        get(&app, "/v1/secret-sender.example.org", Some(AGENT)).await;
        get(&app, "/v1/brand.com", Some("curl/8")).await;
        clock.advance(Duration::from_secs(1));
        let request = parts(
            "GET",
            "/v1/brand.com",
            &[("user-agent", AGENT), ("x-forwarded-for", "203.0.113.77")],
        );
        app.respond(&request, peer()).await;
        let snapshot = app.metrics().snapshot(app.now(), Gauges::default(), 12);
        let json = serde_json::to_string(&snapshot).expect("snapshot serializes");
        for forbidden in [
            "brand",
            "secret-sender",
            "203.0.113",
            "198.51.100",
            "curl",
            "Hotkey",
        ] {
            assert!(!json.contains(forbidden), "{forbidden} leaked into {json}");
        }
        let view: serde_json::Value = serde_json::from_str(&json).expect("json");
        assert_eq!(view["totals"]["outcomes"]["hit"], 2);
        assert_eq!(view["totals"]["outcomes"]["miss"], 1);
        assert_eq!(view["totals"]["outcomes"]["blocked_client"], 1);
        assert_eq!(view["totals"]["clients"]["1"], 3);
    }
}
