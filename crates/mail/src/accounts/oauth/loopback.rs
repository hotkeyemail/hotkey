//! The loopback listener that receives the browser's authorization redirect.
//!
//! Anything on this machine can connect to a loopback port, so the listener treats
//! every request as untrusted: it binds only to `127.0.0.1`, reads a bounded amount
//! with a deadline, requires the expected `Host` and `state`, and serves a static
//! page that loads nothing. The port is closed as soon as the future is dropped or
//! finishes, which is how cancellation and timeouts release it.
use std::{io, net::Ipv4Addr, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use url::Url;

use super::super::ProviderError;

const CALLBACK_PATH: &str = "/callback";
const MAX_REQUEST_BYTES: usize = 8 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// Browsers also request favicons and may open speculative connections; other local
/// software may probe the port. Past this many connections the flow gives up.
const MAX_CONNECTIONS: usize = 16;

const SUCCESS_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Hotkey</title>\
<p>Signed in. You can close this tab and return to Hotkey.";
const FAILURE_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Hotkey</title>\
<p>Sign-in did not complete. You can close this tab and return to Hotkey.";

/// The host name the redirect URI and the expected `Host` header use. The listener
/// binds `127.0.0.1` either way; a provider that registers `http://localhost` names
/// that host so the browser's request matches its registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectHost {
    Loopback,
    Localhost,
}

impl RedirectHost {
    fn name(self) -> &'static str {
        match self {
            Self::Loopback => "127.0.0.1",
            Self::Localhost => "localhost",
        }
    }
}

pub struct RedirectListener {
    listener: TcpListener,
    port: u16,
    host: RedirectHost,
}

impl RedirectListener {
    /// Binds an ephemeral port on the loopback interface only.
    ///
    /// # Errors
    /// Returns the I/O error if no port could be bound.
    pub async fn bind(host: RedirectHost) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        Ok(Self {
            listener,
            port,
            host,
        })
    }

    /// The redirect URI to register in the authorization request.
    pub fn redirect_uri(&self) -> String {
        format!("http://{}:{}{CALLBACK_PATH}", self.host.name(), self.port)
    }

    /// Waits for the redirect that carries `expected_state` and returns its code.
    ///
    /// Requests with another state, path, host or shape are answered and ignored, so
    /// a stray or hostile request cannot complete or abort the flow.
    ///
    /// # Errors
    /// Returns `Denied` if the user refused, or `Failed` if the provider reported an
    /// error or too many unrelated connections arrived.
    pub async fn receive(self, expected_state: &str) -> Result<String, ProviderError> {
        for _ in 0..MAX_CONNECTIONS {
            let Ok((stream, _)) = self.listener.accept().await else {
                continue;
            };
            let host = format!("{}:{}", self.host.name(), self.port);
            let Some(outcome) = handle_connection(stream, &host, expected_state).await else {
                continue;
            };
            return outcome;
        }
        Err(ProviderError::Failed)
    }
}

/// Answers one connection. Returns the flow's result only for a genuine redirect.
async fn handle_connection(
    mut stream: TcpStream,
    expected_host: &str,
    expected_state: &str,
) -> Option<Result<String, ProviderError>> {
    let request = timeout(READ_TIMEOUT, read_request_head(&mut stream)).await;
    let Ok(Some(head)) = request else {
        respond(&mut stream, "400 Bad Request", FAILURE_PAGE).await;
        return None;
    };
    let Some(parsed) = parse_request(&head, expected_host) else {
        respond(&mut stream, "400 Bad Request", FAILURE_PAGE).await;
        return None;
    };
    if parsed.state.as_deref() != Some(expected_state) {
        respond(&mut stream, "400 Bad Request", FAILURE_PAGE).await;
        return None;
    }
    if let Some(error) = parsed.error {
        respond(&mut stream, "200 OK", FAILURE_PAGE).await;
        return Some(Err(if error == "access_denied" {
            ProviderError::Denied
        } else {
            ProviderError::Failed
        }));
    }
    let Some(code) = parsed.code else {
        respond(&mut stream, "400 Bad Request", FAILURE_PAGE).await;
        return None;
    };
    respond(&mut stream, "200 OK", SUCCESS_PAGE).await;
    Some(Ok(code))
}

