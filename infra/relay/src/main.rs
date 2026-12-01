mod google_identity;
mod pubsub;

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, State, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use hotkey_relay::{Changed, Mailbox, SessionId, Sessions};
use tokio::net::TcpListener;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, watch};
use tokio::time::{self, Instant};

use google_identity::{GoogleIdentity, VerifyError};
use pubsub::{Backoff, GooglePubSub};

const MAX_SESSIONS: u32 = 64;
const HEARTBEAT: Duration = Duration::from_secs(5);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
const PUBSUB_BACKOFF: Backoff = Backoff {
    first: Duration::from_secs(1),
    max: Duration::from_secs(30),
};

struct Relay {
    sessions: Mutex<Sessions>,
    next_id: AtomicU64,
    capacity: Arc<Semaphore>,
    shutdown: watch::Receiver<bool>,
    google: Option<GoogleIdentity>,
}

fn fixture(name: &str) -> Option<Mailbox> {
    match name {
        "alice" => Mailbox::parse("alice@example.test"),
        "bob" => Mailbox::parse("bob@example.test"),
        _ => None,
    }
}

fn pubsub_config() -> io::Result<Option<(String, PathBuf)>> {
    let subscription = std::env::var_os("HOTKEY_RELAY_PUBSUB_SUBSCRIPTION");
    let token_file = std::env::var_os("HOTKEY_RELAY_PUBSUB_TOKEN_FILE");
    if subscription.is_none() && token_file.is_none() {
        return Ok(None);
    }
    let subscription = subscription
        .and_then(|value| value.into_string().ok())
        .filter(|value| value.starts_with("projects/") && value.contains("/subscriptions/"));
    let token_file = token_file.filter(|value| !value.is_empty());
    match (subscription, token_file) {
        (Some(subscription), Some(token_file)) => Ok(Some((subscription, token_file.into()))),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid Pub/Sub configuration",
        )),
    }
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let port = std::env::args()
        .nth(1)
        .map(|value| value.parse::<u16>())
        .transpose()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?
        .unwrap_or(8787);
    let google = match std::env::var("HOTKEY_RELAY_GOOGLE_CLIENT_ID") {
        Ok(client_id) if !client_id.trim().is_empty() => Some(GoogleIdentity::new(client_id)),
        Err(std::env::VarError::NotPresent) => None,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid Google client ID",
            ));
        }
    };
    let pubsub = match pubsub_config()? {
        Some((subscription, token_file)) => Some(
            GooglePubSub::connect(subscription, token_file)
                .await
                .ok_or_else(|| io::Error::other("the Pub/Sub client could not start"))?,
        ),
        None => None,
    };
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    let (stop, shutdown) = watch::channel(false);
    let capacity = Arc::new(Semaphore::new(MAX_SESSIONS as usize));
    let relay = Arc::new(Relay {
        sessions: Mutex::new(Sessions::default()),
        next_id: AtomicU64::new(0),
        capacity: capacity.clone(),
        shutdown: shutdown.clone(),
        google,
    });
    let ingress = pubsub.map(|subscription| {
        let relay = relay.clone();
        tokio::spawn(pubsub::consume(
            subscription,
            move |mailbox| {
                relay
                    .sessions
                    .lock()
                    .expect("session lock poisoned")
                    .notify(mailbox);
            },
            shutdown,
            PUBSUB_BACKOFF,
        ))
    });
    let app = if relay.google.is_some() {
        Router::new().route("/sessions", get(connect_google))
    } else {
        Router::new()
            .route("/sessions/{fixture}", get(connect_fixture))
            .route("/hints/{fixture}", post(publish))
    }
    .with_state(relay);

    println!("relay prototype listening on {}", listener.local_addr()?);
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            stop.send_replace(true);
        })
        .await?;
    if let Some(ingress) = ingress {
        ingress.await.map_err(io::Error::other)?;
    }
    let _ = capacity.acquire_many(MAX_SESSIONS).await;
    Ok(())
}

