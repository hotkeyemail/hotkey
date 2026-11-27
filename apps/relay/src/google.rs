use crate::{Mailbox, RoutingKey, Sessions};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use serde::Deserialize;
use std::{
    io::Read,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Mutex, watch};

#[derive(Deserialize, Clone)]
struct Claims {
    sub: String,
    email: String,
    email_verified: bool,
    exp: u64,
    azp: Option<String>,
}

pub(crate) struct Identity {
    pub route: RoutingKey,
    pub remaining: Duration,
}

pub(crate) fn verify(token: &str, audience: &str, keys: &JwkSet) -> Option<Identity> {
    if token.len() > 16384 {
        return None;
    }
    let header = decode_header(token).ok()?;
    if header.alg != Algorithm::RS256 {
        return None;
    }
    let kid = header.kid?;
    let key = keys.find(&kid)?;
    let key = DecodingKey::from_jwk(key).ok()?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_audience(&[audience]);
    validation.set_issuer(&["https://accounts.google.com", "accounts.google.com"]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    validation.leeway = 0;
    let claims = decode::<Claims>(token, &key, &validation).ok()?.claims;
    if !claims.email_verified
        || claims.sub.is_empty()
        || claims.azp.as_deref().is_some_and(|party| party != audience)
    {
        return None;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let remaining = claims.exp.checked_sub(now)?;
    if remaining == 0 {
        return None;
    }
    Some(Identity {
        route: RoutingKey::gmail(Mailbox::parse(&claims.email)?),
        remaining: Duration::from_secs(remaining),
    })
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(30)))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build()
        .into()
}

