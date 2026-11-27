use super::access_token::GoogleAccessToken;
use futures_util::{SinkExt, StreamExt};
use hotkey_engine::{
    notification::{ChannelFuture, ChannelSignal, NotificationChannel},
    provider::{ProviderError, ProviderFuture},
};
use hotkey_gmail::{Gmail, NotificationConnector};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{sync::mpsc, task::JoinHandle, time::Instant};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{
        client::IntoClientRequest,
        protocol::{Message, WebSocketConfig},
    },
};

#[derive(Clone)]
pub(super) struct RelayConfig {
    url: String,
    topic: String,
}
impl RelayConfig {
    pub fn from_settings() -> Option<Self> {
        let url = super::setting("HOTKEY_GMAIL_RELAY_URL")?;
        let topic = super::setting("HOTKEY_GMAIL_RELAY_TOPIC")?;
        Self::parse(url, topic)
    }
    fn parse(url: String, topic: String) -> Option<Self> {
        let parsed = url::Url::parse(&url).ok()?;
        let local = matches!(parsed.host_str(), Some("127.0.0.1" | "[::1]" | "::1"));
        if !(parsed.scheme() == "wss" || (parsed.scheme() == "ws" && local))
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
            || parsed.path() != "/v1/stream"
        {
            return None;
        }
        let parts: Vec<_> = topic.split('/').collect();
        if parts.len() != 4
            || parts[0] != "projects"
            || parts[2] != "topics"
            || parts.iter().any(|part| {
                part.is_empty()
                    || !part
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            })
        {
            return None;
        }
        Some(Self { url, topic })
    }
}

pub(super) struct GoogleRelay {
    config: RelayConfig,
    token: Arc<GoogleAccessToken>,
    renew_at: Mutex<Option<Instant>>,
}
impl GoogleRelay {
    pub fn new(config: RelayConfig, token: Arc<GoogleAccessToken>) -> Self {
        Self {
            config,
            token,
            renew_at: Mutex::new(None),
        }
    }
}
impl NotificationConnector for GoogleRelay {
    fn open<'a>(
        &'a self,
        gmail: &'a Gmail,
    ) -> ProviderFuture<'a, Option<Box<dyn NotificationChannel>>> {
        Box::pin(async move {
            let token = self.token.id_token().await?;
            let socket = connect(&self.config.url, token.as_str()).await?;
            let renewal = *self.renew_at.lock().map_err(|_| ProviderError::Temporary)?;
            let renewal = if let Some(renewal) = renewal.filter(|due| *due > Instant::now()) {
                renewal
            } else {
                let expiration = gmail.watch(&self.config.topic).await?;
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| ProviderError::Failed)?
                    .as_millis();
                let remaining = u128::from(expiration)
                    .saturating_sub(now)
                    .saturating_sub(60000);
                let seconds = u64::try_from(remaining / 1000).unwrap_or(86400).min(86400);
                if seconds == 0 {
                    return Err(ProviderError::Temporary);
                }
                let renewal = Instant::now() + Duration::from_secs(seconds);
                *self.renew_at.lock().map_err(|_| ProviderError::Temporary)? = Some(renewal);
                renewal
            };
            Ok(Some(
                Box::new(channel(socket, renewal)) as Box<dyn NotificationChannel>
            ))
        })
    }
}
type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(url: &str, token: &str) -> Result<Socket, ProviderError> {
    let mut request = url
        .into_client_request()
        .map_err(|_| ProviderError::Failed)?;
    request.headers_mut().insert(
        "Authorization",
        format!("Bearer {}", token)
            .parse()
            .map_err(|_| ProviderError::Failed)?,
    );
    let socket = connect_async_with_config(
        request,
        Some(
            WebSocketConfig::default()
                .max_message_size(Some(1024))
                .max_frame_size(Some(1024)),
        ),
        true,
    );
    let (mut socket, _) = tokio::time::timeout(Duration::from_secs(10), socket)
        .await
        .map_err(|_| ProviderError::Temporary)?
        .map_err(|_| ProviderError::Temporary)?;
    let ready = tokio::time::timeout(Duration::from_secs(5), socket.next())
        .await
        .map_err(|_| ProviderError::Temporary)?;
    let Some(Ok(Message::Text(ready))) = ready else {
        return Err(ProviderError::Temporary);
    };
    let ready: serde_json::Value =
        serde_json::from_str(&ready).map_err(|_| ProviderError::Failed)?;
    if ready != serde_json::json!({"type":"ready","version":1}) {
        return Err(ProviderError::Failed);
    }
    Ok(socket)
}

