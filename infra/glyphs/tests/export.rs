use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use glyphs::app::{Server, ServerSettings};
use glyphs::build_info::BUILD;
use glyphs::cache::CachePolicy;
use glyphs::clock::MonotonicClock;
use glyphs::export::ExportSettings;
use glyphs::http::PublicConfig;
use glyphs::lookup::{LookupConfig, Service};
use glyphs::metrics::{Metrics, latency_bounds_seconds};
use glyphs::raster::encode_png;
use glyphs::serve::ServerLimits;
use glyphs::testing::{FakeDns, FakeFetcher};
use image::{Rgba, RgbaImage};

const CONTRACT: &str = include_str!("../../../docs/services/glyphs-metrics.md");
const AGENT: &str = "Hotkey Email/1.0 (private-agent-marker)";
const TOKEN: &str = "export-token-0123456789";
const NEVER: Duration = Duration::from_secs(3_600);
const OFTEN: Duration = Duration::from_millis(50);

#[derive(Clone)]
struct Received {
    request_line: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

#[derive(Clone, Copy)]
enum Behavior {
    Answer(&'static str),
    Accept(&'static [u8]),
    Redirect(SocketAddr),
    Hang,
}

struct Receiver {
    addr: SocketAddr,
    received: Arc<Mutex<Vec<Received>>>,
}

fn read_request(stream: &TcpStream) -> Option<Received> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).ok()?;
    let mut headers = BTreeMap::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let Some((name, value)) = line.trim_end().split_once(':') else {
            break;
        };
        headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
    }
    let length = headers.get("content-length")?.parse().ok()?;
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(Received {
        request_line: request_line.trim_end().to_owned(),
        headers,
        body,
    })
}

impl Receiver {
    fn start(behavior: Behavior) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind receiver");
        let addr = listener.local_addr().expect("receiver address");
        let received = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&received);
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for mut stream in listener.incoming().flatten() {
                let Some(request) = read_request(&stream) else {
                    continue;
                };
                log.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(request);
                let mut body: &[u8] = &[];
                let head = match behavior {
                    Behavior::Answer(status) => format!("HTTP/1.1 {status}\r\n"),
                    Behavior::Accept(reply) => {
                        body = reply;
                        "HTTP/1.1 200 OK\r\n".to_owned()
                    }
                    Behavior::Redirect(to) => format!(
                        "HTTP/1.1 307 Temporary Redirect\r\nlocation: http://{to}/v1/metrics\r\n"
                    ),
                    Behavior::Hang => {
                        held.push(stream);
                        continue;
                    }
                };
                let head = format!(
                    "{head}content-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&[head.as_bytes(), body].concat());
            }
        });
        Self { addr, received }
    }

    fn requests(&self) -> Vec<Received> {
        self.received
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    async fn wait_for(&self, count: usize) -> Vec<Received> {
        let started = Instant::now();
        while self.requests().len() < count {
            assert!(started.elapsed() < Duration::from_secs(10), "no export");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.requests()
    }
}

async fn server(receiver: SocketAddr, interval: Duration) -> Server {
    let png = encode_png(&RgbaImage::from_pixel(128, 128, Rgba([200, 60, 20, 255])))
        .expect("synthetic png");
    let fetcher = FakeFetcher::new()
        .with_body(
            "https://private-sender.com/",
            br#"<link rel="icon" href="/i.png" sizes="128x128">"#,
        )
        .with_body("https://private-sender.com/i.png", &png);
    let service = Arc::new(Service::new(
        Arc::new(FakeDns::new().with_enforcing_dmarc(&["private-sender.com"])),
        Arc::new(fetcher),
        MonotonicClock::new(),
        CachePolicy::default(),
        LookupConfig::default(),
        Arc::new(Metrics::new()),
    ));
    let settings = ServerSettings {
        public: PublicConfig {
            product_token: "Hotkey Email/".to_owned(),
            trusted_proxy_header: Some("x-forwarded-for".to_owned()),
        },
        rate_per_minute: 1_000,
        rate_tracked_clients: 100,
        ops_token: None,
        export: Some(ExportSettings {
            url: format!("http://{receiver}/v1/metrics"),
            token: TOKEN.to_owned(),
            interval,
        }),
        limits: ServerLimits::default(),
    };
    let bind = || async {
        tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind")
    };
    let (public, ops) = (bind().await, bind().await);
    Server::start(service, settings, public, ops).expect("server starts")
}

fn get(addr: SocketAddr, path: &str, agent: &str) -> u16 {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    let head = format!(
        "GET {path} HTTP/1.1\r\nHost: glyphs.test\r\nUser-Agent: {agent}\r\nX-Forwarded-For: 198.51.100.77\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).expect("send");
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).expect("status");
    line.split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .expect("status code")
}

async fn request(addr: SocketAddr, path: &'static str, agent: &'static str) -> u16 {
    tokio::task::spawn_blocking(move || get(addr, path, agent))
        .await
        .expect("request task")
}

enum Field<'a> {
    Varint(u64),
    Fixed(u64),
    Bytes(&'a [u8]),
}

impl<'a> Field<'a> {
    fn bytes(&self) -> &'a [u8] {
        match self {
            Self::Bytes(bytes) => bytes,
            _ => panic!("expected a length-delimited field"),
        }
    }

    fn text(&self) -> String {
        String::from_utf8(self.bytes().to_vec()).expect("utf-8")
    }

    fn number(&self) -> u64 {
        match self {
            Self::Varint(value) | Self::Fixed(value) => *value,
            Self::Bytes(_) => panic!("expected a number"),
        }
    }
}

