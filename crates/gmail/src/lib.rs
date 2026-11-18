//! Gmail's read-only translation of the engine's provider contract.
//! HTTP and OAuth credentials stay outside the framework-independent engine.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Duration,
};

use base64::{
    Engine as _,
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
};
use hotkey_engine::{
    Capabilities, Role,
    provider::{
        Changes, ChangesPage, ListedPage, MailProvider, PriorityPage, ProviderError,
        ProviderFuture, RemoteMailbox, RemoteState,
    },
};
use serde::Deserialize;

const SCOPE: &str = "account";
const API_ROOT: &str = "https://gmail.googleapis.com/gmail/v1/users/me";
const RESPONSE_LIMIT: u64 = 64 * 1024 * 1024;

/// Obtains a current access token. Implementations own refresh and secure storage.
/// The returned token must never be logged or persisted in the mail database.
pub trait AccessToken: Send + Sync {
    fn access_token(&self) -> ProviderFuture<'_, String>;
    /// Discards a token rejected by Gmail so the next attempt can refresh it.
    fn invalidate(&self) {}
}

/// One Gmail account. Requests are bounded and blocking HTTP runs off async workers.
pub struct Gmail {
    token: Arc<dyn AccessToken>,
    agent: ureq::Agent,
    root: String,
}

impl Gmail {
    pub fn new(token: Arc<dyn AccessToken>) -> Self {
        Self::with_endpoint(token, API_ROOT.to_owned(), true)
    }

    fn with_endpoint(token: Arc<dyn AccessToken>, root: String, https_only: bool) -> Self {
        let agent = ureq::Agent::config_builder()
            .https_only(https_only)
            .timeout_global(Some(Duration::from_secs(30)))
            .max_redirects(0)
            .http_status_as_error(false)
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .build(),
            )
            .build()
            .into();
        Self { token, agent, root }
    }

    async fn get<T: serde::de::DeserializeOwned + Send + 'static>(
        &self,
        path: String,
        query: Vec<(&'static str, String)>,
        missing: ProviderError,
    ) -> Result<T, ProviderError> {
        // All other arguments stay fixed while paging a Gmail listing.
        let is_continuation = query.iter().any(|(name, _)| *name == "pageToken");
        let invalid_page = if path == "/history" {
            ProviderError::CursorExpired
        } else {
            ProviderError::PageExpired
        };
        let token = self.token.access_token().await?;
        let token_source = Arc::clone(&self.token);
        let agent = self.agent.clone();
        let url = format!("{}{path}", self.root);
        static REQUESTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
        let permit = REQUESTS
            .acquire()
            .await
            .map_err(|_| ProviderError::Temporary)?;
        tokio::task::spawn_blocking(move || {
            // A cancelled worker can drop its future while the HTTP call finishes.
            let _permit = permit;
            let mut request = agent
                .get(&url)
                .header("Authorization", format!("Bearer {token}"));
            for (key, value) in &query {
                request = request.query(key, value);
            }
            let mut response = request.call().map_err(|_| ProviderError::Temporary)?;
            match response.status().as_u16() {
                200..=299 => {}
                400 if is_continuation => return Err(invalid_page),
                401 => {
                    token_source.invalidate();
                    return Err(ProviderError::Temporary);
                }
                404 => return Err(missing),
                403 => {
                    let body = response
                        .body_mut()
                        .with_config()
                        .limit(64 * 1024)
                        .read_to_vec()
                        .map_err(|_| ProviderError::Temporary)?;
                    let error: ApiError =
                        serde_json::from_slice(&body).map_err(|_| ProviderError::Failed)?;
                    return Err(classify_forbidden(&error.error));
                }
                429 | 500..=599 => return Err(ProviderError::Temporary),
                _ => return Err(ProviderError::Failed),
            }
            let body = response
                .body_mut()
                .with_config()
                .limit(RESPONSE_LIMIT)
                .read_to_vec()
                .map_err(|_| ProviderError::Failed)?;
            serde_json::from_slice(&body).map_err(|_| ProviderError::Failed)
        })
        .await
        .map_err(|_| ProviderError::Temporary)?
    }
}

