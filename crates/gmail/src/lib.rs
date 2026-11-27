//! Gmail's translation of the engine's provider contract: reading, organizing
//! with labels, sending and drafts. HTTP and OAuth credentials stay outside the
//! framework-independent engine.
mod attachment;
mod drafts;
mod fetch;
mod history;
mod http;
mod labels;
mod limits;
#[cfg(test)]
mod live_tests;
mod metrics;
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
    Capabilities, Category, MailboxKind, Role, StarColor,
    budget::Lane,
    provider::{
        ApplyResult, AttachmentRequest, Changes, ChangesPage, DraftSave, DraftSaveOutcome,
        FolderDeletion, ListedPage, MailProvider, Outgoing, PriorityPage, ProviderError,
        ProviderFuture, RemoteDraft, RemoteDraftContent, RemoteFull, RemoteHead, RemoteMailbox,
        RemoteOperation, RemoteState, SendOutcome,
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

pub trait NotificationConnector: Send + Sync {
    fn open<'a>(
        &'a self,
        gmail: &'a Gmail,
    ) -> ProviderFuture<'a, Option<Box<dyn hotkey_engine::notification::NotificationChannel>>>;
}

/// One Gmail account. Requests are bounded and blocking HTTP runs off async workers.
///
/// Cloning is cheap and shares the account's budget, connections and counters; a
/// clone made by [`MailProvider::with_lane`] differs only in the lane its reads use.
#[derive(Clone)]
pub struct Gmail {
    token: Arc<dyn AccessToken>,
    agent: ureq::Agent,
    root: String,
    metrics: Arc<metrics::Metrics>,
    limits: Arc<limits::Limits>,
    lane: Lane,
    notifications: Option<Arc<dyn NotificationConnector>>,
}

impl Gmail {
    pub fn with_notifications(mut self, connector: Arc<dyn NotificationConnector>) -> Self {
        self.notifications = Some(connector);
        self
    }

    pub async fn watch(&self, topic: &str) -> Result<u64, ProviderError> {
        #[derive(Deserialize)]
        struct Watch {
            expiration: String,
        }
        let body = serde_json::to_vec(&serde_json::json!({"topicName": topic}))
            .map_err(|_| ProviderError::Failed)?;
        let watch: Watch = self
            .post("/watch".to_owned(), Some(body), |bytes| {
                serde_json::from_slice(bytes)
            })
            .await
            .map_err(|error| error.into_provider_error(ProviderError::Failed))?
            .map_err(|_| ProviderError::Failed)?;
        watch.expiration.parse().map_err(|_| ProviderError::Failed)
    }

    pub fn new(token: Arc<dyn AccessToken>) -> Self {
        Self::with_limits(token, API_ROOT.to_owned(), true, limits::Limits::gmail())
    }