fn varint(data: &mut &[u8]) -> u64 {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (byte, rest) = data.split_first().expect("truncated varint");
        *data = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            break;
        }
    }
    value
}

fn take<'a>(data: &mut &'a [u8], length: usize) -> &'a [u8] {
    let (head, rest) = data.split_at(length);
    *data = rest;
    head
}

fn little_endian(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes.try_into().expect("eight bytes"))
}

fn fields(mut data: &[u8]) -> Vec<(u64, Field<'_>)> {
    let mut out = Vec::new();
    while !data.is_empty() {
        let key = varint(&mut data);
        let field = match key & 7 {
            0 => Field::Varint(varint(&mut data)),
            1 => Field::Fixed(little_endian(take(&mut data, 8))),
            2 => {
                let length = usize::try_from(varint(&mut data)).expect("length");
                Field::Bytes(take(&mut data, length))
            }
            other => panic!("unexpected wire type {other}"),
        };
        out.push((key >> 3, field));
    }
    out
}

fn attribute(data: &[u8]) -> (String, String) {
    let (mut key, mut value) = (None, None);
    for (number, field) in fields(data) {
        match number {
            1 => key = Some(field.text()),
            2 => {
                for (kind, inner) in fields(field.bytes()) {
                    assert_eq!(kind, 1, "attribute values are strings");
                    value = Some(inner.text());
                }
            }
            other => panic!("unexpected attribute field {other}"),
        }
    }
    (key.expect("key"), value.expect("value"))
}

#[derive(Debug, Default)]
struct Instrument {
    unit: String,
    kind: &'static str,
    points: Vec<(Vec<(String, String)>, u64)>,
    bounds: Vec<f64>,
    buckets: Vec<u64>,
}

#[derive(Debug, Default)]
struct Payload {
    resource: BTreeMap<String, String>,
    scopes: Vec<String>,
    instruments: BTreeMap<String, Instrument>,
}

fn number_point(data: &[u8]) -> (Vec<(String, String)>, u64) {
    let (mut attributes, mut value) = (Vec::new(), None);
    for (number, field) in fields(data) {
        match number {
            2 | 3 => {}
            6 => value = Some(field.number()),
            7 => attributes.push(attribute(field.bytes())),
            other => panic!("unexpected number point field {other}"),
        }
    }
    (attributes, value.expect("integer value"))
}

