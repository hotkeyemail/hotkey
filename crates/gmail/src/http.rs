//! Authorized, bounded HTTP requests to the Gmail REST API.
//!
//! Every request shares one status classification. Callers then translate a
//! [`RequestFailure`] for their purpose, because the same status means different
//! things when reading, organizing and sending: a 401 is retried later when
//! reading, but proves a send was never delivered.
use std::sync::Arc;

use hotkey_engine::provider::ProviderError;
use serde::Deserialize;

use crate::{AccessToken, Gmail};

/// The largest successful response read. Raw messages are base64 inside JSON, so
/// this bounds the biggest message the adapter downloads.
const RESPONSE_LIMIT: u64 = 64 * 1024 * 1024;

/// Error bodies are only read to find the reason for a 403.
const ERROR_BODY_LIMIT: u64 = 64 * 1024;

/// Bounds Gmail requests in flight across every account in the process, so a
/// large backfill cannot exhaust Gmail's per-user concurrency quota.
static REQUESTS_IN_FLIGHT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

/// Why a request did not produce a usable successful response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RequestFailure {
    /// The request was certainly never sent: no access token was available, or
    /// the request limiter is closed. Carries the reason for ordinary callers.
    NotSent(ProviderError),
    /// No complete response arrived: a connection failure, a timeout or a lost
    /// worker. The request may or may not have reached Gmail.
    NoResponse,
    /// 401. The token has already been invalidated so the next attempt refreshes it.
    Unauthorized,
    /// 403, classified by its reason: a rate limit, a missing permission or other.
    Forbidden(ProviderError),
    /// 404.
    NotFound,
    /// 400.
    BadRequest,
    /// Any other 4xx except 429.
    ClientError,
    /// 429 or 5xx: Gmail is throttling or failing.
    Unavailable,
    /// A status Gmail's API does not use for these requests, such as a redirect.
    UnexpectedStatus,
    /// A 2xx whose body could not be read within the limit. The request itself
    /// succeeded, which matters to callers that change state.
    UnreadableSuccess,
}

impl RequestFailure {
    /// The ordinary meaning of a failure for requests that are safe to repeat.
    /// `missing` is what a 404 means to the caller.
    pub(crate) fn into_provider_error(self, missing: ProviderError) -> ProviderError {
        match self {
            Self::NotSent(error) | Self::Forbidden(error) => error,
            Self::NoResponse | Self::Unauthorized | Self::Unavailable => ProviderError::Temporary,
            Self::NotFound => missing,
            Self::BadRequest
            | Self::ClientError
            | Self::UnexpectedStatus
            | Self::UnreadableSuccess => ProviderError::Failed,
        }
    }
}

/// The HTTP method, with the body only where the method has one.
enum Method {
    Get,
    /// `json_body` is serialized JSON, or `None` for an empty body.
    Post {
        json_body: Option<Vec<u8>>,
    },
    /// Replaces a resource with the serialized JSON body.
    Put {
        json_body: Vec<u8>,
    },
    /// Changes only the fields in the serialized JSON body.
    Patch {
        json_body: Vec<u8>,
    },
    Delete,
}