    fn with_limits(
        token: Arc<dyn AccessToken>,
        root: String,
        https_only: bool,
        limits: limits::Limits,
    ) -> Self {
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
        Self {
            token,
            agent,
            root,
            metrics: Arc::default(),
            limits: Arc::new(limits),
            // A handle the engine did not tag keeps up with the account; the engine
            // tags its own with `with_lane`.
            lane: Lane::Incremental,
            notifications: None,
        }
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
    color: Option<LabelColor>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LabelColor {
    background_color: Option<String>,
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
    snippet: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Payload {
    #[serde(default)]
    headers: Vec<Header>,
    /// Empty for parts that are not files.
    #[serde(default)]
    filename: String,
    body: Option<PartBody>,
    #[serde(default)]
    parts: Vec<Payload>,
}
/// A part's body: inline data for small parts, an attachment ID for larger ones.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartBody {
    attachment_id: Option<String>,
    size: Option<u64>,
    data: Option<String>,
}
#[derive(Deserialize)]
struct AttachmentBody {
    data: String,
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

/// What Gmail's own bookkeeping labels are. Its inbox tabs, importance marker, chat
/// and the colored stars of "superstars" have no role; the person's labels (`Label_…`)
/// are plain.
fn kind(id: &str) -> MailboxKind {
    match id {
        "CATEGORY_PERSONAL" => MailboxKind::Category(Category::Personal),
        "CATEGORY_SOCIAL" => MailboxKind::Category(Category::Social),
        "CATEGORY_PROMOTIONS" => MailboxKind::Category(Category::Promotions),
        "CATEGORY_UPDATES" => MailboxKind::Category(Category::Updates),
        "CATEGORY_FORUMS" => MailboxKind::Category(Category::Forums),
        "IMPORTANT" => MailboxKind::Important,
        "CHAT" => MailboxKind::Chat,
        _ => star_color(id).map_or(MailboxKind::Label, MailboxKind::Star),
    }
}

/// The color of a superstar label. The glyph variants (`RED_BANG`, `BLUE_INFO`, …)
/// are shown as a star of their color: the interface has one star shape.
fn star_color(id: &str) -> Option<StarColor> {
    let (color, glyph) = id.split_once('_')?;
    if !matches!(
        glyph,
        "STAR" | "BANG" | "INFO" | "GUILLEMET" | "CHECK" | "QUESTION"
    ) {
        return None;
    }
    Some(match color {
        "YELLOW" => StarColor::Yellow,
        "ORANGE" => StarColor::Orange,
        "RED" => StarColor::Red,
        "PURPLE" => StarColor::Purple,
        "BLUE" => StarColor::Blue,
        "GREEN" => StarColor::Green,
        _ => return None,
    })
}

impl MailProvider for Gmail {
    fn open_notification_channel(
        &self,
    ) -> ProviderFuture<'_, Option<Box<dyn hotkey_engine::notification::NotificationChannel>>> {
        match &self.notifications {
            Some(connector) => connector.open(self),
            None => Box::pin(async { Ok(None) }),
        }
    }

    fn request_metrics(&self) -> hotkey_engine::provider::RequestMetrics {
        let mut snapshot = self.metrics.snapshot();
        let waited = self.limits.budget.snapshot();
        let millis = |waited: Duration| u32::try_from(waited.as_millis()).unwrap_or(u32::MAX);
        snapshot.budget_wait_ms = millis(waited.waited);
        for lane in Lane::ALL {
            snapshot.lanes[lane.index()].budget_wait_ms =
                millis(waited.waited_by_lane[lane.index()]);
        }
        snapshot
    }
    fn record_backoff(&self, elapsed: Duration) {
        self.metrics.backoff(elapsed);
    }

    fn with_lane(&self, lane: Lane) -> Option<Arc<dyn MailProvider>> {
        Some(Arc::new(Self {
            lane,
            ..self.clone()
        }))
    }

    fn set_request_budget(&self, percent: u8) {
        self.limits.budget.set_share(percent);
    }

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

    fn supports_folder_management(&self) -> bool {
        true
    }

    fn create_folder<'a>(&'a self, name: &'a str) -> ProviderFuture<'a, RemoteMailbox> {
        Box::pin(self.create_remote_label(name))
    }

    fn rename_folder<'a>(&'a self, reference: &'a str, name: &'a str) -> ProviderFuture<'a, ()> {
        Box::pin(self.rename_remote_label(reference, name))
    }