fn histogram_point(data: &[u8], instrument: &mut Instrument) {
    let (mut attributes, mut count) = (Vec::new(), 0);
    for (number, field) in fields(data) {
        match number {
            2 | 3 | 5 | 11 | 12 => {}
            4 => count = field.number(),
            6 => instrument.buckets = field.bytes().chunks(8).map(little_endian).collect(),
            7 => {
                instrument.bounds = field
                    .bytes()
                    .chunks(8)
                    .map(|chunk| f64::from_bits(little_endian(chunk)))
                    .collect();
            }
            9 => attributes.push(attribute(field.bytes())),
            other => panic!("unexpected histogram point field {other}"),
        }
    }
    instrument.points.push((attributes, count));
}

fn metric(data: &[u8], payload: &mut Payload) {
    let mut name = String::new();
    let mut instrument = Instrument::default();
    for (number, field) in fields(data) {
        match number {
            1 => name = field.text(),
            2 => assert!(field.bytes().is_empty(), "no descriptions"),
            3 => instrument.unit = field.text(),
            5 => {
                instrument.kind = "gauge";
                for (inner, point) in fields(field.bytes()) {
                    assert_eq!(inner, 1);
                    instrument.points.push(number_point(point.bytes()));
                }
            }
            7 => {
                instrument.kind = "counter";
                let (mut temporality, mut monotonic) = (0, 0);
                for (inner, value) in fields(field.bytes()) {
                    match inner {
                        1 => instrument.points.push(number_point(value.bytes())),
                        2 => temporality = value.number(),
                        3 => monotonic = value.number(),
                        other => panic!("unexpected sum field {other}"),
                    }
                }
                assert_eq!((temporality, monotonic), (2, 1), "cumulative counter");
            }
            9 => {
                instrument.kind = "histogram";
                let mut temporality = 0;
                for (inner, value) in fields(field.bytes()) {
                    match inner {
                        1 => histogram_point(value.bytes(), &mut instrument),
                        2 => temporality = value.number(),
                        other => panic!("unexpected histogram field {other}"),
                    }
                }
                assert_eq!(temporality, 2, "cumulative histogram");
            }
            other => panic!("unexpected metric field {other}"),
        }
    }
    assert!(payload.instruments.insert(name, instrument).is_none());
}

fn decode(body: &[u8]) -> Payload {
    let mut payload = Payload::default();
    for (number, resource_metrics) in fields(body) {
        assert_eq!(number, 1);
        for (number, field) in fields(resource_metrics.bytes()) {
            match number {
                1 => {
                    for (inner, value) in fields(field.bytes()) {
                        assert_eq!(inner, 1, "resource holds attributes only");
                        let (key, value) = attribute(value.bytes());
                        payload.resource.insert(key, value);
                    }
                }
                2 => {
                    for (inner, value) in fields(field.bytes()) {
                        match inner {
                            1 => {
                                for (scope, name) in fields(value.bytes()) {
                                    assert_eq!(scope, 1, "scope holds a name only");
                                    payload.scopes.push(name.text());
                                }
                            }
                            2 => metric(value.bytes(), &mut payload),
                            other => panic!("unexpected scope field {other}"),
                        }
                    }
                }
                other => panic!("unexpected resource metrics field {other}"),
            }
        }
    }
    payload
}

fn rows(heading: &str) -> Vec<Vec<Vec<String>>> {
    let section = CONTRACT
        .split("\n## ")
        .find(|section| section.starts_with(heading))
        .expect("documented section");
    section
        .lines()
        .filter(|line| line.starts_with("| `"))
        .map(|line| {
            line.trim_matches('|')
                .split(" | ")
                .map(|cell| {
                    cell.split('`')
                        .skip(1)
                        .step_by(2)
                        .map(str::to_owned)
                        .collect()
                })
                .collect()
        })
        .collect()
}

