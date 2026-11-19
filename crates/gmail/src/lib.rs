//! Gmail's translation of the engine's provider contract: reading, organizing
//! with labels, sending and drafts. HTTP and OAuth credentials stay outside the
//! framework-independent engine.
mod drafts;
mod http;
mod labels;
#[cfg(test)]
mod live_tests;
mod organize;
mod send;
#[cfg(test)]
mod test_support;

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
        ApplyResult, Changes, ChangesPage, DraftSave, DraftSaveOutcome, ListedPage, MailProvider,
        Outgoing, PriorityPage, ProviderError, ProviderFuture, RemoteDraft, RemoteDraftContent,
        RemoteMailbox, RemoteOperation, RemoteState, SendOutcome,
    },
};
use serde::Deserialize;

const SCOPE: &str = "account";
const API_ROOT: &str = "https://gmail.googleapis.com/gmail/v1/users/me";

/// Gmail models read state as this label. The engine sees it as a flag instead,
/// so it is never reported as a mailbox.
const UNREAD_LABEL: &str = "UNREAD";
/// Gmail's Trash label, which only its dedicated trash calls can change.
const TRASH_LABEL: &str = "TRASH";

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
}

fn check_scope(scope: &str) -> Result<(), ProviderError> {
    if scope == SCOPE {
        Ok(())
    } else {
        Err(ProviderError::Failed)
    }
}

