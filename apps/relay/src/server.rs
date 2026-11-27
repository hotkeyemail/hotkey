use crate::{SessionId, SessionLimits, Sessions, google};
use futures_util::{SinkExt, StreamExt};
use std::{
    net::SocketAddr,
    num::NonZeroUsize,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, watch},
    task::JoinSet,
};
use tokio_tungstenite::{
    accept_hdr_async_with_config,
    tungstenite::{
        handshake::server::{Request, Response},
        http::StatusCode,
        protocol::{Message, WebSocketConfig},
    },
};

pub struct Config {
    pub listen: SocketAddr,
    pub google_audience: String,
    pub subscription: String,
    pub subscriber_token_file: PathBuf,
    pub max_sessions: NonZeroUsize,
    pub max_per_account: NonZeroUsize,
}
#[derive(Debug)]
pub struct ConfigError;
impl Config {
    pub fn validate(&self) -> Result<(), ConfigError> {
        let parts: Vec<_> = self.subscription.split('/').collect();
        if !self.listen.ip().is_loopback()
            || self.google_audience.is_empty()
            || self.google_audience.len() > 1024
            || self.max_sessions.get() > 100_000
            || self.max_per_account.get() > 20
            || parts.len() != 4
            || parts[0] != "projects"
            || parts[2] != "subscriptions"
            || parts.iter().any(|part| {
                part.is_empty()
                    || !part
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            })
            || SessionLimits::new(self.max_sessions, self.max_per_account).is_none()
        {
            return Err(ConfigError);
        }
        Ok(())
    }
}

pub async fn run(config: Config, stop: watch::Receiver<bool>) -> Result<(), ConfigError> {
    config.validate()?;
    let listener = TcpListener::bind(config.listen)
        .await
        .map_err(|_| ConfigError)?;
    let limits =
        SessionLimits::new(config.max_sessions, config.max_per_account).ok_or(ConfigError)?;
    let sessions = Arc::new(tokio::sync::Mutex::new(Sessions::new(limits)));
    let (keys_tx, keys) = watch::channel(None);
    let (health_tx, health) = watch::channel(false);
    let mut workers = JoinSet::new();
    workers.spawn(async move {
        google::keys(keys_tx).await;
        Err(ConfigError)
    });
    let registry = sessions.clone();
    workers.spawn(async move {
        google::ingress(
            config.subscription,
            config.subscriber_token_file,
            registry,
            health_tx,
        )
        .await;
        Err(ConfigError)
    });
    workers.spawn(serve(
        listener,
        config.google_audience,
        config.max_sessions,
        sessions,
        keys,
        health,
        stop,
    ));
    let result = workers.join_next().await;
    workers.abort_all();
    while workers.join_next().await.is_some() {}
    result.ok_or(ConfigError)?.map_err(|_| ConfigError)?
}

async fn serve(
    listener: TcpListener,
    audience: String,
    max_sessions: NonZeroUsize,
    sessions: Arc<tokio::sync::Mutex<Sessions>>,
    keys: watch::Receiver<Option<Arc<jsonwebtoken::jwk::JwkSet>>>,
    healthy: watch::Receiver<bool>,
    mut stop: watch::Receiver<bool>,
) -> Result<(), ConfigError> {
    let mut connections = JoinSet::new();
    let permits = Arc::new(tokio::sync::Semaphore::new(max_sessions.get()));
    let mut next_id = 0_u64;
    let result = loop {
        if *stop.borrow() {
            break Ok(());
        }
        tokio::select! {
            _ = stop.changed() => break Ok(()),
            Some(result) = connections.join_next(), if !connections.is_empty() => {
                if result.is_err() { break Err(ConfigError); }
            }
            accepted = listener.accept() => {
                let (socket, _) = match accepted { Ok(pair) => pair, Err(_) => break Err(ConfigError) };
                let Ok(permit) = permits.clone().try_acquire_owned() else { continue; };
                let Some(id) = next_id.checked_add(1) else { break Err(ConfigError); };
                next_id = id;
                let keys = keys.borrow().clone();
                let audience = audience.clone();
                let healthy = healthy.clone();
                let sessions = sessions.clone();
                connections.spawn(async move {
                    let _permit = permit;
                    connection(socket, audience, keys, sessions, id, healthy).await;
                });
            }
        }
    };
    connections.abort_all();
    while connections.join_next().await.is_some() {}
    result
}

