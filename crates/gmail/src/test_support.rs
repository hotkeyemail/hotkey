//! A scripted local HTTP server standing in for Gmail in ordinary tests.
//! It answers each connection with the next scripted reply and records what the
//! adapter sent. No network access or account is involved.
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use hotkey_engine::provider::{ProviderError, ProviderFuture};

use crate::{AccessToken, Gmail, limits::Limits};

/// How long the server keeps listening after its script, to catch extra requests
/// such as a retry the adapter must not make.
const EXTRA_REQUEST_WINDOW: Duration = Duration::from_millis(150);

/// A token source with a fixed synthetic token that counts invalidations.
pub(crate) struct SyntheticToken {
    available: bool,
    invalidations: AtomicUsize,
}

impl SyntheticToken {
    pub(crate) fn invalidations(&self) -> usize {
        self.invalidations.load(Ordering::SeqCst)
    }
}

impl AccessToken for SyntheticToken {
    fn access_token(&self) -> ProviderFuture<'_, String> {
        let available = self.available;
        Box::pin(async move {
            if available {
                Ok("synthetic-token".to_owned())
            } else {
                Err(ProviderError::AuthorizationRejected)
            }
        })
    }

    fn invalidate(&self) {
        self.invalidations.fetch_add(1, Ordering::SeqCst);
    }
}

/// One request as the fake server received it. The query is percent-decoded.
pub(crate) struct RecordedRequest {
    pub method: String,
    pub path: String,
    pub raw_query: String,
    pub query: Vec<(String, String)>,
    /// The request line and headers, exactly as received.
    pub head: String,
    pub body: Vec<u8>,
}

impl RecordedRequest {
    pub(crate) fn query_value(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// A header value, matching the name case-insensitively.
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().skip(1).find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim()
                .eq_ignore_ascii_case(name)
                .then_some(value.trim())
        })
    }

    pub(crate) fn json_body(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("request body is JSON")
    }
}

enum Reply {
    Respond {
        status: &'static str,
        body: &'static str,
    },
    /// Reads the request, then closes the connection without answering.
    Disconnect,
    /// Lets a test cancel the caller before a pending response reaches the adapter.
    HoldThrottle(mpsc::Receiver<()>),
}

/// A [`Gmail`] pointed at a scripted local server.
pub(crate) struct FakeGmail {
    pub gmail: Gmail,
    pub token: Arc<SyntheticToken>,
    requests: mpsc::Receiver<RecordedRequest>,
    server: thread::JoinHandle<()>,
}

impl FakeGmail {
    /// Answers successive requests with `(status line, JSON body)` pairs.
    pub(crate) fn start(responses: Vec<(&'static str, &'static str)>) -> Self {
        let replies = responses
            .into_iter()
            .map(|(status, body)| Reply::Respond { status, body })
            .collect();
        Self::start_with(true, replies)
    }

    /// Drops the first connection after reading the request.
    pub(crate) fn start_disconnecting() -> Self {
        Self::start_with(true, vec![Reply::Disconnect])
    }

    /// A server with no script whose token source never provides a token.
    pub(crate) fn start_without_token() -> Self {
        Self::start_with(false, Vec::new())
    }

    /// Latency and a per-minute quota ceiling around the ordinary fault script.
    pub(crate) fn start_emulated(
        responses: Vec<(&'static str, &'static str)>,
        budget: u32,
        latency: Duration,
    ) -> Self {
        let replies = responses
            .into_iter()
            .map(|(status, body)| Reply::Respond { status, body })
            .collect();
        Self::start_config(
            true,
            replies,
            Some(QuotaEmulator {
                budget,
                spent: 0,
                window: Duration::ZERO,
                latency,
            }),
        )
    }