impl Gmail {
    /// Reads and decodes a JSON resource. `missing` is the error for a 404.
    pub(crate) async fn get<T: serde::de::DeserializeOwned + Send + 'static>(
        &self,
        path: String,
        query: Vec<(&'static str, String)>,
        missing: ProviderError,
    ) -> Result<T, ProviderError> {
        // All other arguments stay fixed while paging a Gmail listing, so a 400 on a
        // continuation means Gmail no longer accepts the page token.
        let is_continuation = query.iter().any(|(name, _)| *name == "pageToken");
        let invalid_page = if path == "/history" {
            ProviderError::CursorExpired
        } else {
            ProviderError::PageExpired
        };
        let decoded = self
            .execute(Method::Get, path, query, |body| {
                serde_json::from_slice::<T>(body)
            })
            .await;
        match decoded {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(_)) => Err(ProviderError::Failed),
            Err(RequestFailure::BadRequest) if is_continuation => Err(invalid_page),
            Err(failure) => Err(failure.into_provider_error(missing)),
        }
    }

    /// Posts a serialized JSON body, or an empty body when `json_body` is `None`.
    ///
    /// `read_success` turns a successful response body into the caller's result. It
    /// runs on the blocking thread so large responses are decoded off async workers.
    /// The raw [`RequestFailure`] is returned because writes interpret statuses
    /// differently from reads.
    pub(crate) async fn post<T, ReadSuccess>(
        &self,
        path: String,
        json_body: Option<Vec<u8>>,
        read_success: ReadSuccess,
    ) -> Result<T, RequestFailure>
    where
        T: Send + 'static,
        ReadSuccess: FnOnce(&[u8]) -> T + Send + 'static,
    {
        self.execute(Method::Post { json_body }, path, Vec::new(), read_success)
            .await
    }

    /// Replaces a resource with a serialized JSON body. Shares the request path and
    /// status classification of [`Gmail::post`].
    pub(crate) async fn put<T, ReadSuccess>(
        &self,
        path: String,
        json_body: Vec<u8>,
        read_success: ReadSuccess,
    ) -> Result<T, RequestFailure>
    where
        T: Send + 'static,
        ReadSuccess: FnOnce(&[u8]) -> T + Send + 'static,
    {
        self.execute(Method::Put { json_body }, path, Vec::new(), read_success)
            .await
    }

    /// Changes some fields of a resource. Shares the request path and status
    /// classification of [`Gmail::post`].
    pub(crate) async fn patch<T, ReadSuccess>(
        &self,
        path: String,
        json_body: Vec<u8>,
        read_success: ReadSuccess,
    ) -> Result<T, RequestFailure>
    where
        T: Send + 'static,
        ReadSuccess: FnOnce(&[u8]) -> T + Send + 'static,
    {
        self.execute(Method::Patch { json_body }, path, Vec::new(), read_success)
            .await
    }

    /// Deletes a resource. Gmail answers with an empty body, which `read_success`
    /// receives as an empty slice.
    pub(crate) async fn delete<T, ReadSuccess>(
        &self,
        path: String,
        read_success: ReadSuccess,
    ) -> Result<T, RequestFailure>
    where
        T: Send + 'static,
        ReadSuccess: FnOnce(&[u8]) -> T + Send + 'static,
    {
        self.execute(Method::Delete, path, Vec::new(), read_success)
            .await
    }

    /// Sends one request with the account's token, bounded by the shared limiter,
    /// the agent's 30 second global timeout and the response size limit.
    async fn execute<T, ReadSuccess>(
        &self,
        method: Method,
        path: String,
        query: Vec<(&'static str, String)>,
        read_success: ReadSuccess,
    ) -> Result<T, RequestFailure>
    where
        T: Send + 'static,
        ReadSuccess: FnOnce(&[u8]) -> T + Send + 'static,
    {
        let token = self
            .token
            .access_token()
            .await
            .map_err(RequestFailure::NotSent)?;
        let token_source = Arc::clone(&self.token);
        let agent = self.agent.clone();
        let url = format!("{}{path}", self.root);
        let permit = REQUESTS_IN_FLIGHT
            .acquire()
            .await
            .map_err(|_| RequestFailure::NotSent(ProviderError::Temporary))?;
        // Blocking HTTP stays off the async workers.
        tokio::task::spawn_blocking(move || {
            // A cancelled caller can drop its future while this call finishes, so the
            // permit lives with the HTTP call rather than with the caller.
            let _permit = permit;
            let authorization = format!("Bearer {token}");
            let sent = match method {
                Method::Get => {
                    let request = agent.get(&url).header("Authorization", &authorization);
                    with_query(request, &query).call()
                }
                Method::Post { json_body } => {
                    let request = agent.post(&url).header("Authorization", &authorization);
                    let request = with_query(request, &query);
                    match json_body {
                        Some(body) => send_json(request, body),
                        None => request.send_empty(),
                    }
                }
                Method::Put { json_body } => {
                    let request = agent.put(&url).header("Authorization", &authorization);
                    send_json(with_query(request, &query), json_body)
                }
                Method::Patch { json_body } => {
                    let request = agent.patch(&url).header("Authorization", &authorization);
                    send_json(with_query(request, &query), json_body)
                }
                Method::Delete => {
                    let request = agent.delete(&url).header("Authorization", &authorization);
                    with_query(request, &query).call()
                }
            };
            let mut response = sent.map_err(|_| RequestFailure::NoResponse)?;
            classify_status(&mut response, token_source.as_ref())?;
            let body = response
                .body_mut()
                .with_config()
                .limit(RESPONSE_LIMIT)
                .read_to_vec()
                .map_err(|_| RequestFailure::UnreadableSuccess)?;
            Ok(read_success(&body))
        })
        .await
        .map_err(|_| RequestFailure::NoResponse)?
    }
}