#[tokio::test]
async fn the_exported_payload_matches_the_documented_allowlist() {
    let receiver = Receiver::start(Behavior::Answer("200 OK"));
    let server = server(receiver.addr, NEVER).await;
    let public = server.public_addr();
    for (path, agent, status) in [
        ("/v1/private-sender.com", AGENT, 200),
        ("/v1/private-missing.com", AGENT, 404),
        ("/v1/127.0.0.1", AGENT, 400),
        ("/v1/private-sender.com", "private-browser-marker", 403),
    ] {
        assert_eq!(request(public, path, agent).await, status);
    }
    assert!(receiver.requests().is_empty(), "nothing before the flush");
    server.stop().await;

    let requests = receiver.requests();
    assert_eq!(requests.len(), 1, "one final export");
    let sent = &requests[0];
    assert_eq!(sent.request_line, "POST /v1/metrics HTTP/1.1");
    assert_eq!(sent.headers["authorization"], format!("Bearer {TOKEN}"));
    assert_eq!(sent.headers["content-type"], "application/x-protobuf");
    assert_eq!(
        sent.headers["user-agent"],
        format!("HotkeyGlyphs/{}", BUILD.version)
    );
    let allowed = [
        "accept",
        "accept-encoding",
        "authorization",
        "content-length",
        "content-type",
        "host",
        "user-agent",
    ];
    for name in sent.headers.keys() {
        assert!(allowed.contains(&name.as_str()), "unexpected header {name}");
    }
    let raw = String::from_utf8_lossy(&sent.body);
    for forbidden in ["private-", "198.51.100.77", "127.0.0.1", "Hotkey Email"] {
        assert!(!raw.contains(forbidden), "payload holds {forbidden:?}");
    }

    let payload = decode(&sent.body);
    assert_eq!(
        payload.resource,
        BTreeMap::from(
            [
                ("service.name", "glyphs"),
                ("service.version", BUILD.version),
                ("glyphs.build.commit", BUILD.commit),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
        )
    );
    assert_eq!(
        rows("OTLP resource")
            .iter()
            .map(|row| row[0][0].clone())
            .collect::<BTreeSet<_>>(),
        payload.resource.keys().cloned().collect()
    );
    assert_eq!(payload.scopes, ["glyphs"]);

    let documented = rows("OTLP instruments");
    assert_eq!(
        payload.instruments.keys().cloned().collect::<BTreeSet<_>>(),
        documented.iter().map(|row| row[0][0].clone()).collect()
    );
    let values: BTreeMap<String, BTreeSet<String>> = rows("Counters")
        .iter()
        .map(|row| (row[1][0].clone(), row[3].iter().cloned().collect()))
        .collect();
    for row in &documented {
        let instrument = &payload.instruments[&row[0][0]];
        assert_eq!(instrument.unit, row[1][0], "{}", row[0][0]);
        assert_eq!(instrument.kind, row[2][0], "{}", row[0][0]);
        let Some(attribute) = row[3].first() else {
            assert_eq!(instrument.points.len(), 1, "{}", row[0][0]);
            assert!(instrument.points[0].0.is_empty(), "{}", row[0][0]);
            continue;
        };
        let mut served = BTreeSet::new();
        for (attributes, _) in &instrument.points {
            assert_eq!(attributes.len(), 1, "{}", row[0][0]);
            assert_eq!(&attributes[0].0, attribute, "{}", row[0][0]);
            served.insert(attributes[0].1.clone());
        }
        assert_eq!(served, values[attribute], "{}", row[0][0]);
    }

    let outcomes: BTreeMap<&str, u64> = payload.instruments["glyphs.requests"]
        .points
        .iter()
        .map(|(attributes, count)| (attributes[0].1.as_str(), *count))
        .collect();
    assert_eq!(
        outcomes,
        BTreeMap::from([
            ("hit", 1),
            ("miss", 1),
            ("invalid", 1),
            ("blocked_client", 1),
            ("rate_limited", 0),
            ("upstream_failure", 0),
        ])
    );
    let duration = &payload.instruments["glyphs.request.duration"];
    assert_eq!(duration.points[0].1, 4);
    assert_eq!(duration.bounds, latency_bounds_seconds());
    assert_eq!(duration.buckets.len(), duration.bounds.len() + 1);
    assert_eq!(duration.buckets.iter().sum::<u64>(), 4);
}

#[tokio::test]
async fn exports_repeat_on_the_interval() {
    let receiver = Receiver::start(Behavior::Answer("200 OK"));
    let server = server(receiver.addr, OFTEN).await;
    receiver.wait_for(3).await;
    server.stop().await;
}

#[tokio::test]
async fn an_unreachable_receiver_does_not_affect_serving() {
    let closed = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("unused port");
    let server = server(closed, OFTEN).await;
    for _ in 0..5 {
        let status = request(server.public_addr(), "/v1/private-sender.com", AGENT).await;
        assert_eq!(status, 200);
        tokio::time::sleep(OFTEN).await;
    }
    let started = Instant::now();
    server.stop().await;
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[tokio::test]
async fn a_hanging_receiver_neither_blocks_serving_nor_outlasts_the_stop_window() {
    let receiver = Receiver::start(Behavior::Hang);
    let server = server(receiver.addr, OFTEN).await;
    receiver.wait_for(1).await;
    let started = Instant::now();
    let status = request(server.public_addr(), "/v1/private-sender.com", AGENT).await;
    assert_eq!(status, 200);
    assert!(started.elapsed() < Duration::from_secs(2));
    let started = Instant::now();
    server.stop().await;
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "stop took {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn a_refused_export_is_not_retried() {
    let receiver = Receiver::start(Behavior::Answer("503 Service Unavailable"));
    let server = server(receiver.addr, NEVER).await;
    server.stop().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(receiver.requests().len(), 1);
}

#[tokio::test]
async fn a_redirect_never_carries_the_token_elsewhere() {
    let elsewhere = Receiver::start(Behavior::Answer("200 OK"));
    let receiver = Receiver::start(Behavior::Redirect(elsewhere.addr));
    let server = server(receiver.addr, NEVER).await;
    server.stop().await;
    assert_eq!(receiver.requests().len(), 1);
    assert!(elsewhere.requests().is_empty());
}

#[cfg(unix)]
mod binary {
    use std::io::{BufRead, BufReader};
    use std::net::SocketAddr;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    use super::{AGENT, Behavior, Receiver, TOKEN, decode, get};

    struct Running {
        child: Child,
        stderr: std::io::Lines<BufReader<std::process::ChildStderr>>,
        public: SocketAddr,
        log: String,
    }

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    fn launch(receiver: SocketAddr, extra: &[(&str, &str)]) -> Running {
        let mut child = Command::new(env!("CARGO_BIN_EXE_glyphs"))
            .env_clear()
            .env("GLYPHS_BIND", "127.0.0.1:0")
            .env("GLYPHS_OPS_BIND", "127.0.0.1:0")
            .env("GLYPHS_DNS_SERVERS", "127.0.0.1")
            .env("GLYPHS_OTLP_ENDPOINT", format!("http://{receiver}"))
            .env("GLYPHS_OTLP_TOKEN", TOKEN)
            .envs(extra.iter().copied())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start glyphs");
        let mut stderr = BufReader::new(child.stderr.take().expect("stderr")).lines();
        let mut log = String::new();
        let public = loop {
            let line = stderr.next().expect("startup output").expect("line");
            log.push_str(&line);
            log.push('\n');
            if let Some(rest) = line.strip_prefix("glyphs: listening public=") {
                break rest
                    .split_whitespace()
                    .next()
                    .and_then(|address| address.parse().ok())
                    .expect("public address");
            }
        };
        Running {
            child,
            stderr,
            public,
            log,
        }
    }

    impl Running {
        fn terminate(mut self) -> String {
            let signalled = Command::new("kill")
                .args(["-TERM", &self.child.id().to_string()])
                .status()
                .expect("send SIGTERM");
            assert!(signalled.success());
            for line in self.stderr.by_ref() {
                self.log.push_str(&line.expect("line"));
                self.log.push('\n');
            }
            assert!(self.child.wait().expect("exit").success());
            std::mem::take(&mut self.log)
        }
    }

    #[test]
    fn sigterm_flushes_once_and_otel_variables_change_nothing() {
        let receiver = Receiver::start(Behavior::Answer("200 OK"));
        let unused = "http://127.0.0.1:1";
        let running = launch(
            receiver.addr,
            &[
                ("OTEL_EXPORTER_OTLP_ENDPOINT", unused),
                ("OTEL_EXPORTER_OTLP_METRICS_ENDPOINT", unused),
                (
                    "OTEL_EXPORTER_OTLP_HEADERS",
                    "authorization=Bearer injected,x-injected=1",
                ),
                ("OTEL_EXPORTER_OTLP_METRICS_HEADERS", "x-injected=1"),
                ("OTEL_EXPORTER_OTLP_METRICS_TEMPORALITY_PREFERENCE", "delta"),
                ("OTEL_RESOURCE_ATTRIBUTES", "injected=1"),
                ("OTEL_SERVICE_NAME", "injected"),
                ("OTEL_METRIC_EXPORT_INTERVAL", "20"),
                ("OTEL_EXPORTER_OTLP_COMPRESSION", "gzip"),
                ("HTTP_PROXY", unused),
                ("http_proxy", unused),
                ("ALL_PROXY", unused),
            ],
        );
        assert_eq!(get(running.public, "/v1/127.0.0.1", AGENT), 400);
        std::thread::sleep(Duration::from_millis(500));
        let log = running.terminate();

        let requests = receiver.requests();
        assert_eq!(requests.len(), 1, "{log}");
        assert_eq!(
            requests[0].headers["authorization"],
            format!("Bearer {TOKEN}")
        );
        assert!(!requests[0].headers.contains_key("x-injected"));
        assert!(!String::from_utf8_lossy(&requests[0].body).contains("injected"));
        let payload = decode(&requests[0].body);
        assert_eq!(payload.resource["service.name"], "glyphs");
        assert!(!log.contains(TOKEN), "{log}");
    }

    #[test]
    fn a_partly_rejected_export_is_logged_without_the_receiver_text() {
        let reply = b"\x0a\x12\x08\x03\x12\x0ereceiver-words";
        let receiver = Receiver::start(Behavior::Accept(reply));
        let log = launch(receiver.addr, &[]).terminate();
        assert_eq!(log.matches("metrics export incomplete").count(), 1, "{log}");
        assert!(!log.contains("receiver-words"), "{log}");
    }

    #[test]
    fn a_fully_accepted_export_logs_nothing() {
        for reply in [
            &b""[..],
            b"\x0a\x00",
            b"\x0a\x02\x08\x00",
            b"\x0a\x02\x12\x00",
            b"\x0a\x04\x08\x00\x12\x00",
            b"\x0a\x04\x12\x00\x08\x00",
        ] {
            let receiver = Receiver::start(Behavior::Accept(reply));
            let log = launch(receiver.addr, &[]).terminate();
            assert_eq!(receiver.requests().len(), 1);
            assert!(!log.contains("metrics export"), "{log}");
        }
    }

    #[test]
    fn export_failures_are_logged_once_without_the_target() {
        let receiver = Receiver::start(Behavior::Answer("401 Unauthorized"));
        let running = launch(receiver.addr, &[]);
        let log = running.terminate();
        assert_eq!(
            log.matches("metrics export failing: status 401").count(),
            1,
            "{log}"
        );
        assert!(!log.contains(TOKEN), "{log}");
        assert!(!log.contains(&receiver.addr.to_string()), "{log}");
    }
}
