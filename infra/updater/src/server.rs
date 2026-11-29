//! HTTP policy and immutable catalog snapshots. No request logging or client IDs.
use crate::{Catalog, RequestError, UpdateRequest};
use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{Request, State},
    http::{Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Semaphore, watch};

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub catalog: Catalog,
    pub refreshed: Instant,
}
#[derive(Clone)]
pub struct ServerState {
    pub catalog: watch::Receiver<Option<Arc<Snapshot>>>,
    pub max_age: Duration,
    pub max_path_bytes: usize,
    pub requests: Arc<Semaphore>,
}
impl ServerState {
    pub fn new(catalog: watch::Receiver<Option<Arc<Snapshot>>>) -> Self {
        Self {
            catalog,
            max_age: Duration::from_secs(86400),
            max_path_bytes: 2048,
            requests: Arc::new(Semaphore::new(64)),
        }
    }
}
pub fn router(state: ServerState) -> Router {
    Router::new().fallback(handle).with_state(state)
}

#[derive(Serialize)]
struct Update<'a> {
    version: String,
    notes: &'a str,
    pub_date: &'a str,
    url: &'a str,
    signature: &'a str,
}

async fn handle(State(state): State<ServerState>, request: Request) -> Response {
    let mut response = respond(&state, request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}
async fn respond(state: &ServerState, request: Request) -> Response {
    let Ok(_permit) = state.requests.try_acquire() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    if request.uri().path().len() > state.max_path_bytes {
        return StatusCode::URI_TOO_LONG.into_response();
    }
    if request.method() != Method::GET {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let (parts, body) = request.into_parts();
    // Never wait indefinitely for a streamed GET body, even when its length is unknown.
    match tokio::time::timeout(Duration::from_secs(2), to_bytes(body, 0)).await {
        Ok(Ok(_)) => {}
        _ => return StatusCode::BAD_REQUEST.into_response(),
    }
    if parts.uri.path() == "/healthz" {
        return StatusCode::OK.into_response();
    }
    let snapshot = state.catalog.borrow().clone();
    let fresh = snapshot
        .as_ref()
        .filter(|s| s.refreshed.elapsed() < state.max_age);
    if parts.uri.path() == "/readyz" {
        return if fresh.is_some() {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        }
        .into_response();
    }
    let check = match UpdateRequest::from_path(parts.uri.path()) {
        Ok(check) => check,
        Err(RequestError::Path | RequestError::Platform) => {
            return StatusCode::NOT_FOUND.into_response();
        }
        Err(_) => return StatusCode::BAD_REQUEST.into_response(),
    };
    let Some(snapshot) = fresh else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    match snapshot
        .catalog
        .offer(&check.channel, check.platform, check.current)
    {
        Err(_) => StatusCode::NOT_FOUND.into_response(),
        Ok(None) => StatusCode::NO_CONTENT.into_response(),
        Ok(Some(offer)) => {
            let wire = Update {
                version: offer.release.version.to_string(),
                notes: &offer.release.notes,
                pub_date: &offer.release.pub_date,
                url: offer.artifact.url(),
                signature: offer.artifact.signature(),
            };
            match serde_json::to_vec(&wire) {
                Ok(bytes) => (
                    [(header::CONTENT_TYPE, "application/json")],
                    Body::from(bytes),
                )
                    .into_response(),
                Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        manifest,
        polling::{FetchError, publish},
    };
    fn catalog(yanked: bool) -> Catalog {
        let bytes = format!(
            r#"{{"releases":[{{"channel":"stable","version":"0.2.0","notes":"Synthetic","pub_date":"2026-11-21T00:00:00Z","yanked":{yanked},"artifacts":{{"darwin-aarch64":{{"url":"https://example.test/a.tar.gz","signature":"dGVzdA=="}}}}}}]}}"#
        );
        manifest::decode(bytes.as_bytes(), 1024, 1000)
            .expect("synthetic fixture or local test operation succeeds")
    }
    async fn request(state: &ServerState, path: &str) -> Response {
        handle(
            State(state.clone()),
            Request::builder()
                .uri(path)
                .body(Body::empty())
                .expect("synthetic fixture or local test operation succeeds"),
        )
        .await
    }
    const CHECK: &str = "/v1/stable/darwin/aarch64/0.1.0";

    #[tokio::test]
    async fn refresh_failure_preserves_age_and_withdrawal_replaces_catalog() {
        let (sender, receiver) = watch::channel(None);
        let state = ServerState::new(receiver);
        assert_eq!(
            request(&state, CHECK).await.status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(request(&state, "/healthz").await.status(), StatusCode::OK);
        assert_eq!(
            request(&state, "/readyz").await.status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        publish(Ok(catalog(false)), &sender);
        let before = sender
            .borrow()
            .clone()
            .expect("synthetic fixture or local test operation succeeds");
        let response = request(&state, CHECK).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let json: serde_json::Value = serde_json::from_slice(
            &to_bytes(response.into_body(), 4096)
                .await
                .expect("synthetic fixture or local test operation succeeds"),
        )
        .expect("synthetic fixture or local test operation succeeds");
        assert_eq!(json["version"], "0.2.0");
        assert_eq!(json["signature"], "dGVzdA==");
        publish(Err(FetchError::Transport), &sender);
        assert!(Arc::ptr_eq(
            &before,
            sender
                .borrow()
                .as_ref()
                .expect("synthetic fixture or local test operation succeeds")
        ));
        assert_eq!(request(&state, CHECK).await.status(), StatusCode::OK);
        sender.send_replace(Some(Arc::new(Snapshot {
            catalog: catalog(false),
            refreshed: Instant::now() - Duration::from_secs(86401),
        })));
        assert_eq!(
            request(&state, CHECK).await.status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        publish(Ok(catalog(true)), &sender);
        assert_eq!(
            request(&state, CHECK).await.status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(request(&state, "/readyz").await.status(), StatusCode::OK);
    }
    #[tokio::test]
    async fn rejects_malformed_requests_bodies_and_excess_concurrency() {
        let (sender, receiver) = watch::channel(None);
        publish(Ok(catalog(false)), &sender);
        let state = ServerState::new(receiver);
        for (path, status) in [
            ("/v1/stable/darwin/aarch64/invalid", StatusCode::BAD_REQUEST),
            ("/v1/unknown/darwin/aarch64/0.1.0", StatusCode::NOT_FOUND),
            ("/v1/stable/linux/aarch64/0.1.0", StatusCode::NOT_FOUND),
            ("/v1/stable/darwin/aarch64/0.2.0", StatusCode::NO_CONTENT),
        ] {
            assert_eq!(request(&state, path).await.status(), status);
        }
        let body = Request::builder()
            .uri(CHECK)
            .body(Body::from("unexpected"))
            .expect("synthetic fixture or local test operation succeeds");
        assert_eq!(
            handle(State(state.clone()), body).await.status(),
            StatusCode::BAD_REQUEST
        );
        let post = Request::builder()
            .method(Method::POST)
            .uri(CHECK)
            .body(Body::empty())
            .expect("synthetic fixture or local test operation succeeds");
        assert_eq!(
            handle(State(state.clone()), post).await.status(),
            StatusCode::METHOD_NOT_ALLOWED
        );
        assert_eq!(
            request(&state, &format!("/{}", "a".repeat(2048)))
                .await
                .status(),
            StatusCode::URI_TOO_LONG
        );
        let _permits = state
            .requests
            .acquire_many(64)
            .await
            .expect("synthetic fixture or local test operation succeeds");
        assert_eq!(
            request(&state, CHECK).await.status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
    }
    #[tokio::test]
    async fn serves_real_http_without_caching() {
        let (sender, receiver) = watch::channel(None);
        publish(Ok(catalog(false)), &sender);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("synthetic fixture or local test operation succeeds");
        let address = listener
            .local_addr()
            .expect("synthetic fixture or local test operation succeeds");
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let serving = tokio::spawn(async move {
            axum::serve(listener, router(ServerState::new(receiver)))
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await
                .expect("synthetic fixture or local test operation succeeds");
        });
        tokio::task::spawn_blocking(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder().proxy(None).build().into();
            let mut response = agent
                .get(format!("http://{address}{CHECK}"))
                .call()
                .expect("synthetic fixture or local test operation succeeds");
            assert_eq!(response.status(), 200);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            let body = response
                .body_mut()
                .read_to_string()
                .expect("synthetic fixture or local test operation succeeds");
            assert!(body.contains("0.2.0"));
        })
        .await
        .expect("synthetic fixture or local test operation succeeds");
        stop.send(())
            .expect("synthetic fixture or local test operation succeeds");
        tokio::time::timeout(Duration::from_secs(2), serving)
            .await
            .expect("synthetic fixture or local test operation succeeds")
            .expect("synthetic fixture or local test operation succeeds");
    }
}
