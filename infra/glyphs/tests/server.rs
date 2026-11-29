//! End to end over real sockets, with fake DNS and fetch providers.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use glyphs::app::{Server, ServerSettings};
use glyphs::cache::CachePolicy;
use glyphs::clock::MonotonicClock;
use glyphs::fetch::FetchError;
use glyphs::http::PublicConfig;
use glyphs::lookup::{LookupConfig, Service};
use glyphs::metrics::Metrics;
use glyphs::raster::encode_png;
use glyphs::serve::ServerLimits;
use glyphs::testing::{FakeDns, FakeFetcher};
use image::{Rgba, RgbaImage};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const AGENT: &str = "Hotkey Email/1.0 (test)";
const TOKEN: &str = "0123456789abcdef-secret";

struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

async fn request(addr: SocketAddr, path: &str, extra: &[(&str, &str)]) -> Response {
    send(addr, "GET", path, extra).await
}

async fn send(addr: SocketAddr, method: &str, path: &str, extra: &[(&str, &str)]) -> Response {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let mut head =
        format!("{method} {path} HTTP/1.1\r\nHost: glyphs.test\r\nConnection: close\r\n");
    for (name, value) in extra {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await.expect("send");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read");
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("header end");
    let text = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = text.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .expect("status line");
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned()))
        .collect();
    Response {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    }
}

async fn start(limits: ServerLimits, rate_per_minute: u32, token: Option<&str>) -> Server {
    let png = encode_png(&RgbaImage::from_pixel(128, 128, Rgba([200, 60, 20, 255])))
        .expect("synthetic png");
    let fetcher = FakeFetcher::new()
        .with_body(
            "https://brand.com/",
            br#"<link rel="icon" href="/i.png" sizes="128x128">"#,
        )
        .with_body("https://brand.com/i.png", &png)
        .with_error("https://flaky.com/", FetchError::Transient)
        .with_error("http://flaky.com/", FetchError::Transient);
    let service = Arc::new(Service::new(
        Arc::new(FakeDns::new().with_enforcing_dmarc(&["brand.com", "flaky.com"])),
        Arc::new(fetcher),
        MonotonicClock::new(),
        CachePolicy::default(),
        LookupConfig::default(),
        Arc::new(Metrics::new()),
    ));
    let settings = ServerSettings {
        public: PublicConfig {
            product_token: "Hotkey Email/".to_owned(),
            trusted_proxy_header: None,
        },
        rate_per_minute,
        rate_tracked_clients: 100,
        ops_token: token.map(str::to_owned),
        export: None,
        limits,
    };
    let public = TcpListener::bind("127.0.0.1:0").await.expect("bind public");
    let ops = TcpListener::bind("127.0.0.1:0").await.expect("bind ops");
    Server::start(service, settings, public, ops).expect("server starts")
}

#[tokio::test]
async fn serves_icons_and_applies_the_wall_and_the_limit() {
    let server = start(ServerLimits::default(), 3, None).await;
    let addr = server.public_addr();

    let icon = request(addr, "/v1/brand.com", &[("User-Agent", AGENT)]).await;
    assert_eq!(icon.status, 200);
    assert_eq!(icon.header("content-type"), Some("image/png"));
    assert_eq!(icon.header("content-location"), Some("/v1/brand.com"));
    let max_age: u64 = icon
        .header("cache-control")
        .expect("cache header")
        .strip_prefix("public, max-age=")
        .expect("public freshness")
        .parse()
        .expect("seconds");
    assert!(
        (604_790..=604_800).contains(&max_age),
        "freshness must reflect the remaining site lifetime"
    );
    assert!(icon.body.starts_with(b"\x89PNG"));

    assert_eq!(
        request(addr, "/v1/brand.com", &[("User-Agent", "Mozilla/5.0")])
            .await
            .status,
        403
    );
    assert_eq!(request(addr, "/v1/brand.com", &[]).await.status, 403);
    assert_eq!(
        request(addr, "/v1/nowhere.com", &[("User-Agent", AGENT)])
            .await
            .status,
        404
    );
    assert_eq!(
        request(addr, "/v1/127.0.0.1", &[("User-Agent", AGENT)])
            .await
            .status,
        400
    );
    assert_eq!(
        request(addr, "/v1/brand.com", &[("User-Agent", AGENT)])
            .await
            .status,
        429
    );
    server.stop().await;
}