/// Reads up to the end of the request headers, never more than the size limit.
async fn read_request_head(stream: &mut TcpStream) -> Option<String> {
    let mut received = Vec::with_capacity(1024);
    let mut chunk = [0_u8; 1024];
    while !received.windows(4).any(|window| window == b"\r\n\r\n") {
        if received.len() >= MAX_REQUEST_BYTES {
            return None;
        }
        let read = stream.read(&mut chunk).await.ok()?;
        if read == 0 {
            return None;
        }
        received.extend_from_slice(&chunk[..read]);
    }
    String::from_utf8(received).ok()
}

struct RedirectRequest {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
}

/// Accepts only `GET /callback?...` addressed to this listener's own host.
fn parse_request(head: &str, expected_host: &str) -> Option<RedirectRequest> {
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next()?.split(' ');
    let (method, target, version) = (
        request_line.next()?,
        request_line.next()?,
        request_line.next()?,
    );
    if method != "GET" || !version.starts_with("HTTP/1.") {
        return None;
    }
    // Rejecting other Host values blocks DNS-rebinding pages from reaching this port.
    let host_matches = lines.any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            name.eq_ignore_ascii_case("host") && value.trim() == expected_host
        })
    });
    if !host_matches {
        return None;
    }
    let url = Url::parse(&format!("http://{expected_host}{target}")).ok()?;
    if url.path() != CALLBACK_PATH {
        return None;
    }
    let mut request = RedirectRequest {
        state: None,
        code: None,
        error: None,
    };
    for (name, value) in url.query_pairs() {
        match name.as_ref() {
            "state" => request.state = Some(value.into_owned()),
            "code" => request.code = Some(value.into_owned()),
            "error" => request.error = Some(value.into_owned()),
            _ => {}
        }
    }
    Some(request)
}

async fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    // The URL carries a one-time code, so the page must not leak it onward or load
    // anything: no referrer, no sub-resources, no caching.
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'\r\n\r\n{body}",
        body.len()
    );
    // The browser may already have gone; there is nothing useful to do about it.
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends a raw request to the listener, as a browser or other local software would.
    async fn send(port: u16, request: &str) -> io::Result<String> {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        stream.write_all(request.as_bytes()).await?;
        let mut response = String::new();
        stream.read_to_string(&mut response).await?;
        Ok(response)
    }

    fn callback(port: u16, query: &str) -> String {
        format!("GET /callback?{query} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n")
    }

    #[tokio::test]
    async fn a_redirect_with_the_expected_state_returns_its_code()
    -> Result<(), Box<dyn std::error::Error>> {
        let listener = RedirectListener::bind(RedirectHost::Loopback).await?;
        let port = listener.port;
        let flow = tokio::spawn(listener.receive("state-1"));

        let response = send(port, &callback(port, "code=abc%2F123&state=state-1")).await?;

        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains("Referrer-Policy: no-referrer"));
        assert_eq!(flow.await?, Ok("abc/123".to_owned()));
        Ok(())
    }

    #[tokio::test]
    async fn a_localhost_listener_names_localhost_and_rejects_the_ip_host()
    -> Result<(), Box<dyn std::error::Error>> {
        let listener = RedirectListener::bind(RedirectHost::Localhost).await?;
        let port = listener.port;
        assert_eq!(
            listener.redirect_uri(),
            format!("http://localhost:{port}/callback")
        );
        let flow = tokio::spawn(listener.receive("state-1"));

        let by_ip = send(port, &callback(port, "code=x&state=state-1")).await?;
        let by_name = send(
            port,
            &format!(
                "GET /callback?code=ok&state=state-1 HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n"
            ),
        )
        .await?;

        assert!(by_ip.starts_with("HTTP/1.1 400"));
        assert!(by_name.starts_with("HTTP/1.1 200"));
        assert_eq!(flow.await?, Ok("ok".to_owned()));
        Ok(())
    }

    #[tokio::test]
    async fn unrelated_or_forged_requests_do_not_complete_or_abort_the_flow()
    -> Result<(), Box<dyn std::error::Error>> {
        let listener = RedirectListener::bind(RedirectHost::Loopback).await?;
        let port = listener.port;
        let flow = tokio::spawn(listener.receive("state-1"));

        let wrong_state = send(port, &callback(port, "code=stolen&state=other")).await?;
        let forged_denial = send(port, &callback(port, "error=access_denied&state=other")).await?;
        let wrong_path = send(
            port,
            &format!("GET /other?state=state-1&code=x HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
        )
        .await?;
        let wrong_method = send(
            port,
            &format!(
                "POST /callback?state=state-1&code=x HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
            ),
        )
        .await?;
        let rebinding = send(
            port,
            "GET /callback?state=state-1&code=x HTTP/1.1\r\nHost: attacker.example.invalid\r\n\r\n",
        )
        .await?;
        let no_code = send(port, &callback(port, "state=state-1")).await?;
        for response in [
            &wrong_state,
            &forged_denial,
            &wrong_path,
            &wrong_method,
            &rebinding,
            &no_code,
        ] {
            assert!(response.starts_with("HTTP/1.1 400"), "{response}");
        }

        send(port, &callback(port, "code=genuine&state=state-1")).await?;
        assert_eq!(flow.await?, Ok("genuine".to_owned()));
        Ok(())
    }

    #[tokio::test]
    async fn a_user_denial_with_the_right_state_is_reported_as_denied()
    -> Result<(), Box<dyn std::error::Error>> {
        let listener = RedirectListener::bind(RedirectHost::Loopback).await?;
        let port = listener.port;
        let flow = tokio::spawn(listener.receive("state-1"));

        send(port, &callback(port, "error=access_denied&state=state-1")).await?;

        assert_eq!(flow.await?, Err(ProviderError::Denied));
        Ok(())
    }

    #[tokio::test]
    async fn another_provider_error_is_a_failure_not_a_denial()
    -> Result<(), Box<dyn std::error::Error>> {
        let listener = RedirectListener::bind(RedirectHost::Loopback).await?;
        let port = listener.port;
        let flow = tokio::spawn(listener.receive("state-1"));

        send(port, &callback(port, "error=server_error&state=state-1")).await?;

        assert_eq!(flow.await?, Err(ProviderError::Failed));
        Ok(())
    }

    #[tokio::test]
    async fn oversized_and_malformed_requests_are_bounded() -> Result<(), Box<dyn std::error::Error>>
    {
        let listener = RedirectListener::bind(RedirectHost::Loopback).await?;
        let port = listener.port;
        let flow = tokio::spawn(listener.receive("state-1"));

        let oversized = format!(
            "GET /callback?x={} HTTP/1.1\r\n",
            "a".repeat(MAX_REQUEST_BYTES * 2)
        );
        let _ = send(port, &oversized).await;
        let garbage = send(port, "not http at all\r\n\r\n").await?;
        assert!(garbage.starts_with("HTTP/1.1 400"));

        send(port, &callback(port, "code=ok&state=state-1")).await?;
        assert_eq!(flow.await?, Ok("ok".to_owned()));
        Ok(())
    }

    #[tokio::test]
    async fn dropping_the_flow_releases_the_port() -> Result<(), Box<dyn std::error::Error>> {
        let listener = RedirectListener::bind(RedirectHost::Loopback).await?;
        let port = listener.port;
        let flow = tokio::spawn(listener.receive("state-1"));
        tokio::task::yield_now().await;

        flow.abort();
        let _ = flow.await;

        assert!(
            TcpStream::connect((Ipv4Addr::LOCALHOST, port))
                .await
                .is_err()
        );
        Ok(())
    }

    #[tokio::test]
    async fn too_many_unrelated_connections_end_the_flow() -> Result<(), Box<dyn std::error::Error>>
    {
        let listener = RedirectListener::bind(RedirectHost::Loopback).await?;
        let port = listener.port;
        let flow = tokio::spawn(listener.receive("state-1"));

        for _ in 0..MAX_CONNECTIONS {
            let _ = send(port, &callback(port, "state=other")).await;
        }

        assert_eq!(flow.await?, Err(ProviderError::Failed));
        Ok(())
    }
}
