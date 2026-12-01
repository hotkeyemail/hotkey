use std::time::Duration;

use futures_util::StreamExt;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode, header::AUTHORIZATION};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Error as WebSocketError, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async_with_config};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const MESSAGE_LIMIT: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayEndpoint(String);

impl RelayEndpoint {
    pub fn parse(url: &str) -> Option<Self> {
        let (scheme, rest) = url.split_once("://")?;
        let authority = rest.split(['/', '?', '#']).next()?;
        if authority.is_empty() || authority.contains('@') {
            return None;
        }
        let secure = scheme == "wss";
        let loopback = scheme == "ws" && is_loopback(authority);
        (secure || loopback).then(|| Self(url.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_loopback(authority: &str) -> bool {
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => host,
        _ => authority,
    };
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayEvent {
    Ready,
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectError {
    Rejected,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEnd {
    Closed,
    HeartbeatLost,
    Protocol,
    Failed,
}

pub struct RelaySession {
    stream: WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>,
    heartbeat_timeout: Duration,
}

impl RelaySession {
    pub async fn connect(
        endpoint: &RelayEndpoint,
        id_token: &str,
        heartbeat_timeout: Duration,
    ) -> Result<Self, ConnectError> {
        let mut request = endpoint
            .as_str()
            .into_client_request()
            .map_err(|_| ConnectError::Unavailable)?;
        let mut authorization = HeaderValue::from_str(&format!("Bearer {id_token}"))
            .map_err(|_| ConnectError::Rejected)?;
        authorization.set_sensitive(true);
        request.headers_mut().insert(AUTHORIZATION, authorization);
        let config = WebSocketConfig::default()
            .max_message_size(Some(MESSAGE_LIMIT))
            .max_frame_size(Some(MESSAGE_LIMIT));
        let connected = tokio::time::timeout(
            CONNECT_TIMEOUT,
            connect_async_with_config(request, Some(config), false),
        )
        .await
        .map_err(|_| ConnectError::Unavailable)?;
        match connected {
            Ok((stream, _)) => Ok(Self {
                stream,
                heartbeat_timeout,
            }),
            Err(WebSocketError::Http(response))
                if matches!(
                    response.status(),
                    StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
                ) =>
            {
                Err(ConnectError::Rejected)
            }
            Err(_) => Err(ConnectError::Unavailable),
        }
    }

    pub async fn next_event(&mut self) -> Result<RelayEvent, SessionEnd> {
        loop {
            let frame = tokio::time::timeout(self.heartbeat_timeout, self.stream.next())
                .await
                .map_err(|_| SessionEnd::HeartbeatLost)?;
            match frame {
                None | Some(Ok(Message::Close(_))) => return Err(SessionEnd::Closed),
                Some(Err(WebSocketError::ConnectionClosed | WebSocketError::AlreadyClosed)) => {
                    return Err(SessionEnd::Closed);
                }
                Some(Err(WebSocketError::Capacity(_) | WebSocketError::Protocol(_))) => {
                    return Err(SessionEnd::Protocol);
                }
                Some(Err(_)) => return Err(SessionEnd::Failed),
                Some(Ok(Message::Text(text))) => match text.as_str() {
                    "ready" => return Ok(RelayEvent::Ready),
                    "changed" => return Ok(RelayEvent::Changed),
                    _ => {}
                },
                Some(Ok(Message::Binary(_))) => return Err(SessionEnd::Protocol),
                Some(Ok(_)) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use futures_util::SinkExt;
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_hdr_async;
    use tokio_tungstenite::tungstenite::handshake::server::{
        Callback, ErrorResponse, Request, Response,
    };

    use super::*;

    const HEARTBEAT: Duration = Duration::from_secs(15);

    struct Handshake {
        seen: Arc<Mutex<Option<String>>>,
        reject_with: Option<StatusCode>,
    }

    impl Callback for Handshake {
        fn on_request(
            self,
            request: &Request,
            response: Response,
        ) -> Result<Response, ErrorResponse> {
            *self.seen.lock().expect("lock") = request
                .headers()
                .get(AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            match self.reject_with {
                Some(status) => {
                    let mut refusal = ErrorResponse::new(None);
                    *refusal.status_mut() = status;
                    Err(refusal)
                }
                None => Ok(response),
            }
        }
    }

    struct FakeRelay {
        endpoint: RelayEndpoint,
        authorization: Arc<Mutex<Option<String>>>,
        script: tokio::task::JoinHandle<Vec<Message>>,
    }

    async fn relay(
        reject_with: Option<StatusCode>,
        frames: Vec<Message>,
        hold_open: bool,
    ) -> FakeRelay {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let address = listener.local_addr().expect("address");
        let authorization = Arc::new(Mutex::new(None));
        let seen = Arc::clone(&authorization);
        let script = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("connection");
            let check = Handshake { seen, reject_with };
            let Ok(mut socket) = accept_hdr_async(stream, check).await else {
                return Vec::new();
            };
            for frame in frames {
                socket.send(frame).await.expect("send");
            }
            let mut received = Vec::new();
            if hold_open {
                while let Some(Ok(message)) = socket.next().await {
                    received.push(message);
                }
            }
            received
        });
        FakeRelay {
            endpoint: RelayEndpoint::parse(&format!("ws://127.0.0.1:{}/sessions", address.port()))
                .expect("loopback endpoint"),
            authorization,
            script,
        }
    }

    #[test]
    fn endpoints_must_be_secure_unless_they_are_loopback() {
        for accepted in [
            "wss://relay.hotkey.email/sessions",
            "ws://127.0.0.1:8787/sessions",
            "ws://localhost/sessions",
            "ws://[::1]:8787/sessions",
        ] {
            assert!(RelayEndpoint::parse(accepted).is_some(), "{accepted:?}");
        }
        for refused in [
            "",
            "ws://relay.hotkey.email/sessions",
            "http://127.0.0.1/sessions",
            "wss:///sessions",
            "wss://user@relay.hotkey.email/sessions",
            "ws://127.0.0.1.example.com/sessions",
            "relay.hotkey.email",
        ] {
            assert_eq!(RelayEndpoint::parse(refused), None, "{refused:?}");
        }
    }

    #[tokio::test]
    async fn a_session_sends_the_token_and_reports_ready_then_changed() {
        let fake = relay(
            None,
            vec![Message::text("ready"), Message::text("changed")],
            false,
        )
        .await;
        let mut session = RelaySession::connect(&fake.endpoint, "id-token", HEARTBEAT)
            .await
            .expect("connected");
        assert_eq!(session.next_event().await, Ok(RelayEvent::Ready));
        assert_eq!(session.next_event().await, Ok(RelayEvent::Changed));
        fake.script.await.expect("script");
        assert_eq!(
            fake.authorization.lock().expect("lock").as_deref(),
            Some("Bearer id-token")
        );
    }

    #[tokio::test]
    async fn pings_are_answered_and_unknown_text_is_ignored() {
        let fake = relay(
            None,
            vec![
                Message::Ping("relay".into()),
                Message::text("something new"),
                Message::text("changed"),
            ],
            true,
        )
        .await;
        let mut session = RelaySession::connect(&fake.endpoint, "id-token", HEARTBEAT)
            .await
            .expect("connected");
        assert_eq!(session.next_event().await, Ok(RelayEvent::Changed));
        drop(session);
        let received = fake.script.await.expect("script");
        assert!(
            received
                .iter()
                .any(|message| *message == Message::Pong("relay".into())),
            "{received:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_relay_ends_the_session_by_missed_heartbeat() {
        let fake = relay(None, Vec::new(), true).await;
        let mut session = RelaySession::connect(&fake.endpoint, "id-token", HEARTBEAT)
            .await
            .expect("connected");
        assert_eq!(session.next_event().await, Err(SessionEnd::HeartbeatLost));
    }

    #[tokio::test]
    async fn closing_binary_and_oversized_frames_end_the_session_distinctly() {
        for (frame, expected) in [
            (Message::Close(None), SessionEnd::Closed),
            (Message::Binary(vec![1].into()), SessionEnd::Protocol),
            (Message::text("x".repeat(2048)), SessionEnd::Protocol),
        ] {
            let fake = relay(None, vec![frame], false).await;
            let mut session = RelaySession::connect(&fake.endpoint, "id-token", HEARTBEAT)
                .await
                .expect("connected");
            assert_eq!(session.next_event().await, Err(expected));
            drop(session);
            fake.script.await.expect("script");
        }
    }

    #[tokio::test]
    async fn a_refused_token_is_rejected_and_other_failures_are_unavailable() {
        for (status, expected) in [
            (StatusCode::UNAUTHORIZED, ConnectError::Rejected),
            (StatusCode::FORBIDDEN, ConnectError::Rejected),
            (StatusCode::TOO_MANY_REQUESTS, ConnectError::Unavailable),
            (StatusCode::SERVICE_UNAVAILABLE, ConnectError::Unavailable),
        ] {
            let fake = relay(Some(status), Vec::new(), false).await;
            let result = RelaySession::connect(&fake.endpoint, "id-token", HEARTBEAT).await;
            assert_eq!(result.err(), Some(expected), "{status}");
            fake.script.await.expect("script");
        }
    }

    #[tokio::test]
    async fn nothing_listening_is_unavailable_and_a_malformed_token_is_rejected() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let port = listener.local_addr().expect("address").port();
        drop(listener);
        let endpoint = RelayEndpoint::parse(&format!("ws://127.0.0.1:{port}/sessions"))
            .expect("loopback endpoint");
        assert_eq!(
            RelaySession::connect(&endpoint, "id-token", HEARTBEAT)
                .await
                .err(),
            Some(ConnectError::Unavailable)
        );
        assert_eq!(
            RelaySession::connect(&endpoint, "bad\ntoken", HEARTBEAT)
                .await
                .err(),
            Some(ConnectError::Rejected)
        );
    }
}