#[tokio::test]
async fn the_listeners_serve_only_their_own_routes() {
    let server = start(ServerLimits::default(), 100, None).await;
    assert_eq!(
        request(server.public_addr(), "/metrics", &[("User-Agent", AGENT)])
            .await
            .status,
        400
    );
    assert_eq!(
        request(server.public_addr(), "/healthz", &[("User-Agent", AGENT)])
            .await
            .status,
        400
    );
    assert_eq!(
        request(server.ops_addr(), "/v1/brand.com", &[("User-Agent", AGENT)])
            .await
            .status,
        404
    );
    assert_eq!(
        request(server.ops_addr(), "/healthz", &[]).await.status,
        200
    );
    let page = request(server.ops_addr(), "/", &[]).await;
    assert_eq!(page.status, 200);
    assert!(
        page.header("content-type")
            .is_some_and(|kind| kind.starts_with("text/html"))
    );
    server.stop().await;
}

#[tokio::test]
async fn ops_metrics_are_anonymous_and_token_protected() {
    let server = start(ServerLimits::default(), 100, Some(TOKEN)).await;
    request(
        server.public_addr(),
        "/v1/brand.com",
        &[("User-Agent", AGENT)],
    )
    .await;
    request(
        server.public_addr(),
        "/v1/secret-sender.example.org",
        &[("User-Agent", AGENT)],
    )
    .await;

    assert_eq!(
        request(server.ops_addr(), "/metrics", &[]).await.status,
        401
    );
    let auth = format!("Bearer {TOKEN}");
    let metrics = request(
        server.ops_addr(),
        "/metrics",
        &[("Authorization", auth.as_str())],
    )
    .await;
    assert_eq!(metrics.status, 200);
    let text = String::from_utf8(metrics.body.clone()).expect("utf-8 json");
    for forbidden in ["brand", "secret-sender", "127.0.0.1", "Hotkey", "Mozilla"] {
        assert!(!text.contains(forbidden), "{forbidden} leaked into {text}");
    }
    let view: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(view["totals"]["outcomes"]["hit"], 1);
    assert_eq!(view["totals"]["outcomes"]["miss"], 1);
    assert!(
        view["gauges"]["cache_entries"].as_u64() >= Some(2),
        "answers and site results are cached"
    );
    server.stop().await;
}

#[tokio::test]
async fn closes_connections_that_never_finish_their_headers() {
    let limits = ServerLimits {
        header_timeout: Duration::from_millis(300),
        ..ServerLimits::default()
    };
    let server = start(limits, 100, None).await;
    let mut slow = TcpStream::connect(server.public_addr())
        .await
        .expect("connect");
    slow.write_all(b"GET /v1/brand.com HTTP/1.1\r\nHost: x\r\n")
        .await
        .expect("partial request");
    let mut buffer = Vec::new();
    let closed = tokio::time::timeout(Duration::from_secs(3), slow.read_to_end(&mut buffer)).await;
    assert!(
        closed.is_ok(),
        "the server must give up on a stalled client"
    );
    server.stop().await;
}

#[tokio::test]
async fn refuses_connections_beyond_the_limit_and_recovers() {
    let limits = ServerLimits {
        max_connections: 1,
        header_timeout: Duration::from_secs(5),
        ..ServerLimits::default()
    };
    let server = start(limits, 100, None).await;
    let addr = server.public_addr();
    let mut holder = TcpStream::connect(addr).await.expect("first connection");
    holder
        .write_all(b"GET /v1/brand.com HTTP/1.1\r\n")
        .await
        .expect("hold the slot");
    tokio::time::sleep(Duration::from_millis(100)).await;

    let mut extra = TcpStream::connect(addr).await.expect("second connection");
    let mut buffer = [0_u8; 16];
    let read = tokio::time::timeout(Duration::from_secs(2), extra.read(&mut buffer)).await;
    assert!(
        matches!(read, Ok(Ok(0)) | Ok(Err(_))),
        "the extra connection is closed unanswered"
    );

    drop(holder);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        request(addr, "/v1/brand.com", &[("User-Agent", AGENT)])
            .await
            .status,
        200
    );
    server.stop().await;
}