    fn start_with(token_available: bool, replies: Vec<Reply>) -> Self {
        Self::start_config(token_available, replies, None)
    }
    fn start_config(
        token_available: bool,
        replies: Vec<Reply>,
        mut emulator: Option<QuotaEmulator>,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("test listener");
        let address = listener.local_addr().expect("test address");
        let (sender, requests) = mpsc::channel();
        let server = thread::spawn(move || {
            let started = Instant::now();
            for reply in replies {
                let (stream, _) = listener.accept().expect("test connection");
                answer(
                    stream,
                    &reply,
                    &sender,
                    emulator
                        .as_mut()
                        .map(|emulator| (emulator, started.elapsed())),
                );
            }
            record_extra_requests(&listener, &sender);
        });
        let token = Arc::new(SyntheticToken {
            available: token_available,
            invalidations: AtomicUsize::new(0),
        });
        let token_source: Arc<dyn AccessToken> = token.clone();
        Self {
            gmail: Gmail::with_limits(
                token_source,
                format!("http://{address}"),
                false,
                Limits::unmetered(),
            ),
            token,
            requests,
            server,
        }
    }

    /// Waits until the script and the extra-request window are over and returns
    /// every request received, in order.
    pub(crate) fn finish(self) -> Vec<RecordedRequest> {
        self.server.join().expect("server completed");
        self.requests.try_iter().collect()
    }
}

fn answer(
    mut stream: TcpStream,
    reply: &Reply,
    sender: &mpsc::Sender<RecordedRequest>,
    emulator: Option<(&mut QuotaEmulator, Duration)>,
) {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("test timeout");
    let request = read_request(&mut stream);
    let limited = emulator.is_some_and(|(emulator, elapsed)| {
        thread::sleep(emulator.latency);
        let units = match request.path.as_str() {
            "/messages" => 5,
            path if path.starts_with("/messages/") => {
                if request.query_value("format") == Some("raw") {
                    60
                } else {
                    20
                }
            }
            _ => 1,
        };
        !emulator.admit(elapsed, units)
    });
    let limited_reply = Reply::Respond {
        status: "429 Too Many Requests",
        body: "{}",
    };
    let reply = if limited { &limited_reply } else { reply };
    sender.send(request).expect("receiver is open");
    let (status, body) = match reply {
        Reply::Respond { status, body } => (*status, *body),
        Reply::HoldThrottle(release) => {
            release
                .recv_timeout(Duration::from_secs(5))
                .expect("throttle released");
            ("429 Too Many Requests", "{}")
        }
        Reply::Disconnect => return,
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .expect("test response");
}

/// Records, without answering, any connection made shortly after the script ends.
fn record_extra_requests(listener: &TcpListener, sender: &mpsc::Sender<RecordedRequest>) {
    listener
        .set_nonblocking(true)
        .expect("nonblocking listener");
    let deadline = Instant::now() + EXTRA_REQUEST_WINDOW;
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).expect("blocking stream");
                answer(stream, &Reply::Disconnect, sender, None);
            }
            Err(_) => thread::sleep(Duration::from_millis(5)),
        }
    }
}

fn read_request(stream: &mut TcpStream) -> RecordedRequest {
    let mut received = Vec::new();
    let mut buffer = [0; 4096];
    let head_end = loop {
        if let Some(position) = received.windows(4).position(|part| part == b"\r\n\r\n") {
            break position;
        }
        let read = stream.read(&mut buffer).expect("test request");
        assert!(read > 0, "connection closed before the request head ended");
        received.extend_from_slice(&buffer[..read]);
    };
    let head = String::from_utf8(received[..head_end].to_vec()).expect("head is UTF-8");
    let mut body = received[head_end + 4..].to_vec();

    let mut recorded = RecordedRequest {
        method: String::new(),
        path: String::new(),
        raw_query: String::new(),
        query: Vec::new(),
        head,
        body: Vec::new(),
    };
    let content_length: usize = recorded
        .header("content-length")
        .map_or(0, |value| value.parse().expect("numeric Content-Length"));
    while body.len() < content_length {
        let read = stream.read(&mut buffer).expect("test request body");
        assert!(read > 0, "connection closed before the request body ended");
        body.extend_from_slice(&buffer[..read]);
    }
    recorded.body = body;

    let request_line = recorded.head.lines().next().expect("request line");
    let mut parts = request_line.split(' ');
    recorded.method = parts.next().expect("method").to_owned();
    let target = parts.next().expect("request target");
    let (path, raw_query) = target.split_once('?').unwrap_or((target, ""));
    recorded.path = path.to_owned();
    recorded.raw_query = raw_query.to_owned();
    recorded.query = raw_query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect();
    recorded
}

