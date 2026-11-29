//! Drives the production ureq transport against a loopback server.
//!
//! The URLs name a host that does not resolve to loopback; the transport must
//! still connect to the pinned address it was handed, never to its own lookup.

use std::net::SocketAddr;
use std::time::Duration;

use glyphs::fetch::{BodyLimit, FetchError, Hop, Transport, TransportConfig, UreqTransport};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

fn transport(total: Duration) -> UreqTransport {
    UreqTransport::new(
        TransportConfig {
            connect_timeout: Duration::from_secs(2),
            total_timeout: total,
            user_agent: "HotkeyGlyphs/test (+https://example.invalid/contact)".to_owned(),
        },
        32,
    )
}

/// Serves one canned response per connection; `None` never answers.
async fn serve(
    responses: Vec<Option<Vec<u8>>>,
) -> (SocketAddr, tokio::task::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let addr = listener.local_addr().expect("local address");
    let handle = tokio::spawn(async move {
        let mut seen = Vec::new();
        for response in responses {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let mut buffer = vec![0_u8; 4096];
            let read = socket.read(&mut buffer).await.expect("read request");
            seen.push(String::from_utf8_lossy(&buffer[..read]).into_owned());
            match response {
                Some(bytes) => {
                    socket.write_all(&bytes).await.expect("write response");
                    socket.shutdown().await.ok();
                }
                None => tokio::time::sleep(Duration::from_secs(5)).await,
            }
        }
        seen
    });
    (addr, handle)
}

fn http(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

fn url(addr: SocketAddr) -> Url {
    Url::parse(&format!("http://sender.example.com:{}/icon", addr.port())).expect("synthetic url")
}

#[tokio::test]
async fn connects_to_the_pinned_address_and_identifies_itself() {
    let (addr, server) = serve(vec![Some(http("200 OK", "", b"icon-bytes"))]).await;
    let hop = transport(Duration::from_secs(5))
        .get(&url(addr), &[addr], BodyLimit::Reject(1024))
        .await
        .expect("fetched");
    assert_eq!(hop, Hop::Body(b"icon-bytes".to_vec()));
    let seen = server.await.expect("server task");
    assert!(seen[0].starts_with("GET /icon HTTP/1.1"));
    assert!(
        seen[0]
            .to_ascii_lowercase()
            .contains("host: sender.example.com")
    );
    assert!(seen[0].contains("HotkeyGlyphs/test"));
}

#[tokio::test]
async fn reports_redirects_without_following_them() {
    let (addr, _server) = serve(vec![Some(http(
        "302 Found",
        "Location: http://127.0.0.1:9/secret\r\n",
        b"",
    ))])
    .await;
    let hop = transport(Duration::from_secs(5))
        .get(&url(addr), &[addr], BodyLimit::Reject(1024))
        .await
        .expect("redirect is a result");
    assert_eq!(hop, Hop::Redirect("http://127.0.0.1:9/secret".to_owned()));
}

#[tokio::test]
async fn reports_other_statuses() {
    let (addr, _server) = serve(vec![Some(http("404 Not Found", "", b"nope"))]).await;
    let hop = transport(Duration::from_secs(5))
        .get(&url(addr), &[addr], BodyLimit::Reject(1024))
        .await
        .expect("status is a result");
    assert_eq!(hop, Hop::Status(404));
}

#[tokio::test]
async fn enforces_the_body_cap_while_reading() {
    let (addr, _server) = serve(vec![Some(http("200 OK", "", &[7_u8; 4096]))]).await;
    let result = transport(Duration::from_secs(5))
        .get(&url(addr), &[addr], BodyLimit::Reject(1024))
        .await;
    assert_eq!(result, Err(FetchError::TooLarge));
}

#[tokio::test]
async fn truncate_mode_returns_exactly_the_prefix_of_a_long_body() {
    let body: Vec<u8> = (0..4096_u32)
        .map(|index| u8::try_from(index % 251).unwrap_or(0))
        .collect();
    let (addr, _server) = serve(vec![Some(http("200 OK", "", &body))]).await;
    let hop = transport(Duration::from_secs(5))
        .get(&url(addr), &[addr], BodyLimit::Truncate(1000))
        .await
        .expect("a long page is cut, not refused");
    assert_eq!(hop, Hop::Body(body[..1000].to_vec()));
}

#[tokio::test]
async fn gives_up_on_a_server_that_never_answers() {
    let (addr, _server) = serve(vec![None]).await;
    let started = std::time::Instant::now();
    let result = transport(Duration::from_millis(500))
        .get(&url(addr), &[addr], BodyLimit::Reject(1024))
        .await;
    assert_eq!(result, Err(FetchError::Transient));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn a_refused_connection_is_transient() {
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        listener.local_addr().expect("local address")
    };
    let result = transport(Duration::from_secs(2))
        .get(&url(closed), &[closed], BodyLimit::Reject(1024))
        .await;
    assert_eq!(result, Err(FetchError::Transient));
}

#[tokio::test]
async fn cancelled_request_keeps_its_transport_slot_until_connection_closes() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("address");
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buf = [0; 4096];
        assert!(socket.read(&mut buf).await.expect("request") > 0);
        started_tx.send(()).expect("started");
        release_rx.await.expect("release");
        socket
            .write_all(&http("200 OK", "", b"icon"))
            .await
            .expect("response");
    });
    let transport = UreqTransport::new(
        TransportConfig {
            connect_timeout: Duration::from_secs(2),
            total_timeout: Duration::from_secs(5),
            user_agent: "test".to_owned(),
        },
        1,
    );
    let first_transport = transport.clone();
    let first = tokio::spawn(async move {
        first_transport
            .get(&url(addr), &[addr], BodyLimit::Reject(1024))
            .await
    });
    started_rx.await.expect("request started");
    first.abort();
    let _ = first.await;
    assert_eq!(
        tokio::time::timeout(
            Duration::from_millis(100),
            transport.get(&url(addr), &[addr], BodyLimit::Reject(1024))
        )
        .await
        .expect("capacity rejection must precede the five-second transport timeout"),
        Err(FetchError::Transient)
    );
    release_tx.send(()).expect("release");
    server.await.expect("server");
}

async fn trickle(prefix: &'static [u8], drip: &'static [u8]) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let addr = listener.local_addr().expect("local address");
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buffer = [0; 4096];
        assert!(socket.read(&mut buffer).await.expect("request") > 0);
        socket.write_all(prefix).await.expect("prefix");
        for byte in drip.iter().cycle() {
            if socket.write_all(&[*byte]).await.is_err() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    });
    addr
}

#[tokio::test]
async fn a_slowly_dripped_response_ends_at_the_total_timeout() {
    for (prefix, drip, limit) in [
        (
            &b""[..],
            &b"HTTP/1.1 200 OK\r\nX-Slow: "[..],
            BodyLimit::Reject(1024),
        ),
        (
            b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n",
            b"a",
            BodyLimit::Reject(1024),
        ),
        (b"HTTP/1.1 200 OK\r\n\r\n", b"a", BodyLimit::Truncate(1024)),
    ] {
        let addr = trickle(prefix, drip).await;
        let started = std::time::Instant::now();
        let result = transport(Duration::from_millis(500))
            .get(&url(addr), &[addr], limit)
            .await;
        assert_eq!(result, Err(FetchError::Transient));
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