#[tokio::test]
async fn stops_promptly_even_with_idle_connections_open() {
    let server = start(ServerLimits::default(), 100, None).await;
    let _idle = TcpStream::connect(server.public_addr())
        .await
        .expect("connect");
    let started = std::time::Instant::now();
    tokio::time::timeout(Duration::from_secs(10), server.stop())
        .await
        .expect("stop returns");
    assert!(started.elapsed() < Duration::from_secs(8));
}

fn contract_headers(response: &Response) -> Vec<(String, String)> {
    let mut headers: Vec<(String, String)> = response
        .headers
        .iter()
        .map(|(name, value)| (name.to_ascii_lowercase(), value.clone()))
        .filter(|(name, _)| !matches!(name.as_str(), "date" | "connection" | "content-length"))
        .collect();
    headers.sort();
    headers
}

fn owned(headers: &[(&str, &str)]) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[tokio::test]
async fn v1_answers_carry_exactly_the_promised_headers() {
    let server = start(ServerLimits::default(), 6, None).await;
    let addr = server.public_addr();
    let agent = [("User-Agent", AGENT)];
    let uncached = [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
    ];

    let miss = request(addr, "/v1/gmail.com", &agent).await;
    assert_eq!(miss.status, 404);
    assert_eq!(
        contract_headers(&miss),
        owned(&[
            ("cache-control", "public, max-age=86400"),
            ("x-content-type-options", "nosniff"),
        ])
    );
    assert!(miss.body.is_empty());

    let refused = request(addr, "/v1/brand.com", &[]).await;
    let invalid = request(addr, "/v1/not%20a%20domain", &agent).await;
    let unavailable = request(addr, "/v1/flaky.com", &agent).await;
    for (response, status) in [(&refused, 403), (&invalid, 400), (&unavailable, 503)] {
        assert_eq!(response.status, status);
        assert_eq!(contract_headers(response), owned(&uncached), "{status}");
        assert!(response.body.is_empty(), "{status}");
    }

    let post = send(addr, "POST", "/v1/brand.com", &agent).await;
    assert_eq!(post.status, 405);
    assert_eq!(
        contract_headers(&post),
        owned(&[("allow", "GET"), uncached[0], uncached[1]])
    );

    let query = request(addr, "/v1/gmail.com?ignored=1", &agent).await;
    assert_eq!(query.status, 404);
    request(addr, "/v1/gmail.com", &agent).await;
    let limited = request(addr, "/v1/gmail.com", &agent).await;
    assert_eq!(limited.status, 429);
    assert_eq!(contract_headers(&limited), owned(&uncached));
    assert!(limited.body.is_empty());
    server.stop().await;
}

#[tokio::test]
async fn v1_icons_are_plain_opaque_128_pixel_pngs() {
    let server = start(ServerLimits::default(), 10, None).await;
    let icon = request(
        server.public_addr(),
        "/v1/mail.brand.com",
        &[("User-Agent", AGENT)],
    )
    .await;
    assert_eq!(icon.status, 200);
    let names: Vec<String> = contract_headers(&icon)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        names,
        [
            "cache-control",
            "content-location",
            "content-type",
            "x-content-type-options"
        ]
    );
    assert_eq!(icon.header("content-location"), Some("/v1/brand.com"));

    assert_eq!(&icon.body[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(
        &icon.body[16..29],
        [0, 0, 0, 128, 0, 0, 0, 128, 8, 6, 0, 0, 0],
        "128x128, 8-bit RGBA, not interlaced"
    );
    let mut chunks = Vec::new();
    let mut offset = 8;
    while offset < icon.body.len() {
        let length = u32::from_be_bytes(icon.body[offset..offset + 4].try_into().expect("length"));
        chunks.push(String::from_utf8_lossy(&icon.body[offset + 4..offset + 8]).into_owned());
        offset += 12 + length as usize;
    }
    chunks.dedup();
    assert_eq!(chunks, ["IHDR", "IDAT", "IEND"]);
    let decoded = glyphs::raster::decode_bitmap(&icon.body).expect("png");
    assert!(decoded.pixels().all(|pixel| pixel[3] == 255));
    server.stop().await;
}