fn check_scope(scope: &str) -> Result<(), ProviderError> {
    if scope == SCOPE {
        Ok(())
    } else {
        Err(ProviderError::Failed)
    }
}

// Gmail message IDs are hexadecimal. Validating path segments also prevents URL injection.
fn message_path(reference: &str) -> Result<String, ProviderError> {
    if reference.is_empty() || !reference.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ProviderError::Failed);
    }
    Ok(format!("/messages/{reference}"))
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

#[derive(Deserialize)]
struct Labels {
    #[serde(default)]
    labels: Vec<Label>,
}
#[derive(Deserialize)]
struct Label {
    id: String,
    name: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    history_id: String,
}
#[derive(Deserialize)]
struct MessageRef {
    id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessageList {
    #[serde(default)]
    messages: Vec<MessageRef>,
    next_page_token: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadList {
    #[serde(default)]
    threads: Vec<MessageRef>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct Thread {
    id: String,
    #[serde(default)]
    messages: Vec<MessageRef>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    id: String,
    thread_id: Option<String>,
    #[serde(default)]
    label_ids: Vec<String>,
    internal_date: Option<String>,
    raw: Option<String>,
    payload: Option<Payload>,
}
#[derive(Deserialize)]
struct Payload {
    #[serde(default)]
    headers: Vec<Header>,
}
#[derive(Deserialize)]
struct Header {
    name: String,
    value: String,
}

#[derive(Deserialize)]
struct HistoryEntryMessage {
    message: MessageRef,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryEntry {
    #[serde(default)]
    messages_added: Vec<HistoryEntryMessage>,
    #[serde(default)]
    messages_deleted: Vec<HistoryEntryMessage>,
    #[serde(default)]
    labels_added: Vec<HistoryEntryMessage>,
    #[serde(default)]
    labels_removed: Vec<HistoryEntryMessage>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct History {
    #[serde(default)]
    history: Vec<HistoryEntry>,
    next_page_token: Option<String>,
    history_id: String,
}

fn role(id: &str) -> Option<Role> {
    match id {
        "INBOX" => Some(Role::Inbox),
        "SENT" => Some(Role::Sent),
        "DRAFT" => Some(Role::Drafts),
        "TRASH" => Some(Role::Trash),
        "SPAM" => Some(Role::Spam),
        "ALL" => Some(Role::All),
        _ => None,
    }
}

impl MailProvider for Gmail {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            read_inbox: true,
            organize: true,
            multi_membership: true,
        }
    }

    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        Box::pin(async move {
            let labels: Labels = self
                .get("/labels".into(), vec![], ProviderError::Failed)
                .await?;
            Ok(labels
                .labels
                .into_iter()
                .filter(|label| label.id != "UNREAD")
                .map(|label| RemoteMailbox {
                    role: role(&label.id),
                    reference: label.id,
                    name: label.name,
                })
                .collect())
        })
    }

    fn scopes(&self) -> ProviderFuture<'_, Vec<String>> {
        Box::pin(async { Ok(vec![SCOPE.to_owned()]) })
    }

    fn current_cursor<'a>(&'a self, scope: &'a str) -> ProviderFuture<'a, String> {
        Box::pin(async move {
            check_scope(scope)?;
            let profile: Profile = self
                .get("/profile".into(), vec![], ProviderError::Failed)
                .await?;
            Ok(profile.history_id)
        })
    }

    fn changes_since<'a>(&'a self, scope: &'a str, cursor: &'a str) -> ProviderFuture<'a, Changes> {
        Box::pin(async move {
            let mut page = None;
            let mut latest = BTreeMap::new();
            let mut seen_pages = BTreeSet::new();
            loop {
                let result = self.changes_page(scope, cursor, page.as_deref()).await?;
                for reference in result.changes.changed {
                    latest.insert(reference, false);
                }
                for reference in result.changes.removed {
                    latest.insert(reference, true);
                }
                let Some(next) = result.next_page else {
                    let mut changes = Changes {
                        cursor: result.changes.cursor,
                        ..Changes::default()
                    };
                    for (reference, removed) in latest {
                        if removed {
                            changes.removed.push(reference);
                        } else {
                            changes.changed.push(reference);
                        }
                    }
                    return Ok(changes);
                };
                if !seen_pages.insert(next.clone()) {
                    return Err(ProviderError::Failed);
                }
                page = Some(next);
            }
        })
    }

    fn changes_page<'a>(
        &'a self,
        scope: &'a str,
        cursor: &'a str,
        page: Option<&'a str>,
    ) -> ProviderFuture<'a, ChangesPage> {
        Box::pin(async move {
            check_scope(scope)?;
            let mut query = vec![
                ("startHistoryId", cursor.to_owned()),
                ("maxResults", "500".to_owned()),
            ];
            if let Some(page) = page {
                query.push(("pageToken", page.to_owned()));
            }
            let history: History = self
                .get("/history".into(), query, ProviderError::CursorExpired)
                .await?;
            let mut latest = BTreeMap::new();
            for entry in history.history {
                for item in entry
                    .messages_added
                    .into_iter()
                    .chain(entry.labels_added)
                    .chain(entry.labels_removed)
                {
                    latest.insert(item.message.id, false);
                }
                for item in entry.messages_deleted {
                    latest.insert(item.message.id, true);
                }
            }
            let mut changes = Changes {
                cursor: history.history_id,
                ..Changes::default()
            };
            for (reference, removed) in latest {
                if removed {
                    changes.removed.push(reference);
                } else {
                    changes.changed.push(reference);
                }
            }
            Ok(ChangesPage {
                changes,
                next_page: history.next_page_token,
            })
        })
    }

    fn list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, ListedPage> {
        Box::pin(async move {
            check_scope(scope)?;
            if limit == 0 {
                return Err(ProviderError::Failed);
            }
            let mut query = vec![
                ("maxResults", limit.min(500).to_string()),
                ("includeSpamTrash", "true".into()),
            ];
            if let Some(page) = page {
                query.push(("pageToken", page.to_owned()));
            }
            let list: MessageList = self
                .get("/messages".into(), query, ProviderError::Failed)
                .await?;
            Ok(ListedPage {
                references: list
                    .messages
                    .into_iter()
                    .map(|message| message.id)
                    .collect(),
                next_page: list.next_page_token,
            })
        })
    }

    fn priority_list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, Option<PriorityPage>> {
        Box::pin(async move {
            check_scope(scope)?;
            if limit == 0 {
                return Err(ProviderError::Failed);
            }
            // Keep each page bounded even when the configured message page is large.
            let mut query = vec![
                ("maxResults", limit.min(20).to_string()),
                ("labelIds", "INBOX".into()),
            ];
            if let Some(page) = page {
                query.push(("pageToken", page.to_owned()));
            }
            let list: ThreadList = self
                .get("/threads".into(), query, ProviderError::Failed)
                .await?;
            let mut references = Vec::new();
            let mut conversations = 0_u32;
            for thread in list.threads {
                if thread.id.is_empty() || !thread.id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return Err(ProviderError::Failed);
                }
                let thread_id = thread.id;
                let thread: Thread = match self
                    .get(
                        format!("/threads/{thread_id}"),
                        vec![("format", "minimal".into())],
                        ProviderError::CursorExpired,
                    )
                    .await
                {
                    Ok(thread) => thread,
                    Err(ProviderError::CursorExpired) => continue,
                    Err(error) => return Err(error),
                };
                if thread.id != thread_id {
                    return Err(ProviderError::Failed);
                }
                conversations = conversations.saturating_add(1);
                references.extend(thread.messages.into_iter().map(|message| message.id));
            }
            Ok(Some(PriorityPage {
                references,
                conversations,
                next_page: list.next_page_token,
            }))
        })
    }

    fn recent_list<'a>(
        &'a self,
        scope: &'a str,
        since: i64,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, Option<ListedPage>> {
        Box::pin(async move {
            check_scope(scope)?;
            if limit == 0 {
                return Err(ProviderError::Failed);
            }
            let mut query = vec![
                ("maxResults", limit.min(500).to_string()),
                ("includeSpamTrash", "true".into()),
                ("q", format!("after:{}", since.div_euclid(1000))),
            ];
            if let Some(page) = page {
                query.push(("pageToken", page.to_owned()));
            }
            let list: MessageList = self
                .get("/messages".into(), query, ProviderError::Failed)
                .await?;
            Ok(Some(ListedPage {
                references: list
                    .messages
                    .into_iter()
                    .map(|message| message.id)
                    .collect(),
                next_page: list.next_page_token,
            }))
        })
    }

    fn headers<'a>(
        &'a self,
        scope: &'a str,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            check_scope(scope)?;
            let message: Message = self
                .get(
                    message_path(reference)?,
                    vec![("format", "metadata".into())],
                    ProviderError::MessageMissing,
                )
                .await?;
            if message.id != reference {
                return Err(ProviderError::Failed);
            }
            let payload = message.payload.ok_or(ProviderError::Failed)?;
            let mut raw = String::new();
            for header in payload.headers {
                if matches!(
                    header.name.to_ascii_lowercase().as_str(),
                    "from" | "subject" | "message-id" | "date"
                ) {
                    raw.push_str(&header.name);
                    raw.push_str(": ");
                    raw.push_str(&header.value.replace(['\r', '\n'], " "));
                    raw.push_str("\r\n");
                }
            }
            raw.push_str("\r\n");
            Ok(Some(raw.into_bytes()))
        })
    }

    fn states<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteState>> {
        Box::pin(async move {
            check_scope(scope)?;
            let mut states = Vec::with_capacity(references.len());
            for reference in references {
                let path = message_path(reference)?;
                let message: Message = match self
                    .get(
                        path,
                        vec![("format", "metadata".into())],
                        ProviderError::MessageMissing,
                    )
                    .await
                {
                    Ok(message) => message,
                    Err(ProviderError::MessageMissing) => continue,
                    Err(error) => return Err(error),
                };
                if message.id != *reference {
                    return Err(ProviderError::Failed);
                }
                let received_at = message
                    .internal_date
                    .as_deref()
                    .ok_or(ProviderError::Failed)?
                    .parse()
                    .map_err(|_| ProviderError::Failed)?;
                let unread = message.label_ids.iter().any(|label| label == "UNREAD");
                states.push(RemoteState {
                    reference: message.id,
                    thread: message.thread_id,
                    mailboxes: message
                        .label_ids
                        .into_iter()
                        .filter(|label| label != "UNREAD")
                        .collect(),
                    unread,
                    received_at,
                });
            }
            Ok(states)
        })
    }

    fn raw<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, Vec<u8>> {
        Box::pin(async move {
            check_scope(scope)?;
            let message: Message = self
                .get(
                    message_path(reference)?,
                    vec![("format", "raw".into())],
                    ProviderError::MessageMissing,
                )
                .await?;
            if message.id != reference {
                return Err(ProviderError::Failed);
            }
            let raw = message.raw.ok_or(ProviderError::Failed)?;
            URL_SAFE_NO_PAD
                .decode(&raw)
                .or_else(|_| URL_SAFE.decode(&raw))
                .map_err(|_| ProviderError::Failed)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::mpsc,
        thread,
    };

    struct Token;
    impl AccessToken for Token {
        fn access_token(&self) -> ProviderFuture<'_, String> {
            Box::pin(async { Ok("synthetic-token".into()) })
        }
    }

    fn server(
        responses: Vec<(&'static str, &'static str)>,
    ) -> (Gmail, mpsc::Receiver<String>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("test listener");
        let address = listener.local_addr().expect("test address");
        let (sender, receiver) = mpsc::channel();
        let handle = thread::spawn(move || {
            for (status, body) in responses {
                let (mut stream, _) = listener.accept().expect("test connection");
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .expect("test timeout");
                let mut request = Vec::new();
                let mut buffer = [0; 1024];
                loop {
                    let read = stream.read(&mut buffer).expect("test request");
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..read]);
                    if request.windows(4).any(|part| part == b"\r\n\r\n") {
                        break;
                    }
                }
                sender
                    .send(String::from_utf8(request).expect("request is UTF-8"))
                    .expect("receiver is open");
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .expect("test response");
            }
        });
        (
            Gmail::with_endpoint(Arc::new(Token), format!("http://{address}"), false),
            receiver,
            handle,
        )
    }

    #[tokio::test]
    async fn lists_labels_and_reads_a_message() {
        let (gmail, requests, server) = server(vec![
            (
                "200 OK",
                r#"{"labels":[{"id":"INBOX","name":"Inbox"},{"id":"UNREAD","name":"Unread"},{"id":"custom","name":"Work"}]}"#,
            ),
            (
                "200 OK",
                r#"{"messages":[{"id":"abc"}],"nextPageToken":"next+page"}"#,
            ),
            (
                "200 OK",
                r#"{"id":"abc","threadId":"def","labelIds":["INBOX","UNREAD","custom"],"internalDate":"123"}"#,
            ),
            ("200 OK", r#"{"id":"abc","raw":"SGVsbG8="}"#),
        ]);
        let labels = gmail.mailboxes().await.expect("labels");
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0].role, Some(Role::Inbox));
        let page = gmail.list(SCOPE, None, 10).await.expect("list");
        assert_eq!(page.references, ["abc"]);
        assert_eq!(page.next_page.as_deref(), Some("next+page"));
        let states = gmail.states(SCOPE, &["abc".into()]).await.expect("states");
        assert_eq!(states[0].received_at, 123);
        assert!(states[0].unread);
        assert_eq!(states[0].mailboxes, ["INBOX", "custom"]);
        assert_eq!(gmail.raw(SCOPE, "abc").await.expect("raw"), b"Hello");
        server.join().expect("server completed");
        let requests: Vec<_> = requests.try_iter().collect();
        assert!(
            requests[0]
                .to_ascii_lowercase()
                .contains("authorization: bearer synthetic-token")
        );
        assert!(requests[1].contains("includeSpamTrash=true"));
        assert!(requests[2].contains("format=metadata"));
        assert!(requests[3].contains("format=raw"));
    }

    #[tokio::test]
    async fn initial_priority_listing_returns_complete_inbox_conversations() {
        let (gmail, requests, server) = server(vec![
            ("200 OK", r#"{"threads":[{"id":"a"},{"id":"b"}]}"#),
            (
                "200 OK",
                r#"{"id":"a","messages":[{"id":"11"},{"id":"12"}]}"#,
            ),
            ("200 OK", r#"{"id":"b","messages":[{"id":"13"}]}"#),
        ]);
        let page = gmail
            .priority_list(SCOPE, None, 25)
            .await
            .expect("priority listing")
            .expect("supported");
        assert_eq!(page.conversations, 2);
        assert_eq!(page.references, ["11", "12", "13"]);
        server.join().expect("server completed");
        let requests: Vec<_> = requests.try_iter().collect();
        assert!(requests[0].contains("/threads?"));
        assert!(requests[0].contains("labelIds=INBOX"));
        assert!(requests[1].contains("/threads/a?format=minimal"));
    }

    #[tokio::test]
    async fn recent_window_fetches_headers_without_downloading_bodies() {
        let (gmail, requests, server) = server(vec![
            (
                "200 OK",
                r#"{"messages":[{"id":"abc"}],"nextPageToken":"next"}"#,
            ),
            (
                "200 OK",
                r#"{"id":"abc","payload":{"headers":[{"name":"From","value":"A <a@example.test>"},{"name":"Subject","value":"Hello"},{"name":"Message-ID","value":"<id@example.test>"}]}}"#,
            ),
        ]);
        let page = gmail
            .recent_list(SCOPE, 1_700_000_000_000, None, 10)
            .await
            .expect("recent")
            .expect("supported");
        assert_eq!(page.references, ["abc"]);
        let headers = gmail
            .headers(SCOPE, "abc")
            .await
            .expect("headers")
            .expect("supported");
        let parsed = hotkey_engine::mime::parse(&headers);
        assert_eq!(parsed.subject, "Hello");
        assert!(parsed.body.is_empty());
        server.join().expect("server completed");
        let requests: Vec<_> = requests.try_iter().collect();
        assert!(requests[0].contains("q=after%3A1700000000"));
        assert!(requests[0].contains("includeSpamTrash=true"));
        assert!(requests[1].contains("format=metadata"));
    }

    #[tokio::test]
    async fn engine_reads_gmail_through_initial_sync_backfill_and_history()
    -> Result<(), Box<dyn std::error::Error>> {
        use hotkey_engine::{
            AccountId, AccountProfile, Engine, PageRequest, SyncCoverage, SyncSettings,
        };

        const LABELS: &str = r#"{"labels":[{"id":"INBOX","name":"Inbox"}]}"#;
        const FIRST: &str =
            r#"{"id":"aa","threadId":"ab","internalDate":"100","labelIds":["INBOX","UNREAD"]}"#;
        const SECOND: &str = r#"{"id":"bb","threadId":"bc","internalDate":"90","labelIds":["INBOX"],"payload":{"headers":[{"name":"Subject","value":"Older"}]}}"#;
        const RAW_FIRST: &str = r#"{"id":"aa","raw":"U3ViamVjdDogUmVjZW50DQpGcm9tOiBUZXN0IDx0ZXN0QGV4YW1wbGUudGVzdD4NCg0KUmVjZW50IGJvZHkNCg"}"#;
        const RAW_SECOND: &str = r#"{"id":"bb","raw":"U3ViamVjdDogT2xkZXINCkZyb206IFRlc3QgPHRlc3RAZXhhbXBsZS50ZXN0Pg0KDQpPbGRlciBib2R5DQo"}"#;
        let (gmail, _requests, server) = server(vec![
            ("200 OK", LABELS),
            ("200 OK", r#"{"historyId":"10"}"#),
            ("200 OK", r#"{"threads":[{"id":"ab"}]}"#),
            ("200 OK", r#"{"id":"ab","messages":[{"id":"aa"}]}"#),
            ("200 OK", FIRST),
            ("200 OK", RAW_FIRST),
            ("200 OK", r#"{"messages":[{"id":"bb"}]}"#),
            ("200 OK", SECOND),
            ("200 OK", SECOND),
            ("200 OK", LABELS),
            ("200 OK", r#"{"historyId":"11"}"#),
            ("200 OK", RAW_SECOND),
            ("200 OK", LABELS),
            (
                "200 OK",
                r#"{"history":[{"messagesDeleted":[{"message":{"id":"aa"}}]}],"historyId":"12"}"#,
            ),
            ("200 OK", r#"{"messages":[{"id":"bb"}]}"#),
            ("200 OK", SECOND),
        ]);
        let directory =
            std::env::temp_dir().join(format!("hotkey-gmail-sync-test-{}", std::process::id()));
        let engine = Engine::new(directory.clone());
        let account = AccountId(1);
        let settings = SyncSettings {
            recent_messages: 1,
            ..SyncSettings::default()
        };
        engine
            .open_account(
                account,
                AccountProfile {
                    label: "Test".into(),
                    provider_label: "Gmail".into(),
                    capabilities: gmail.capabilities(),
                },
            )
            .await?;
        let updates = engine.subscribe_mail_changes();

        engine.synchronize_once(account, &gmail, settings).await?;
        let inbox = engine.inbox(account, PageRequest::newest(5)?).await?;
        assert_eq!(inbox.messages[0].subject, "Recent");
        assert!(inbox.messages[0].body_complete);
        assert_eq!(inbox.messages[1].subject, "Older");
        assert!(!inbox.messages[1].body_complete);
        assert!(updates.has_changed()?);

        engine.synchronize_once(account, &gmail, settings).await?;
        let inbox = engine.inbox(account, PageRequest::newest(5)?).await?;
        assert_eq!(inbox.messages[1].body.trim(), "Older body");
        assert_eq!(engine.sync_coverage(account).await?, SyncCoverage::History);

        engine.synchronize_once(account, &gmail, settings).await?;
        assert_eq!(
            engine.inbox(account, PageRequest::newest(5)?).await?.total,
            1
        );
        assert_eq!(engine.sync_coverage(account).await?, SyncCoverage::Complete);
        engine.remove_account(account).await?;
        std::fs::remove_dir(directory)?;
        server.join().expect("server completed");
        Ok(())
    }

    #[tokio::test]
    async fn history_pages_are_combined_and_expired_cursors_are_distinguished() {
        let (gmail, requests, server) = server(vec![
            (
                "200 OK",
                r#"{"history":[{"messagesAdded":[{"message":{"id":"a"}}]}],"nextPageToken":"next","historyId":"3"}"#,
            ),
            (
                "200 OK",
                r#"{"history":[{"messagesDeleted":[{"message":{"id":"a"}}],"labelsAdded":[{"message":{"id":"b"}}]}],"historyId":"4"}"#,
            ),
            ("404 Not Found", "{}"),
        ]);
        let changes = gmail.changes_since(SCOPE, "1").await.expect("history");
        assert_eq!(changes.changed, ["b"]);
        assert_eq!(changes.removed, ["a"]);
        assert_eq!(changes.cursor, "4");
        assert_eq!(
            gmail.changes_since(SCOPE, "0").await,
            Err(ProviderError::CursorExpired)
        );
        server.join().expect("server completed");
        let requests: Vec<_> = requests.try_iter().collect();
        assert!(requests[1].contains("pageToken=next"));
    }

    #[tokio::test]
    async fn missing_messages_are_omitted_and_transport_errors_are_typed() {
        let (gmail, _requests, server) = server(vec![
            ("404 Not Found", "{}"),
            ("401 Unauthorized", "{}"),
            ("503 Service Unavailable", "{}"),
            (
                "403 Forbidden",
                r#"{"error":{"errors":[{"reason":"userRateLimitExceeded"}]}}"#,
            ),
            (
                "403 Forbidden",
                r#"{"error":{"errors":[{"reason":"insufficientPermissions"}]}}"#,
            ),
        ]);
        assert!(
            gmail
                .states(SCOPE, &["a".into()])
                .await
                .expect("missing is omitted")
                .is_empty()
        );
        assert_eq!(
            gmail.current_cursor(SCOPE).await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(
            gmail.current_cursor(SCOPE).await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(
            gmail.current_cursor(SCOPE).await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(
            gmail.current_cursor(SCOPE).await,
            Err(ProviderError::AuthorizationRejected)
        );
        assert_eq!(
            gmail.raw(SCOPE, "../unsafe").await,
            Err(ProviderError::Failed)
        );
        server.join().expect("server completed");
    }
}