    fn delete_folder<'a>(&'a self, reference: &'a str) -> ProviderFuture<'a, FolderDeletion> {
        Box::pin(async move {
            self.delete_remote_label(reference).await?;
            Ok(FolderDeletion::default())
        })
    }

    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        Box::pin(async move {
            let labels: Labels = self
                .get("/labels".into(), vec![], ProviderError::Failed)
                .await?;
            let mut mailboxes = Vec::with_capacity(labels.labels.len());
            for mut label in labels
                .labels
                .into_iter()
                .filter(|label| label.id != UNREAD_LABEL)
            {
                // labels.list omits color. Only user labels support it; detail reads
                // share the account budget and run one at a time, with cancellation
                // at every await. A failed detail read aborts this mailbox snapshot.
                if labels::is_user_label_id(&label.id) {
                    let detail: Label = self
                        .get(
                            labels::label_path(&label.id)?,
                            vec![],
                            ProviderError::Failed,
                        )
                        .await?;
                    if detail.id != label.id {
                        return Err(ProviderError::Failed);
                    }
                    label = detail;
                }
                mailboxes.push(RemoteMailbox {
                    role: role(&label.id),
                    kind: kind(&label.id),
                    color: label.color.and_then(|color| color.background_color),
                    reference: label.id,
                    name: label.name,
                });
            }
            Ok(mailboxes)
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
            self.list_history(page, limit).await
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
                // Only the first screen expands threads; Inbox headers use messages.list.
                next_page: None,
            }))
        })
    }

    fn mailbox_counts<'a>(
        &'a self,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<hotkey_engine::provider::RemoteMailboxCounts>> {
        Box::pin(async move {
            if reference.is_empty()
                || reference.len() > 128
                || !reference
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
            {
                return Err(ProviderError::Failed);
            }
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Counts {
                id: String,
                messages_total: u32,
                messages_unread: u32,
                threads_total: u32,
                threads_unread: u32,
            }
            let counts: Counts = self
                .get(
                    format!("/labels/{reference}"),
                    vec![],
                    ProviderError::MessageMissing,
                )
                .await?;
            if counts.id != reference {
                return Err(ProviderError::Failed);
            }
            Ok(Some(hotkey_engine::provider::RemoteMailboxCounts {
                messages: counts.messages_total,
                messages_unread: counts.messages_unread,
                conversations: Some(counts.threads_total),
                conversations_unread: Some(counts.threads_unread),
            }))
        })
    }

    fn inbox_list<'a>(
        &'a self,
        scope: &'a str,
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
                ("labelIds", "INBOX".into()),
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

    fn heads<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteHead>> {
        Box::pin(self.fetch_heads(scope, references))
    }

    fn full<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, RemoteFull> {
        Box::pin(self.fetch_full(scope, reference))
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

    fn attachment<'a>(
        &'a self,
        scope: &'a str,
        reference: &'a str,
        request: AttachmentRequest<'a>,
    ) -> ProviderFuture<'a, Vec<u8>> {
        Box::pin(self.fetch_attachment(scope, reference, request))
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

    #[test]
    fn gmail_bookkeeping_labels_get_neutral_kinds() {
        assert_eq!(
            kind("CATEGORY_SOCIAL"),
            MailboxKind::Category(Category::Social)
        );
        assert_eq!(
            kind("CATEGORY_PROMOTIONS"),
            MailboxKind::Category(Category::Promotions)
        );
        assert_eq!(kind("IMPORTANT"), MailboxKind::Important);
        assert_eq!(kind("CHAT"), MailboxKind::Chat);
        assert_eq!(kind("YELLOW_STAR"), MailboxKind::Star(StarColor::Yellow));
        assert_eq!(kind("RED_BANG"), MailboxKind::Star(StarColor::Red));
        assert_eq!(kind("GREEN_CHECK"), MailboxKind::Star(StarColor::Green));
        // The person's labels, folders without a kind and unknown shapes stay plain.
        assert_eq!(kind("Label_12"), MailboxKind::Label);
        assert_eq!(kind("INBOX"), MailboxKind::Label);
        assert_eq!(kind("YELLOW_DOG"), MailboxKind::Label);
        assert_eq!(kind("PINK_STAR"), MailboxKind::Label);
    }

    #[tokio::test]
    async fn lists_label_kinds_and_colors() {
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"labels":[{"id":"CATEGORY_SOCIAL","name":"CATEGORY_SOCIAL"},{"id":"Label_3","name":"Clients/Acme","type":"user"},{"id":"RED_STAR","name":"RED_STAR"}]}"#,
            ),
            (
                "200 OK",
                r##"{"id":"Label_3","name":"Clients/Acme","color":{"textColor":"#ffffff","backgroundColor":"#16a765"}}"##,
            ),
        ]);
        let labels = fake.gmail.mailboxes().await.expect("labels");
        assert_eq!(
            labels.iter().map(|label| label.kind).collect::<Vec<_>>(),
            [
                MailboxKind::Category(Category::Social),
                MailboxKind::Label,
                MailboxKind::Star(StarColor::Red)
            ]
        );
        assert_eq!(labels[1].color.as_deref(), Some("#16a765"));
        assert_eq!(labels[0].color, None);
        let requests = fake.finish();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].path, "/labels");
        assert_eq!(requests[1].path, "/labels/Label_3");
    }

    #[tokio::test]
    async fn failed_label_details_do_not_return_an_incomplete_snapshot() {
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"labels":[{"id":"Label_3","name":"Clients/Acme"}]}"#,
            ),
            ("404 Not Found", "{}"),
        ]);
        assert!(fake.gmail.mailboxes().await.is_err());
        assert_eq!(fake.finish()[1].path, "/labels/Label_3");
    }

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
        // History is listed in segments; the token says which one and keeps Gmail's own.
        assert_eq!(page.next_page.as_deref(), Some("0:next+page"));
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
        // The first history segment is the Inbox, without Spam and Trash.
        assert_eq!(requests[1].query_value("labelIds"), Some("INBOX"));
        assert_eq!(requests[1].query_value("includeSpamTrash"), Some("false"));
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
        const SECOND: &str = r#"{"id":"bb","threadId":"bc","internalDate":"90","labelIds":["INBOX"],"payload":{"headers":[{"name":"Subject","value":"Older"}]}}"#;
        const RAW_FIRST: &str = r#"{"id":"aa","threadId":"ab","internalDate":"100","labelIds":["INBOX","UNREAD"],"raw":"U3ViamVjdDogUmVjZW50DQpGcm9tOiBUZXN0IDx0ZXN0QGV4YW1wbGUudGVzdD4NCg0KUmVjZW50IGJvZHkNCg"}"#;
        const RAW_SECOND: &str = r#"{"id":"bb","raw":"U3ViamVjdDogT2xkZXINCkZyb206IFRlc3QgPHRlc3RAZXhhbXBsZS50ZXN0Pg0KDQpPbGRlciBib2R5DQo"}"#;
        // One pass is: labels and counts, then the cursor and the first conversation,
        // then one step of backfill. The counts request is answered with a failure,
        // which only means counts stay local.
        let fake = FakeGmail::start(vec![
            // Pass 1: the first conversation, then the Inbox's headers.
            ("200 OK", LABELS),
            ("503 Service Unavailable", "{}"),
            ("200 OK", r#"{"historyId":"10"}"#),
            ("200 OK", r#"{"threads":[{"id":"ab"}]}"#),
            ("200 OK", r#"{"id":"ab","messages":[{"id":"aa"}]}"#),
            ("200 OK", RAW_FIRST),
            ("200 OK", r#"{"messages":[{"id":"bb"}]}"#),
            ("200 OK", SECOND),
            // Pass 2: no changes, then the body of the newest header-only message.
            ("200 OK", LABELS),
            ("503 Service Unavailable", "{}"),
            ("200 OK", r#"{"historyId":"11"}"#),
            ("200 OK", RAW_SECOND),
            // Pass 3: a deletion, then all five segments of history.
            ("200 OK", LABELS),
            ("503 Service Unavailable", "{}"),
            (
                "200 OK",
                r#"{"history":[{"messagesDeleted":[{"message":{"id":"aa"}}]}],"historyId":"12"}"#,
            ),
            ("200 OK", r#"{"messages":[{"id":"bb"}]}"#),
            ("200 OK", "{}"),
            ("200 OK", r#"{"messages":[{"id":"bb"}]}"#),
            ("200 OK", "{}"),
            ("200 OK", "{}"),
        ]);
        let gmail = Arc::new(fake.gmail.clone());
        let directory =
            std::env::temp_dir().join(format!("hotkey-gmail-sync-test-{}", std::process::id()));
        let engine = Engine::new(directory.clone());
        let account = AccountId(1);
        // One download at a time keeps the scripted answers in request order.
        let settings = SyncSettings {
            recent_messages: 1,
            fetch_concurrency: 1,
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

        engine.synchronize_once(account, &gmail, settings).await?;
        let inbox = engine.inbox(account, PageRequest::newest(5)?).await?;
        assert_eq!(inbox.messages[0].subject, "Recent");
        assert!(inbox.messages[0].body_complete);
        assert_eq!(inbox.messages[1].subject, "Older");
        assert!(!inbox.messages[1].body_complete);
        assert!(updates.has_changed()?);

        engine.synchronize_once(account, &gmail, settings).await?;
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

        // History has five segments, so this pass takes six steps: five of listing
        // and one that finds nothing left.
        let history = SyncSettings {
            backfill_pages_per_pass: 6,
            ..settings
        };
        engine.synchronize_once(account, &gmail, history).await?;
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

    /// Reads are repeated when Gmail throttles them; a rate limit that persists ends
    /// as a temporary failure only after every attempt. The pauses between attempts
    /// pass instantly on the paused clock.
    #[tokio::test(start_paused = true)]
    async fn missing_messages_are_omitted_and_transport_errors_are_typed() {
        const RATE_LIMITED: (&str, &str) = (
            "403 Forbidden",
            r#"{"error":{"errors":[{"reason":"userRateLimitExceeded"}]}}"#,
        );
        let fake = FakeGmail::start(vec![
            ("404 Not Found", "{}"),
            ("401 Unauthorized", "{}"),
            ("503 Service Unavailable", "{}"),
            RATE_LIMITED,
            RATE_LIMITED,
            RATE_LIMITED,
            RATE_LIMITED,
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
        let throttled = gmail.request_metrics().throttled;
        // One 404, one 401, one 503, four attempts at the throttled read, one 403.
        assert_eq!(fake.finish().len(), 8);
        assert_eq!(token.invalidations(), 1);
        assert_eq!(throttled, 4);
    }
}

#[cfg(test)]
mod watch_tests {
    use crate::test_support::FakeGmail;
    #[tokio::test]
    async fn watch_posts_topic_and_does_not_import_the_returned_cursor() {
        let fake = FakeGmail::start(vec![(
            "200 OK",
            r#"{"historyId":"999","expiration":"4102444800000"}"#,
        )]);
        assert_eq!(
            fake.gmail.watch("projects/test/topics/mail").await,
            Ok(4102444800000)
        );
        let requests = fake.finish();
        assert_eq!(requests[0].path, "/watch");
        assert_eq!(requests[0].method, "POST");
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&requests[0].body).expect("watch body"),
            serde_json::json!({"topicName":"projects/test/topics/mail"})
        );
    }
}