fn channel(mut socket: Socket, renewal: Instant) -> RelayChannel {
    let (sender, receiver) = mpsc::channel(2);
    let _ = sender.try_send(ChannelSignal::Hint);
    let worker = tokio::spawn(async move {
        let deadline =
            tokio::time::sleep_until(renewal.min(Instant::now() + Duration::from_secs(3600)));
        tokio::pin!(deadline);
        loop {
            let incoming = tokio::select! {
                _ = &mut deadline => break,
                _ = sender.closed() => break,
                incoming = socket.next() => incoming,
            };
            let signal = match incoming {
                Some(Ok(Message::Text(text))) => {
                    if serde_json::from_str::<serde_json::Value>(&text).ok()
                        != Some(serde_json::json!({"type":"changed"}))
                    {
                        break;
                    }
                    ChannelSignal::Hint
                }
                Some(Ok(Message::Ping(bytes))) => {
                    if !matches!(
                        tokio::time::timeout(
                            Duration::from_secs(5),
                            socket.send(Message::Pong(bytes))
                        )
                        .await,
                        Ok(Ok(()))
                    ) {
                        break;
                    }
                    ChannelSignal::Heartbeat
                }
                _ => break,
            };
            if signal == ChannelSignal::Heartbeat && sender.capacity() <= 1 {
                continue;
            }
            if let Err(mpsc::error::TrySendError::Closed(_)) = sender.try_send(signal) {
                break;
            }
        }
    });
    RelayChannel { receiver, worker }
}

struct RelayChannel {
    receiver: mpsc::Receiver<ChannelSignal>,
    worker: JoinHandle<()>,
}
impl Drop for RelayChannel {
    fn drop(&mut self) {
        self.worker.abort();
    }
}
impl NotificationChannel for RelayChannel {
    fn heartbeat_interval(&self) -> Duration {
        Duration::from_secs(15)
    }
    fn next_signal(&mut self) -> ChannelFuture<'_, ChannelSignal> {
        Box::pin(async { self.receiver.recv().await.unwrap_or(ChannelSignal::Closed) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permits_tls_or_literal_loopback_without_url_credentials() {
        let topic = "projects/test/topics/mail";
        for url in [
            "ws://127.0.0.1:8787/v1/stream",
            "wss://relay.example.test/v1/stream",
        ] {
            assert!(RelayConfig::parse(url.into(), topic.into()).is_some());
        }
        for url in [
            "ws://example.test/v1/stream",
            "wss://user:secret@example.test/v1/stream",
            "wss://example.test/v1/stream?token=secret",
        ] {
            assert!(RelayConfig::parse(url.into(), topic.into()).is_none());
        }
    }
}

#[cfg(test)]
mod socket_tests {
    use super::*;
    #[tokio::test]
    async fn reports_reconnect_hint_heartbeat_change_and_closure() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let address = listener.local_addr().expect("address");
        let (advance, advanced) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.expect("accept");
            let mut socket = tokio_tungstenite::accept_async(socket)
                .await
                .expect("upgrade");
            socket
                .send(Message::text(r#"{"type":"ready","version":1}"#))
                .await
                .expect("ready");
            advanced.await.expect("client consumed reconnect hint");
            socket
                .send(Message::Ping(Vec::new().into()))
                .await
                .expect("ping");
            assert!(matches!(socket.next().await, Some(Ok(Message::Pong(_)))));
            socket
                .send(Message::text(r#"{"type":"changed"}"#))
                .await
                .expect("changed");
            socket.close(None).await.expect("close");
        });
        let socket = connect(&format!("ws://{address}/v1/stream"), "synthetic")
            .await
            .expect("connect");
        let mut channel = channel(socket, Instant::now() + Duration::from_secs(60));
        assert_eq!(channel.next_signal().await, ChannelSignal::Hint);
        advance.send(()).expect("advance");
        let signal = tokio::time::timeout(Duration::from_secs(2), channel.next_signal())
            .await
            .expect("heartbeat");
        assert!(matches!(
            signal,
            ChannelSignal::Heartbeat | ChannelSignal::Hint
        ));
        loop {
            if tokio::time::timeout(Duration::from_secs(2), channel.next_signal())
                .await
                .expect("close deadline")
                == ChannelSignal::Closed
            {
                break;
            }
        }
        server.await.expect("server");
    }
}