async fn connection(
    socket: tokio::net::TcpStream,
    audience: String,
    keys: Option<Arc<jsonwebtoken::jwk::JwkSet>>,
    sessions: Arc<tokio::sync::Mutex<Sessions>>,
    id: u64,
    mut healthy: watch::Receiver<bool>,
) {
    let identity = Arc::new(Mutex::new(None));
    let capture = identity.clone();
    let available = *healthy.borrow();
    #[allow(clippy::result_large_err)]
    let handshake = accept_hdr_async_with_config(
        socket,
        move |request: &Request, response: Response| {
            let verified = (available
                && request.uri().path() == "/v1/stream"
                && request.uri().query().is_none())
            .then(|| {
                request
                    .headers()
                    .get("Authorization")?
                    .to_str()
                    .ok()?
                    .strip_prefix("Bearer ")
            })
            .flatten()
            .and_then(|token| google::verify(token, &audience, keys.as_deref()?));
            if let Some(verified) = verified
                && let Ok(mut identity) = capture.lock()
            {
                *identity = Some(verified);
                return Ok(response);
            }
            let mut rejection = tokio_tungstenite::tungstenite::http::Response::new(Some(
                "unauthorized".to_owned(),
            ));
            *rejection.status_mut() = if available && keys.is_some() {
                StatusCode::UNAUTHORIZED
            } else {
                StatusCode::SERVICE_UNAVAILABLE
            };
            Err(rejection)
        },
        Some(
            WebSocketConfig::default()
                .max_message_size(Some(1024))
                .max_frame_size(Some(1024))
                .max_write_buffer_size(65536)
                .write_buffer_size(1024),
        ),
    );
    let Ok(Ok(mut socket)) = tokio::time::timeout(Duration::from_secs(10), handshake).await else {
        return;
    };
    let identity = identity
        .lock()
        .ok()
        .and_then(|mut identity| identity.take());
    let Some(identity) = identity else {
        return;
    };
    let (sender, mut receiver) = mpsc::channel(1);
    if sessions
        .lock()
        .await
        .register(identity.route.clone(), SessionId(id), sender)
        .is_err()
    {
        return;
    }
    let expires = tokio::time::sleep(identity.remaining);
    tokio::pin!(expires);
    let mut heartbeat = tokio::time::interval(Duration::from_secs(15));
    let mut awaiting_pong = false;
    let ready = tokio::time::timeout(
        Duration::from_secs(5),
        socket.send(Message::text(r#"{"type":"ready","version":1}"#)),
    )
    .await;
    if matches!(ready, Ok(Ok(()))) {
        loop {
            if !*healthy.borrow() {
                break;
            }
            let outgoing = tokio::select! {
                result = healthy.changed() => {
                    if result.is_err() || !*healthy.borrow() { break; }
                    continue;
                }
                _ = &mut expires => break,
                hint = receiver.recv() => {
                    if hint.is_none() { break; }
                    Message::text(r#"{"type":"changed"}"#)
                }
                _ = heartbeat.tick() => {
                    if awaiting_pong { break; }
                    awaiting_pong = true;
                    Message::Ping(Vec::new().into())
                }
                incoming = socket.next() => {
                    match incoming {
                        Some(Ok(Message::Pong(_))) => { awaiting_pong = false; continue; }
                        Some(Ok(Message::Ping(bytes))) => Message::Pong(bytes),
                        _ => break,
                    }
                }
            };
            if !matches!(
                tokio::time::timeout(Duration::from_secs(5), socket.send(outgoing)).await,
                Ok(Ok(()))
            ) {
                break;
            }
        }
    }
    sessions.lock().await.remove(&identity.route, SessionId(id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mailbox, RoutingKey};
    use tokio_tungstenite::{client_async, tungstenite::client::IntoClientRequest};

    #[tokio::test]
    async fn authenticates_routes_and_shuts_down_real_sockets() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let address = listener.local_addr().expect("address");
        let one = NonZeroUsize::new(1).expect("nonzero");
        let registry = Arc::new(tokio::sync::Mutex::new(Sessions::new(
            SessionLimits::new(one, one).expect("limits"),
        )));
        let jwks = serde_json::from_str(include_str!("fixtures/google-keys.json")).expect("keys");
        let (_keys, keys) = watch::channel(Some(Arc::new(jwks)));
        let (stop, stopped) = watch::channel(false);
        let (health, healthy) = watch::channel(true);
        let service = tokio::spawn(serve(
            listener,
            "test-client".to_owned(),
            one,
            registry.clone(),
            keys,
            healthy,
            stopped,
        ));
        let mut request = format!("ws://{address}/v1/stream")
            .into_client_request()
            .expect("request");
        request.headers_mut().insert(
            "Authorization",
            format!("Bearer {}", include_str!("fixtures/valid.jwt"))
                .parse()
                .expect("header"),
        );
        let socket = tokio::net::TcpStream::connect(address)
            .await
            .expect("connect");
        let (mut socket, _) = client_async(request, socket)
            .await
            .expect("authenticated upgrade");
        let ready = socket.next().await.expect("frame").expect("ready");
        assert_eq!(
            ready.into_text().expect("text"),
            r#"{"type":"ready","version":1}"#
        );
        let route = RoutingKey::gmail(Mailbox::parse("alice@example.test").expect("mailbox"));
        registry.lock().await.notify(&route);
        let changed = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match socket.next().await {
                    Some(Ok(Message::Ping(bytes))) => {
                        socket.send(Message::Pong(bytes)).await.expect("pong")
                    }
                    Some(Ok(Message::Text(text))) => break text,
                    _ => panic!("closed before hint"),
                }
            }
        })
        .await
        .expect("hint deadline");
        assert_eq!(changed, r#"{"type":"changed"}"#);
        health.send_replace(false);
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match socket.next().await {
                    Some(Ok(Message::Ping(bytes))) => {
                        let _ = socket.send(Message::Pong(bytes)).await;
                    }
                    Some(Ok(Message::Text(_))) => continue,
                    _ => break,
                }
            }
        })
        .await
        .expect("subscriber failure closes stream");

        stop.send_replace(true);
        tokio::time::timeout(Duration::from_secs(2), service)
            .await
            .expect("shutdown deadline")
            .expect("task")
            .expect("service");
    }

    #[test]
    fn rejects_public_binding_and_invalid_subscriptions() {
        let mut config = Config {
            listen: "0.0.0.0:8787".parse().expect("address"),
            google_audience: "synthetic".into(),
            subscription: "projects/test/subscriptions/test".into(),
            subscriber_token_file: PathBuf::from("unused"),
            max_sessions: NonZeroUsize::new(10).expect("nonzero"),
            max_per_account: NonZeroUsize::new(2).expect("nonzero"),
        };
        assert!(config.validate().is_err());
        config.listen = "127.0.0.1:8787".parse().expect("address");
        assert!(config.validate().is_ok());
        config.subscription = "projects/test/subscriptions/../bad".into();
        assert!(config.validate().is_err());
    }
}