/// Decodes `%XX` escapes. A literal `+` stays a plus, matching how ureq encodes.
fn percent_decode(encoded: &str) -> String {
    let bytes = encoded.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).expect("escape is ASCII");
            decoded.push(u8::from_str_radix(hex, 16).expect("escape is hexadecimal"));
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).expect("decoded query is UTF-8")
}

/// The clock is supplied so window reset tests require no minute-long sleeps.
struct QuotaEmulator {
    budget: u32,
    spent: u32,
    window: Duration,
    latency: Duration,
}
impl QuotaEmulator {
    fn admit(&mut self, now: Duration, units: u32) -> bool {
        if now.saturating_sub(self.window) >= Duration::from_secs(60) {
            self.window = now;
            self.spent = 0;
        }
        if units > self.budget.saturating_sub(self.spent) {
            return false;
        }
        self.spent += units;
        true
    }
}
#[cfg(test)]
mod emulator_tests {
    use super::*;
    use hotkey_engine::provider::MailProvider;
    #[test]
    fn quota_resets_at_the_window_boundary() {
        let mut quota = QuotaEmulator {
            budget: 20,
            spent: 0,
            window: Duration::ZERO,
            latency: Duration::ZERO,
        };
        assert!(quota.admit(Duration::ZERO, 20));
        assert!(!quota.admit(Duration::from_secs(59), 1));
        assert!(quota.admit(Duration::from_secs(60), 20));
    }
    #[tokio::test(flavor = "multi_thread")]
    async fn a_cancelled_request_still_reports_throttling_to_the_budget() {
        let (release, held) = mpsc::channel();
        let fake = FakeGmail::start_with(true, vec![Reply::HoldThrottle(held)]);
        let gmail = fake.gmail.clone();
        let request = tokio::spawn(async move { gmail.current_cursor("account").await });
        fake.requests
            .recv_timeout(Duration::from_secs(5))
            .expect("request is in flight");
        request.abort();
        assert!(request.await.expect_err("request cancelled").is_cancelled());
        release.send(()).expect("server waiting");
        tokio::time::timeout(Duration::from_secs(5), async {
            while fake.gmail.request_metrics().throttled == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("blocking request finished");
        assert_eq!(fake.gmail.limits.budget.snapshot().throttles, 1);
        assert!(fake.gmail.limits.budget.snapshot().paused);
        assert!(fake.finish().is_empty(), "read retry was cancelled");
    }

    /// The emulated quota answers 429 once it is spent, and a throttled read is
    /// attempted four times in all, so the counters see every attempt.
    #[tokio::test(start_paused = true)]
    async fn http_quota_latency_and_scripted_failures_reach_account_counters() {
        let fake = FakeGmail::start_emulated(
            vec![
                ("200 OK", r#"{"historyId":"1"}"#),
                ("503 Service Unavailable", "{}"),
                ("200 OK", "{}"),
                ("200 OK", "{}"),
                ("200 OK", "{}"),
                ("200 OK", "{}"),
            ],
            2,
            Duration::from_millis(2),
        );
        assert!(fake.gmail.current_cursor("account").await.is_ok());
        assert_eq!(
            fake.gmail.current_cursor("account").await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(
            fake.gmail.current_cursor("account").await,
            Err(ProviderError::Temporary)
        );
        let metrics = fake.gmail.request_metrics();
        assert_eq!(
            (metrics.requests, metrics.quota_units, metrics.throttled),
            (6, 6, 4)
        );
        let by_lane = |lane: hotkey_engine::budget::Lane| metrics.lanes[lane.index()].requests;
        assert_eq!(by_lane(hotkey_engine::budget::Lane::Incremental), 6);
        assert_eq!(by_lane(hotkey_engine::budget::Lane::Backfill), 0);
        assert_eq!(fake.finish().len(), 6);
    }
}