/// Gmail message and thread IDs are hexadecimal. Checking this before using an ID
/// in a URL path also prevents path injection.
fn is_gmail_id(reference: &str) -> bool {
    !reference.is_empty() && reference.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn message_path(reference: &str) -> Result<String, ProviderError> {
    if !is_gmail_id(reference) {
        return Err(ProviderError::Failed);
    }
    Ok(format!("/messages/{reference}"))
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
        "STARRED" => Some(Role::Starred),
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

    fn supports_organizing_push(&self) -> bool {
        true
    }

    fn apply<'a>(&'a self, operation: &'a RemoteOperation) -> ProviderFuture<'a, ApplyResult> {
        Box::pin(self.apply_operation(operation))
    }

    fn supports_sending(&self) -> bool {
        true
    }

    fn send<'a>(&'a self, message: Outgoing<'a>) -> ProviderFuture<'a, SendOutcome> {
        Box::pin(self.send_message(message))
    }

    fn find_sent<'a>(&'a self, rfc_message_id: &'a str) -> ProviderFuture<'a, bool> {
        Box::pin(self.find_sent_message(rfc_message_id))
    }

    fn supports_drafts(&self) -> bool {
        true
    }

    fn save_draft<'a>(&'a self, draft: DraftSave<'a>) -> ProviderFuture<'a, DraftSaveOutcome> {
        Box::pin(self.save_remote_draft(draft))
    }

    fn delete_draft<'a>(&'a self, reference: &'a str) -> ProviderFuture<'a, ()> {
        Box::pin(self.delete_remote_draft(reference))
    }

    fn list_drafts(&self) -> ProviderFuture<'_, Vec<RemoteDraft>> {
        Box::pin(self.list_remote_drafts())
    }

    fn read_draft<'a>(
        &'a self,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<RemoteDraftContent>> {
        Box::pin(self.read_remote_draft(reference))
    }

    fn supports_label_management(&self) -> bool {
        true
    }

    fn create_label<'a>(&'a self, name: &'a str) -> ProviderFuture<'a, RemoteMailbox> {
        Box::pin(self.create_remote_label(name))
    }

    fn rename_label<'a>(&'a self, reference: &'a str, name: &'a str) -> ProviderFuture<'a, ()> {
        Box::pin(self.rename_remote_label(reference, name))
    }

    fn delete_label<'a>(&'a self, reference: &'a str) -> ProviderFuture<'a, ()> {
        Box::pin(self.delete_remote_label(reference))
    }

    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        Box::pin(async move {
            let labels: Labels = self
                .get("/labels".into(), vec![], ProviderError::Failed)
                .await?;
            Ok(labels
                .labels
                .into_iter()
                .filter(|label| label.id != UNREAD_LABEL)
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
                if !is_gmail_id(&thread.id) {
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
                let unread = message.label_ids.iter().any(|label| label == UNREAD_LABEL);
                states.push(RemoteState {
                    reference: message.id,
                    thread: message.thread_id,
                    mailboxes: message
                        .label_ids
                        .into_iter()
                        .filter(|label| label != UNREAD_LABEL)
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
    use crate::test_support::FakeGmail;

    #[tokio::test]
    async fn lists_labels_and_reads_a_message() {
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"labels":[{"id":"INBOX","name":"Inbox"},{"id":"UNREAD","name":"Unread"},{"id":"STARRED","name":"Starred"},{"id":"custom","name":"Work"}]}"#,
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
        let gmail = &fake.gmail;
        let labels = gmail.mailboxes().await.expect("labels");
        let roles: Vec<_> = labels.iter().map(|label| label.role).collect();
        assert_eq!(roles, [Some(Role::Inbox), Some(Role::Starred), None]);
        let page = gmail.list(SCOPE, None, 10).await.expect("list");
        assert_eq!(page.references, ["abc"]);
        assert_eq!(page.next_page.as_deref(), Some("next+page"));
        let states = gmail.states(SCOPE, &["abc".into()]).await.expect("states");
        assert_eq!(states[0].received_at, 123);
        assert!(states[0].unread);
        assert_eq!(states[0].mailboxes, ["INBOX", "custom"]);
        assert_eq!(gmail.raw(SCOPE, "abc").await.expect("raw"), b"Hello");
        let requests = fake.finish();
        assert_eq!(
            requests[0].header("authorization"),
            Some("Bearer synthetic-token")
        );
        assert_eq!(requests[1].query_value("includeSpamTrash"), Some("true"));
        assert_eq!(requests[2].query_value("format"), Some("metadata"));
        assert_eq!(requests[3].query_value("format"), Some("raw"));
    }

    #[tokio::test]
    async fn initial_priority_listing_returns_complete_inbox_conversations() {
        let fake = FakeGmail::start(vec![
            ("200 OK", r#"{"threads":[{"id":"a"},{"id":"b"}]}"#),
            (
                "200 OK",
                r#"{"id":"a","messages":[{"id":"11"},{"id":"12"}]}"#,
            ),
            ("200 OK", r#"{"id":"b","messages":[{"id":"13"}]}"#),
        ]);
        let page = fake
            .gmail
            .priority_list(SCOPE, None, 25)
            .await
            .expect("priority listing")
            .expect("supported");
        assert_eq!(page.conversations, 2);
        assert_eq!(page.references, ["11", "12", "13"]);
        let requests = fake.finish();
        assert_eq!(requests[0].path, "/threads");
        assert_eq!(requests[0].query_value("labelIds"), Some("INBOX"));
        assert_eq!(requests[1].path, "/threads/a");
        assert_eq!(requests[1].query_value("format"), Some("minimal"));
    }

    #[tokio::test]
    async fn recent_window_fetches_headers_without_downloading_bodies() {
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"messages":[{"id":"abc"}],"nextPageToken":"next"}"#,
            ),
            (
                "200 OK",
                r#"{"id":"abc","payload":{"headers":[{"name":"From","value":"A <a@example.test>"},{"name":"Subject","value":"Hello"},{"name":"Message-ID","value":"<id@example.test>"}]}}"#,
            ),
        ]);
        let gmail = &fake.gmail;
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
        let requests = fake.finish();
        assert!(requests[0].raw_query.contains("q=after%3A1700000000"));
        assert_eq!(requests[0].query_value("includeSpamTrash"), Some("true"));
        assert_eq!(requests[1].query_value("format"), Some("metadata"));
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
        let fake = FakeGmail::start(vec![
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
        let gmail = &fake.gmail;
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
                    address: None,
                },
            )
            .await?;
        let updates = engine.subscribe_mail_changes();

        engine.synchronize_once(account, gmail, settings).await?;
        let inbox = engine.inbox(account, PageRequest::newest(5)?).await?;
        assert_eq!(inbox.messages[0].subject, "Recent");
        assert!(inbox.messages[0].body_complete);
        assert_eq!(inbox.messages[1].subject, "Older");
        assert!(!inbox.messages[1].body_complete);
        assert!(updates.has_changed()?);

        engine.synchronize_once(account, gmail, settings).await?;
        let inbox = engine.inbox(account, PageRequest::newest(5)?).await?;
        assert_eq!(
            engine
                .message(account, inbox.messages[1].id)
                .await?
                .body
                .trim(),
            "Older body"
        );
        assert_eq!(engine.sync_coverage(account).await?, SyncCoverage::History);

        engine.synchronize_once(account, gmail, settings).await?;
        assert_eq!(
            engine.inbox(account, PageRequest::newest(5)?).await?.total,
            1
        );
        assert_eq!(engine.sync_coverage(account).await?, SyncCoverage::Complete);
        engine.remove_account(account).await?;
        std::fs::remove_dir(directory)?;
        fake.finish();
        Ok(())
    }

    #[tokio::test]
    async fn history_pages_are_combined_and_expired_cursors_are_distinguished() {
        let fake = FakeGmail::start(vec![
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
        let gmail = &fake.gmail;
        let changes = gmail.changes_since(SCOPE, "1").await.expect("history");
        assert_eq!(changes.changed, ["b"]);
        assert_eq!(changes.removed, ["a"]);
        assert_eq!(changes.cursor, "4");
        assert_eq!(
            gmail.changes_since(SCOPE, "0").await,
            Err(ProviderError::CursorExpired)
        );
        let requests = fake.finish();
        assert_eq!(requests[1].query_value("pageToken"), Some("next"));
    }

    #[tokio::test]
    async fn missing_messages_are_omitted_and_transport_errors_are_typed() {
        let fake = FakeGmail::start(vec![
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
        let gmail = &fake.gmail;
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
        let token = Arc::clone(&fake.token);
        assert_eq!(fake.finish().len(), 5);
        assert_eq!(token.invalidations(), 1);
    }
}