fn send_json(
    request: ureq::RequestBuilder<ureq::typestate::WithBody>,
    body: Vec<u8>,
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    request
        .header("Content-Type", "application/json")
        .send(body)
}

fn with_query<Body>(
    mut request: ureq::RequestBuilder<Body>,
    query: &[(&'static str, String)],
) -> ureq::RequestBuilder<Body> {
    for (name, value) in query {
        request = request.query(name, value);
    }
    request
}

/// The one place HTTP statuses are interpreted.
fn classify_status(
    response: &mut ureq::http::Response<ureq::Body>,
    token_source: &dyn AccessToken,
) -> Result<(), RequestFailure> {
    match response.status().as_u16() {
        200..=299 => Ok(()),
        400 => Err(RequestFailure::BadRequest),
        401 => {
            token_source.invalidate();
            Err(RequestFailure::Unauthorized)
        }
        403 => Err(RequestFailure::Forbidden(forbidden_reason(response))),
        404 => Err(RequestFailure::NotFound),
        429 | 500..=599 => Err(RequestFailure::Unavailable),
        status if (400..500).contains(&status) => Err(RequestFailure::ClientError),
        _ => Err(RequestFailure::UnexpectedStatus),
    }
}

fn forbidden_reason(response: &mut ureq::http::Response<ureq::Body>) -> ProviderError {
    let Ok(body) = response
        .body_mut()
        .with_config()
        .limit(ERROR_BODY_LIMIT)
        .read_to_vec()
    else {
        return ProviderError::Temporary;
    };
    match serde_json::from_slice::<ApiError>(&body) {
        Ok(error) => classify_forbidden(&error.error),
        Err(_) => ProviderError::Failed,
    }
}

#[derive(Deserialize)]
struct ApiError {
    error: ApiErrorBody,
}

#[derive(Deserialize)]
struct ApiErrorBody {
    #[serde(default)]
    errors: Vec<ApiErrorDetail>,
    #[serde(default)]
    details: Vec<ApiErrorDetail>,
}

#[derive(Deserialize)]
struct ApiErrorDetail {
    reason: Option<String>,
}

/// Gmail answers 403 both for rate limits and for missing permissions.
fn classify_forbidden(error: &ApiErrorBody) -> ProviderError {
    for detail in error.errors.iter().chain(&error.details) {
        match detail.reason.as_deref() {
            Some("rateLimitExceeded" | "userRateLimitExceeded") => return ProviderError::Temporary,
            Some("insufficientPermissions" | "ACCESS_TOKEN_SCOPE_INSUFFICIENT") => {
                return ProviderError::AuthorizationRejected;
            }
            _ => {}
        }
    }
    ProviderError::Failed
}