async fn connect_fixture(
    State(relay): State<Arc<Relay>>,
    Path(name): Path<String>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(mailbox) = fixture(&name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(permit) = relay.capacity.clone().try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    upgrade_session(upgrade, relay, mailbox, permit, None)
}

async fn connect_google(
    State(relay): State<Arc<Relay>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(authorization) = headers.get(header::AUTHORIZATION).cloned() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(permit) = relay.capacity.clone().try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let worker_relay = relay.clone();
    let result = tokio::task::spawn_blocking(move || {
        let google = worker_relay
            .google
            .as_ref()
            .ok_or(VerifyError::KeysUnavailable)?;
        let (_, token) = authorization
            .to_str()
            .ok()
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, token)| scheme.eq_ignore_ascii_case("bearer") && !token.is_empty())
            .ok_or(VerifyError::InvalidToken)?;
        let identity = google.verify(token)?;
        Ok((identity, permit))
    })
    .await;
    match result {
        Ok(Ok((identity, permit))) => upgrade_session(
            upgrade,
            relay,
            identity.mailbox,
            permit,
            Some(Instant::from_std(identity.expires_at)),
        ),
        Ok(Err(VerifyError::InvalidToken)) => StatusCode::UNAUTHORIZED.into_response(),
        _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

fn upgrade_session(
    upgrade: WebSocketUpgrade,
    relay: Arc<Relay>,
    mailbox: Mailbox,
    permit: OwnedSemaphorePermit,
    expires_at: Option<Instant>,
) -> Response {
    upgrade
        .read_buffer_size(1024)
        .max_frame_size(125)
        .max_message_size(125)
        .write_buffer_size(0)
        .max_write_buffer_size(512)
        .on_upgrade(move |socket| async move {
            let _permit = permit;
            serve_session(socket, relay, mailbox, expires_at).await;
        })
}

async fn publish(
    State(relay): State<Arc<Relay>>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> StatusCode {
    if headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN;
    }
    let Some(mailbox) = fixture(&name) else {
        return StatusCode::NOT_FOUND;
    };
    relay
        .sessions
        .lock()
        .expect("session lock poisoned")
        .notify(&mailbox);
    StatusCode::NO_CONTENT
}

async fn serve_session(
    mut socket: WebSocket,
    relay: Arc<Relay>,
    mailbox: Mailbox,
    expires_at: Option<Instant>,
) {
    let id = SessionId(relay.next_id.fetch_add(1, Ordering::Relaxed));
    let (sender, receiver) = mpsc::channel(1);
    relay
        .sessions
        .lock()
        .expect("session lock poisoned")
        .register(mailbox.clone(), id, sender);
    let ready = time::timeout(WRITE_TIMEOUT, socket.send(Message::Text("ready".into()))).await;
    if matches!(ready, Ok(Ok(())))
        && deliver(&mut socket, receiver, relay.shutdown.clone(), expires_at).await
    {
        let _ = time::timeout(WRITE_TIMEOUT, socket.send(Message::Close(None))).await;
    }
    relay
        .sessions
        .lock()
        .expect("session lock poisoned")
        .remove(&mailbox, id);
}

async fn deliver(
    socket: &mut WebSocket,
    mut hints: mpsc::Receiver<Changed>,
    mut shutdown: watch::Receiver<bool>,
    expires_at: Option<Instant>,
) -> bool {
    let mut heartbeat = time::interval_at(Instant::now() + HEARTBEAT, HEARTBEAT);
    heartbeat.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    let mut awaiting_pong = false;
    let expiry = wait_for_expiry(expires_at);
    tokio::pin!(expiry);

    loop {
        let outgoing = tokio::select! {
            _ = shutdown.wait_for(|stopping| *stopping) => return true,
            _ = &mut expiry => return true,
            _ = heartbeat.tick() => {
                if awaiting_pong {
                    return true;
                }
                awaiting_pong = true;
                Message::Ping("relay".into())
            }
            hint = hints.recv() => {
                if hint.is_none() {
                    return true;
                }
                Message::Text("changed".into())
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Pong(payload))) if payload.as_ref() == b"relay" => {
                        awaiting_pong = false;
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    Some(Ok(Message::Text(_) | Message::Binary(_))) => return true,
                    _ => return false,
                }
                continue;
            }
        };
        if !matches!(
            time::timeout(WRITE_TIMEOUT, socket.send(outgoing)).await,
            Ok(Ok(()))
        ) {
            return false;
        }
    }
}

async fn wait_for_expiry(expires_at: Option<Instant>) {
    match expires_at {
        Some(deadline) => time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}