pub(crate) async fn keys(sender: watch::Sender<Option<Arc<JwkSet>>>) {
    let agent = agent();
    let mut unavailable = false;
    loop {
        let client = agent.clone();
        let result = tokio::task::spawn_blocking(move || {
            let mut response = client
                .get("https://www.googleapis.com/oauth2/v3/certs")
                .call()
                .ok()?;
            let lifetime = response
                .headers()
                .get("Cache-Control")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| {
                    value
                        .split(',')
                        .find_map(|part| part.trim().strip_prefix("max-age=")?.parse::<u64>().ok())
                })
                .unwrap_or(60)
                .clamp(1, 300);
            let bytes = response
                .body_mut()
                .with_config()
                .limit(65536)
                .read_to_vec()
                .ok()?;
            let keys: JwkSet = serde_json::from_slice(&bytes).ok()?;
            if keys.keys.is_empty() || keys.keys.len() > 16 {
                return None;
            }
            Some((Arc::new(keys), lifetime))
        })
        .await;
        let delay = match result {
            Ok(Some((keys, lifetime))) => {
                sender.send_replace(Some(keys));
                if unavailable {
                    eprintln!("relay identity keys recovered");
                }
                unavailable = false;
                lifetime
            }
            Ok(None) => {
                sender.send_replace(None);
                if !unavailable {
                    eprintln!("relay identity keys unavailable");
                }
                unavailable = true;
                5
            }
            Err(_) => return,
        };
        tokio::time::sleep(Duration::from_secs(delay)).await;
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pull {
    #[serde(default)]
    received_messages: Vec<Delivery>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Delivery {
    ack_id: String,
    #[serde(default)]
    message: serde_json::Value,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    email_address: String,
    history_id: String,
}

fn route(message: &serde_json::Value) -> Option<RoutingKey> {
    let data = message.get("data")?.as_str()?;
    if data.len() > 4096 {
        return None;
    }
    let bytes = STANDARD.decode(data).ok()?;
    let change: Change = serde_json::from_slice(&bytes).ok()?;
    if change.history_id.is_empty() || !change.history_id.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    Some(RoutingKey::gmail(Mailbox::parse(&change.email_address)?))
}

struct Batch {
    routes: Vec<RoutingKey>,
    malformed: usize,
    ack_failed: bool,
}

fn pull(agent: ureq::Agent, root: String, token_file: PathBuf) -> Option<Batch> {
    let mut token = String::new();
    std::fs::File::open(token_file)
        .ok()?
        .take(16385)
        .read_to_string(&mut token)
        .ok()?;
    let token = token.trim();
    if token.is_empty() || token.len() > 16384 || token.contains(['\r', '\n']) {
        return None;
    }
    let mut response = agent
        .post(format!("{root}:pull"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(r#"{"maxMessages":100}"#)
        .ok()?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(1048576)
        .read_to_vec()
        .ok()?;
    let pull: Pull = serde_json::from_slice(&bytes).ok()?;
    if pull.received_messages.len() > 100 {
        return None;
    }
    let ids: Vec<_> = pull
        .received_messages
        .iter()
        .map(|delivery| &delivery.ack_id)
        .collect();
    let ack_failed = if ids.is_empty() {
        false
    } else {
        agent
            .post(format!("{root}:acknowledge"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .send(serde_json::to_vec(&serde_json::json!({"ackIds": ids})).ok()?)
            .is_err()
    };
    let routes: Vec<_> = pull
        .received_messages
        .iter()
        .filter_map(|delivery| route(&delivery.message))
        .collect();
    Some(Batch {
        malformed: pull.received_messages.len() - routes.len(),
        routes,
        ack_failed,
    })
}

pub(crate) async fn ingress(
    subscription: String,
    token_file: PathBuf,
    sessions: Arc<Mutex<Sessions>>,
    healthy: watch::Sender<bool>,
) {
    let agent = agent();
    let mut failures = 0_u32;
    let mut forwarded = 0_u64;
    let mut malformed = 0_u64;
    let mut uncertain_acks = 0_u64;
    let mut report_at = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        let client = agent.clone();
        let sub = subscription.clone();
        let path = token_file.clone();
        let result = tokio::task::spawn_blocking(move || {
            pull(
                client,
                format!("https://pubsub.googleapis.com/v1/{sub}"),
                path,
            )
        })
        .await;
        match result {
            Ok(Some(batch)) => {
                healthy.send_replace(true);
                if failures > 0 {
                    eprintln!("relay subscriber recovered");
                }
                failures = 0;
                forwarded = forwarded.saturating_add(batch.routes.len() as u64);
                malformed = malformed.saturating_add(batch.malformed as u64);
                uncertain_acks = uncertain_acks.saturating_add(u64::from(batch.ack_failed));
                let mut registry = sessions.lock().await;
                for route in batch.routes {
                    registry.notify(&route);
                }
            }
            Ok(None) => {
                healthy.send_replace(false);
                if failures == 0 {
                    eprintln!("relay subscriber unavailable; desktops retain polling");
                }
                failures = failures.saturating_add(1);
            }
            Err(_) => return,
        }
        if tokio::time::Instant::now() >= report_at {
            eprintln!(
                "relay subscriber totals: hints={forwarded} malformed={malformed} uncertain_acks={uncertain_acks}"
            );
            report_at = tokio::time::Instant::now() + Duration::from_secs(60);
        }
        let base = (1_u64 << failures.min(5)).min(30);
        let jitter = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| u64::from(time.subsec_millis()) % 250);
        tokio::time::sleep(Duration::from_millis(base * 1000 + jitter)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_gmail_payload_and_discards_history() {
        let encode = |body: &str| serde_json::json!({"data": STANDARD.encode(body)});
        assert!(
            route(&encode(
                r#"{"emailAddress":"a@example.test","historyId":"12"}"#
            ))
            .is_some()
        );
        assert!(
            route(&encode(
                r#"{"emailAddress":"a@example.test","historyId":"bad"}"#
            ))
            .is_none()
        );
        assert!(route(&serde_json::json!({"data":"%%%"})).is_none());
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;
    #[test]
    fn verifies_signed_identity_and_rejects_untrusted_claims() {
        let keys: JwkSet = serde_json::from_str(include_str!("fixtures/google-keys.json"))
            .expect("synthetic keys");
        assert!(verify(include_str!("fixtures/valid.jwt"), "test-client", &keys).is_some());
        for token in [
            include_str!("fixtures/wrong-audience.jwt"),
            include_str!("fixtures/wrong-issuer.jwt"),
            include_str!("fixtures/unverified.jwt"),
            include_str!("fixtures/expired.jwt"),
            "malformed",
        ] {
            assert!(verify(token, "test-client", &keys).is_none());
        }
        assert!(
            verify(
                include_str!("fixtures/valid.jwt"),
                "test-client",
                &JwkSet { keys: Vec::new() }
            )
            .is_none()
        );
        let mut token = include_str!("fixtures/valid.jwt").to_owned();
        token.replace_range(token.len() - 10..token.len() - 9, "!");
        assert!(verify(&token, "test-client", &keys).is_none());
    }
}

#[cfg(test)]
mod ingress_tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn acknowledges_malformed_deliveries_and_forwards_valid_hint_after_uncertain_ack() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let address = listener.local_addr().expect("address");
        let payload = STANDARD.encode(r#"{"emailAddress":"alice@example.test","historyId":"12"}"#);
        let response = serde_json::json!({"receivedMessages":[
            {"ackId":"valid","message":{"data":payload}},
            {"ackId":"malformed","message":{"data":"%%%"}}
        ]})
        .to_string();
        let server = tokio::spawn(async move {
            let mut requests = Vec::new();
            for (status, body) in [
                ("200 OK", response.as_str()),
                ("503 Service Unavailable", "{}"),
            ] {
                let (mut socket, _) = listener.accept().await.expect("accept");
                let mut bytes = Vec::new();
                let request = loop {
                    let mut buffer = [0; 4096];
                    let size = socket.read(&mut buffer).await.expect("read");
                    assert!(size > 0 && bytes.len() < 65536);
                    bytes.extend_from_slice(&buffer[..size]);
                    if let Some(boundary) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&bytes[..boundary]);
                        let length: usize = headers
                            .lines()
                            .find_map(|line| {
                                line.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|value| value.trim().parse().expect("length"))
                            })
                            .unwrap_or(0);
                        if bytes.len() >= boundary + 4 + length {
                            break String::from_utf8(bytes).expect("utf8");
                        }
                    }
                };
                requests.push(request);
                socket.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.expect("response");
            }
            requests
        });
        let path = std::env::temp_dir().join(format!(
            "hotkey-relay-synthetic-{}-{}",
            std::process::id(),
            address.port()
        ));
        std::fs::write(&path, "synthetic-subscriber-token").expect("synthetic token");
        let token_file = path.clone();
        let routes = tokio::time::timeout(
            Duration::from_secs(5),
            tokio::task::spawn_blocking(move || {
                let agent = ureq::Agent::config_builder()
                    .timeout_global(Some(Duration::from_secs(2)))
                    .build()
                    .into();
                pull(
                    agent,
                    format!("http://{address}/v1/projects/test/subscriptions/mail"),
                    token_file,
                )
            }),
        )
        .await
        .expect("pull deadline")
        .expect("pull task")
        .expect("routes");
        std::fs::remove_file(path).expect("remove synthetic token");
        assert_eq!(routes.routes.len(), 1);
        assert_eq!(routes.malformed, 1);
        assert!(routes.ack_failed);
        let requests = tokio::time::timeout(Duration::from_secs(5), server)
            .await
            .expect("server deadline")
            .expect("server");
        assert!(requests[0].starts_with("POST /v1/projects/test/subscriptions/mail:pull "));
        assert!(requests[1].starts_with("POST /v1/projects/test/subscriptions/mail:acknowledge "));
        let body = requests[1].split("\r\n\r\n").nth(1).expect("ack body");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(body).expect("json"),
            serde_json::json!({"ackIds":["valid","malformed"]})
        );
    }
}
