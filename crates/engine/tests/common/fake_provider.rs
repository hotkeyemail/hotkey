//! An in-memory, scriptable provider for synchronization tests. It behaves like
//! Gmail (one account-wide scope, labels) or like IMAP (one scope per folder,
//! each message in one folder), records every change with a version number for
//! cursors, can expire old cursors, and can fail the next request.
#![allow(
    dead_code,
    reason = "each test binary uses a different part of this helper"
)]

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use hotkey_engine::notification::NotificationChannel;
use hotkey_engine::provider::{
    ApplyResult, Changes, ChangesPage, FolderDeletion, FolderRelocation, ListedPage, MailProvider,
    PriorityPage, ProviderError, ProviderFuture, RemoteDelta, RemoteMailbox, RemoteOperation,
    RemoteState,
};
use hotkey_engine::{Capabilities, RemoteLocation, Role};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Gmail: one scope ("all"), labels INBOX, TRASH and Projects.
    Labels,
    /// IMAP: scopes INBOX, Archive and Trash, one folder per message.
    Folders,
}

pub const ALL_SCOPE: &str = "all";

#[derive(Clone)]
struct FakeMessage {
    reference: String,
    thread: Option<String>,
    /// Labels (Gmail) or the single folder (IMAP).
    mailboxes: Vec<String>,
    unread: bool,
    received_at: i64,
    subject: String,
}

#[derive(Default)]
struct State {
    messages: Vec<FakeMessage>,
    /// (version, scope, reference, removed)
    log: Vec<(u64, String, String, bool)>,
    version: u64,
    /// Cursors older than this report `CursorExpired`.
    oldest_valid_cursor: u64,
    fail_next: Option<ProviderError>,
    fail_next_folder_creation: Option<ProviderError>,
    requests: u32,
    priority_threads: Option<Vec<Vec<String>>>,
    history_page_size: Option<usize>,
    fail_history_page: Option<usize>,
    staged: bool,
    failed_raw: Option<(String, ProviderError)>,
    header_requests: Vec<String>,
    raw_requests: Vec<String>,
    raw_overrides: BTreeMap<String, Vec<u8>>,
    recent_cutoffs: Vec<i64>,
    expire_recent_page: bool,
    inbox_first: bool,
    fail_list_page: Option<usize>,
    inbox_pages: Vec<Option<String>>,
    mailbox_counts: Option<hotkey_engine::provider::RemoteMailboxCounts>,
    push_enabled: bool,
    reject_next_apply: bool,
    lose_next_reply: bool,
    applied: Vec<(String, Vec<RemoteDelta>)>,
    /// The scopes each applied operation addressed, in order.
    applied_scopes: Vec<Vec<String>>,
    /// Whether a rename changes the provider reference, as an IMAP folder does.
    rename_changes_reference: bool,
    sending_enabled: bool,
    files_sent_mail: bool,
    blocks_sent_fetches: bool,
    /// How the next sends behave, in order; then `SendBehavior::Accept`.
    send_script: std::collections::VecDeque<SendBehavior>,
    /// Message-IDs the fake has actually delivered, in order.
    delivered: Vec<String>,
    /// Raw messages handed to `send`, delivered or not.
    send_attempts: Vec<Vec<u8>>,
    /// Lookups that report "not found" even for delivered mail, like a provider
    /// whose search has not caught up yet.
    lagging_lookups: u32,
    lookups: u32,
    drafts_enabled: bool,
    remote_drafts: Vec<FakeDraft>,
    next_draft: u32,
    draft_saves: u32,
    deleted_drafts: Vec<String>,
    labels_enabled: bool,
    /// Labels created through `create_folder`, as (reference, name).
    custom_labels: Vec<(String, String)>,
    next_label: u32,
}

/// A draft stored on the fake provider. Its revision changes with every edit.
#[derive(Clone)]
struct FakeDraft {
    reference: String,
    revision: u32,
    raw: Vec<u8>,
    thread: Option<String>,
}

impl FakeDraft {
    fn remote(&self) -> hotkey_engine::provider::RemoteDraft {
        hotkey_engine::provider::RemoteDraft {
            reference: self.reference.clone(),
            revision: format!("rev{}", self.revision),
        }
    }
}

/// How one `send` call behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendBehavior {
    Accept,
    AcceptWithoutReference,
    Refuse,
    /// Not ready (no token): certainly not sent.
    NotSent,
    /// Delivers, then the reply is lost: the engine sees an unknown outcome.
    DeliverThenLoseReply,
    /// The connection fails before delivery: the engine sees an unknown outcome.
    FailBeforeDelivery,
}

pub struct FakeProvider {
    pub shape: Shape,
    state: Mutex<State>,
    block_requests: AtomicBool,
    /// A folder provider whose server has no Archive mailbox.
    omit_archive: AtomicBool,
    /// Notification channels `open_notification_channel` hands out, in order. With
    /// none left the provider has no channel.
    channels: Mutex<Vec<Box<dyn NotificationChannel>>>,
}

fn file_sent_copy(state: &mut State, reference: &str, raw: &[u8]) {
    state.messages.push(FakeMessage {
        reference: reference.to_owned(),
        thread: Some(format!("thread-{reference}")),
        mailboxes: vec!["SENT".to_owned()],
        unread: false,
        received_at: 1,
        subject: String::new(),
    });
    state
        .raw_overrides
        .insert(reference.to_owned(), raw.to_vec());
    state.version += 1;
    let version = state.version;
    state
        .log
        .push((version, ALL_SCOPE.to_owned(), reference.to_owned(), false));
}

/// The raw message the fake serves for `subject`.
pub fn raw_message(subject: &str, reference: &str) -> Vec<u8> {
    format!(
        "From: Fixture Sender <sender@example.test>\r\n\
         Subject: {subject}\r\n\
         Message-ID: <{reference}@example.test>\r\n\
         \r\n\
         Synthetic body for {subject}.\r\n"
    )
    .into_bytes()
}

impl FakeProvider {
    pub fn set_raw(&self, reference: &str, raw: Vec<u8>) {
        self.with_state(|state| {
            state.raw_overrides.insert(reference.to_owned(), raw);
        });
    }
    pub fn join_thread(&self, reference: &str, thread: &str) {
        self.with_state(|state| {
            if let Some(message) = state
                .messages
                .iter_mut()
                .find(|message| message.reference == reference)
            {
                message.thread = Some(thread.to_owned());
            }
        });
    }
    pub fn enable_inbox_first(&self) {
        self.with_state(|state| state.inbox_first = true);
    }
    pub fn fail_listing_once(&self, page: usize) {
        self.with_state(|state| state.fail_list_page = Some(page));
    }
    pub fn inbox_pages(&self) -> Vec<Option<String>> {
        self.with_state(|state| state.inbox_pages.clone())
    }
    pub fn report_counts(&self, conversations: u32, unread: u32) {
        self.with_state(|state| {
            state.mailbox_counts = Some(hotkey_engine::provider::RemoteMailboxCounts {
                messages: conversations,
                messages_unread: unread,
                conversations: Some(conversations),
                conversations_unread: Some(unread),
            })
        });
    }

    pub fn new(shape: Shape) -> Self {
        Self {
            shape,
            state: Mutex::new(State::default()),
            block_requests: AtomicBool::new(false),
            omit_archive: AtomicBool::new(false),
            channels: Mutex::new(Vec::new()),
        }
    }

    /// Queues a channel for the next `open_notification_channel` call.
    pub fn offer_channel(&self, channel: Box<dyn NotificationChannel>) {
        self.channels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(0, channel);
    }

    fn with_state<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        change(&mut state)
    }

    /// The scope a message in `mailboxes` belongs to.
    fn scope_of(&self, mailboxes: &[String]) -> String {
        match self.shape {
            Shape::Labels => ALL_SCOPE.to_owned(),
            Shape::Folders => mailboxes.first().cloned().unwrap_or_default(),
        }
    }

    /// The Inbox's reference in this shape.
    pub fn inbox(&self) -> &'static str {
        "INBOX"
    }

    /// Delivers a new unread message to the Inbox.
    pub fn deliver(&self, reference: &str, subject: &str, received_at: i64) {
        self.deliver_to(reference, subject, received_at, &[self.inbox()]);
    }

    /// Delivers synthetic mail with explicit provider memberships.
    pub fn deliver_to(&self, reference: &str, subject: &str, received_at: i64, mailboxes: &[&str]) {
        let message = FakeMessage {
            reference: reference.to_owned(),
            thread: (self.shape == Shape::Labels).then(|| format!("thread-{reference}")),
            mailboxes: mailboxes
                .iter()
                .map(|mailbox| (*mailbox).to_owned())
                .collect(),
            unread: true,
            received_at,
            subject: subject.to_owned(),
        };
        let scope = self.scope_of(&message.mailboxes);
        self.with_state(|state| {
            state.messages.push(message);
            state.version += 1;
            let version = state.version;
            state
                .log
                .push((version, scope, reference.to_owned(), false));
        });
    }

    /// Marks a message read elsewhere, as another client would.
    pub fn mark_read(&self, reference: &str) {
        let scope = self.scope_for(reference);
        self.with_state(|state| {
            for message in &mut state.messages {
                if message.reference == reference {
                    message.unread = false;
                }
            }
            state.version += 1;
            let version = state.version;
            state
                .log
                .push((version, scope, reference.to_owned(), false));
        });
    }

    /// Deletes a message elsewhere.
    pub fn delete(&self, reference: &str) {
        let scope = self.scope_for(reference);
        self.with_state(|state| {
            state
                .messages
                .retain(|message| message.reference != reference);
            state.version += 1;
            let version = state.version;
            state.log.push((version, scope, reference.to_owned(), true));
        });
    }

    fn scope_for(&self, reference: &str) -> String {
        let mailboxes = self.with_state(|state| {
            state
                .messages
                .iter()
                .find(|message| message.reference == reference)
                .map(|message| message.mailboxes.clone())
                .unwrap_or_default()
        });
        self.scope_of(&mailboxes)
    }

    /// Makes every cursor handed out so far expired.
    pub fn expire_cursors(&self) {
        self.with_state(|state| state.oldest_valid_cursor = state.version + 1);
    }

    pub fn enable_sending(&self) {
        self.with_state(|state| state.sending_enabled = true);
    }

    pub fn block_sent_fetches(&self) {
        self.with_state(|state| state.blocks_sent_fetches = true);
    }

    pub fn file_sent_mail(&self) {
        self.with_state(|state| state.files_sent_mail = true);
    }

    /// Queues how the next `send` calls behave.
    pub fn script_sends(&self, behaviors: &[SendBehavior]) {
        self.with_state(|state| state.send_script.extend(behaviors.iter().copied()));
    }

    /// The next `lookups` sent-mail searches miss even delivered mail.
    pub fn lag_sent_lookups(&self, lookups: u32) {
        self.with_state(|state| state.lagging_lookups = lookups);
    }

    /// Message-IDs actually delivered, in order.
    pub fn delivered(&self) -> Vec<String> {
        self.with_state(|state| state.delivered.clone())
    }

    /// Raw messages handed to `send`, delivered or not.
    pub fn send_attempts(&self) -> Vec<Vec<u8>> {
        self.with_state(|state| state.send_attempts.clone())
    }

    pub fn enable_drafts(&self) {
        self.with_state(|state| state.drafts_enabled = true);
    }

    /// A draft created in another client. Returns its reference.
    pub fn put_remote_draft(&self, raw: &[u8]) -> String {
        self.with_state(|state| {
            state.next_draft += 1;
            let reference = format!("d{}", state.next_draft);
            state.remote_drafts.push(FakeDraft {
                reference: reference.clone(),
                revision: 1,
                raw: raw.to_vec(),
                thread: None,
            });
            reference
        })
    }

    /// An edit made to a draft in another client.
    pub fn edit_remote_draft(&self, reference: &str, raw: &[u8]) {
        self.with_state(|state| {
            for draft in &mut state.remote_drafts {
                if draft.reference == reference {
                    draft.raw = raw.to_vec();
                    draft.revision += 1;
                }
            }
        });
    }

    /// A draft deleted (or sent) in another client.
    pub fn remove_remote_draft(&self, reference: &str) {
        self.with_state(|state| {
            state
                .remote_drafts
                .retain(|draft| draft.reference != reference)
        });
    }

    /// The drafts the provider holds now, as (reference, raw).
    pub fn remote_drafts(&self) -> Vec<(String, Vec<u8>)> {
        self.with_state(|state| {
            state
                .remote_drafts
                .iter()
                .map(|draft| (draft.reference.clone(), draft.raw.clone()))
                .collect()
        })
    }

    /// How many times a draft was stored (created or replaced).
    pub fn draft_saves(&self) -> u32 {
        self.with_state(|state| state.draft_saves)
    }

    pub fn deleted_drafts(&self) -> Vec<String> {
        self.with_state(|state| state.deleted_drafts.clone())
    }

    pub fn lookup_count(&self) -> u32 {
        self.with_state(|state| state.lookups)
    }

    pub fn enable_folder_management(&self) {
        self.with_state(|state| state.labels_enabled = true);
    }

    /// The labels created or renamed through the contract, as (reference, name).
    pub fn custom_labels(&self) -> Vec<(String, String)> {
        self.with_state(|state| state.custom_labels.clone())
    }

    pub fn enable_push(&self) {
        self.with_state(|state| state.push_enabled = true);
    }

    pub fn reject_next_apply(&self) {
        self.with_state(|state| state.reject_next_apply = true);
    }

    pub fn lose_next_apply_reply(&self) {
        self.with_state(|state| state.lose_next_reply = true);
    }

    pub fn applied(&self) -> Vec<(String, Vec<RemoteDelta>)> {
        self.with_state(|state| state.applied.clone())
    }

    pub fn applied_scopes(&self) -> Vec<Vec<String>> {
        self.with_state(|state| state.applied_scopes.clone())
    }

    /// Makes a rename change the provider reference, as an IMAP folder rename does.
    pub fn change_references_on_rename(&self) {
        self.with_state(|state| state.rename_changes_reference = true);
    }

    pub fn fail_next_request(&self, error: ProviderError) {
        self.with_state(|state| state.fail_next = Some(error));
    }

    pub fn fail_next_folder_creation(&self, error: ProviderError) {
        self.with_state(|state| state.fail_next_folder_creation = Some(error));
    }

    pub fn expire_next_recent_page(&self) {
        self.with_state(|state| state.expire_recent_page = true);
    }

    pub fn enable_staged_fetch(&self) {
        self.with_state(|state| state.staged = true);
    }

    pub fn fail_raw_once(&self, reference: &str) {
        self.fail_raw_with(reference, ProviderError::Temporary);
    }

    pub fn fail_raw_with(&self, reference: &str, error: ProviderError) {
        self.with_state(|state| state.failed_raw = Some((reference.to_owned(), error)));
    }

    pub fn fetched_parts(&self) -> (Vec<String>, Vec<String>, Vec<i64>) {
        self.with_state(|state| {
            (
                state.header_requests.clone(),
                state.raw_requests.clone(),
                state.recent_cutoffs.clone(),
            )
        })
    }

    pub fn paginate_changes_and_fail_once(&self, page_size: usize, failed_page: usize) {
        self.with_state(|state| {
            state.history_page_size = Some(page_size);
            state.fail_history_page = Some(failed_page);
        });
    }

    pub fn set_priority_threads(&self, threads: Vec<Vec<String>>) {
        self.with_state(|state| state.priority_threads = Some(threads));
    }

    /// Makes a folder provider list no Archive mailbox, like a server that has none yet.
    pub fn omit_archive(&self) {
        self.omit_archive.store(true, Ordering::SeqCst);
    }

    pub fn block_requests(&self) {
        self.block_requests.store(true, Ordering::SeqCst);
    }

    pub fn request_count(&self) -> u32 {
        self.with_state(|state| state.requests)
    }

    /// Counts the request and returns the scripted failure, if any.
    fn begin_request(&self) -> Result<(), ProviderError> {
        self.with_state(|state| {
            state.requests += 1;
            state.fail_next.take().map_or(Ok(()), Err)
        })
    }

    fn messages_in(&self, scope: &str) -> Vec<FakeMessage> {
        let mut messages: Vec<FakeMessage> = self.with_state(|state| {
            state
                .messages
                .iter()
                .filter(|message| self.scope_of(&message.mailboxes) == scope)
                .cloned()
                .collect()
        });
        messages.sort_by_key(|message| std::cmp::Reverse(message.received_at));
        messages
    }
}

impl MailProvider for FakeProvider {
    fn open_notification_channel(
        &self,
    ) -> ProviderFuture<'_, Option<Box<dyn NotificationChannel>>> {
        let channel = self
            .channels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .pop();
        Box::pin(async move { Ok(channel) })
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            read_inbox: true,
            organize: true,
            multi_membership: self.shape == Shape::Labels,
        }
    }

    fn supports_sending(&self) -> bool {
        self.with_state(|state| state.sending_enabled)
    }

    fn supports_folder_management(&self) -> bool {
        self.with_state(|state| state.labels_enabled)
    }

    fn create_folder<'a>(&'a self, name: &'a str) -> ProviderFuture<'a, RemoteMailbox> {
        Box::pin(async move {
            self.begin_request()?;
            self.with_state(|state| {
                if let Some(error) = state.fail_next_folder_creation.take() {
                    return Err(error);
                }
                let taken = name.eq_ignore_ascii_case("Projects")
                    || state
                        .custom_labels
                        .iter()
                        .any(|(_, existing)| existing.eq_ignore_ascii_case(name));
                if taken {
                    return Err(ProviderError::Failed);
                }
                state.next_label += 1;
                let reference = format!("Label_{}", state.next_label);
                state
                    .custom_labels
                    .push((reference.clone(), name.to_owned()));
                Ok(RemoteMailbox {
                    reference,
                    name: name.to_owned(),
                    role: None,
                    ..RemoteMailbox::default()
                })
            })
        })
    }

    fn rename_folder<'a>(
        &'a self,
        reference: &'a str,
        name: &'a str,
    ) -> ProviderFuture<'a, RemoteMailbox> {
        Box::pin(async move {
            self.begin_request()?;
            self.with_state(|state| {
                let index = state
                    .custom_labels
                    .iter()
                    .position(|(existing, _)| existing == reference)
                    .ok_or(ProviderError::Failed)?;
                if state.custom_labels[index].1 == name {
                    return Ok(RemoteMailbox {
                        reference: reference.to_owned(),
                        name: name.to_owned(),
                        role: None,
                        ..RemoteMailbox::default()
                    });
                }
                let updated = if state.rename_changes_reference {
                    format!("{reference}:{name}")
                } else {
                    reference.to_owned()
                };
                state.custom_labels[index].0 = updated.clone();
                state.custom_labels[index].1 = name.to_owned();
                if updated != reference {
                    for message in &mut state.messages {
                        for mailbox in &mut message.mailboxes {
                            if mailbox == reference {
                                *mailbox = updated.clone();
                            }
                        }
                    }
                }
                Ok(RemoteMailbox {
                    reference: updated,
                    name: name.to_owned(),
                    role: None,
                    ..RemoteMailbox::default()
                })
            })
        })
    }

    fn delete_folder<'a>(&'a self, reference: &'a str) -> ProviderFuture<'a, FolderDeletion> {
        Box::pin(async move {
            self.begin_request()?;
            self.with_state(|state| {
                state
                    .custom_labels
                    .retain(|(existing, _)| existing != reference);
                let mut relocated = Vec::new();
                for message in &mut state.messages {
                    if message.mailboxes.iter().any(|label| label == reference) {
                        let old_scope = self.scope_of(&message.mailboxes);
                        message.mailboxes.retain(|label| label != reference);
                        // A folder provider moves mail to Archive; a label provider removes
                        // only the label. Both changes must be visible to saved cursors.
                        if self.shape == Shape::Folders {
                            message.mailboxes.push("Archive".to_owned());
                        }
                        let new_scope = self.scope_of(&message.mailboxes);
                        if self.shape == Shape::Folders {
                            relocated.push(FolderRelocation {
                                previous: RemoteLocation {
                                    scope: old_scope.clone(),
                                    reference: message.reference.clone(),
                                },
                                locations: vec![RemoteLocation {
                                    scope: new_scope.clone(),
                                    reference: message.reference.clone(),
                                }],
                            });
                        }
                        state.version += 1;
                        let version = state.version;
                        if old_scope != new_scope {
                            state
                                .log
                                .push((version, old_scope, message.reference.clone(), true));
                        }
                        state
                            .log
                            .push((version, new_scope, message.reference.clone(), false));
                    }
                }
                Ok(FolderDeletion { relocated })
            })
        })
    }

    fn send<'a>(
        &'a self,
        message: hotkey_engine::provider::Outgoing<'a>,
    ) -> ProviderFuture<'a, hotkey_engine::provider::SendOutcome> {
        use hotkey_engine::provider::SendOutcome;
        Box::pin(async move {
            self.begin_request()?;
            let message_id = hotkey_engine::mime::parse(message.raw)
                .message_id
                .ok_or(ProviderError::Failed)?;
            self.with_state(|state| {
                state.send_attempts.push(message.raw.to_vec());
                let behavior = state
                    .send_script
                    .pop_front()
                    .unwrap_or(SendBehavior::Accept);
                let reference = format!("sent-{message_id}");
                if state.files_sent_mail
                    && matches!(
                        behavior,
                        SendBehavior::Accept
                            | SendBehavior::AcceptWithoutReference
                            | SendBehavior::DeliverThenLoseReply
                    )
                {
                    file_sent_copy(state, &reference, message.raw);
                }
                match behavior {
                    SendBehavior::Accept => {
                        state.delivered.push(message_id.clone());
                        Ok(SendOutcome::Accepted {
                            location: Some(RemoteLocation {
                                scope: ALL_SCOPE.into(),
                                reference,
                            }),
                        })
                    }
                    SendBehavior::AcceptWithoutReference => {
                        state.delivered.push(message_id);
                        Ok(SendOutcome::Accepted { location: None })
                    }
                    SendBehavior::Refuse => Ok(SendOutcome::Refused),
                    SendBehavior::NotSent => Ok(SendOutcome::NotSent),
                    SendBehavior::DeliverThenLoseReply => {
                        state.delivered.push(message_id);
                        Err(ProviderError::Temporary)
                    }
                    SendBehavior::FailBeforeDelivery => Err(ProviderError::Temporary),
                }
            })
        })
    }

    fn find_sent<'a>(&'a self, rfc_message_id: &'a str) -> ProviderFuture<'a, bool> {
        Box::pin(async move {
            self.begin_request()?;
            Ok(self.with_state(|state| {
                state.lookups += 1;
                if state.lagging_lookups > 0 {
                    state.lagging_lookups -= 1;
                    return false;
                }
                state.delivered.iter().any(|id| id == rfc_message_id)
            }))
        })
    }

    fn supports_drafts(&self) -> bool {
        self.with_state(|state| state.drafts_enabled)
    }

    fn save_draft<'a>(
        &'a self,
        draft: hotkey_engine::provider::DraftSave<'a>,
    ) -> ProviderFuture<'a, hotkey_engine::provider::DraftSaveOutcome> {
        use hotkey_engine::provider::DraftSaveOutcome;
        Box::pin(async move {
            self.begin_request()?;
            Ok(self.with_state(|state| {
                if let Some(reference) = draft.replaces {
                    let Some(stored) = state
                        .remote_drafts
                        .iter_mut()
                        .find(|stored| stored.reference == reference)
                    else {
                        return DraftSaveOutcome::Gone;
                    };
                    stored.raw = draft.raw.to_vec();
                    stored.revision += 1;
                    let saved = stored.remote();
                    state.draft_saves += 1;
                    return DraftSaveOutcome::Saved(saved);
                }
                state.next_draft += 1;
                let stored = FakeDraft {
                    reference: format!("d{}", state.next_draft),
                    revision: 1,
                    raw: draft.raw.to_vec(),
                    thread: draft.thread.map(str::to_owned),
                };
                let saved = stored.remote();
                state.remote_drafts.push(stored);
                state.draft_saves += 1;
                DraftSaveOutcome::Saved(saved)
            }))
        })
    }

    fn delete_draft<'a>(&'a self, reference: &'a str) -> ProviderFuture<'a, ()> {
        Box::pin(async move {
            self.begin_request()?;
            self.with_state(|state| {
                state
                    .remote_drafts
                    .retain(|draft| draft.reference != reference);
                state.deleted_drafts.push(reference.to_owned());
            });
            Ok(())
        })
    }

    fn list_drafts(&self) -> ProviderFuture<'_, Vec<hotkey_engine::provider::RemoteDraft>> {
        Box::pin(async move {
            self.begin_request()?;
            Ok(
                self.with_state(|state| {
                    state.remote_drafts.iter().map(FakeDraft::remote).collect()
                }),
            )
        })
    }

    fn read_draft<'a>(
        &'a self,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<hotkey_engine::provider::RemoteDraftContent>> {
        Box::pin(async move {
            self.begin_request()?;
            Ok(self.with_state(|state| {
                state
                    .remote_drafts
                    .iter()
                    .find(|draft| draft.reference == reference)
                    .map(|draft| hotkey_engine::provider::RemoteDraftContent {
                        draft: draft.remote(),
                        raw: draft.raw.clone(),
                        thread: draft.thread.clone(),
                    })
            }))
        })
    }

    fn supports_organizing_push(&self) -> bool {
        self.with_state(|state| state.push_enabled)
    }

    fn apply<'a>(&'a self, operation: &'a RemoteOperation) -> ProviderFuture<'a, ApplyResult> {
        Box::pin(async move {
            self.begin_request()?;
            let location = operation.locations.first().ok_or(ProviderError::Failed)?;
            self.with_state(|state| {
                let reference = &location.reference;
                state
                    .applied
                    .push((reference.clone(), operation.deltas.clone()));
                state.applied_scopes.push(
                    operation
                        .locations
                        .iter()
                        .map(|location| location.scope.clone())
                        .collect(),
                );
                if std::mem::take(&mut state.reject_next_apply) {
                    return Ok(ApplyResult::Rejected);
                }
                let Some(message) = state
                    .messages
                    .iter_mut()
                    .find(|m| m.reference == *reference)
                else {
                    return Ok(ApplyResult::Obsolete);
                };
                let old_scope = self.scope_of(&message.mailboxes);
                for delta in &operation.deltas {
                    match delta {
                        RemoteDelta::AddMailbox(mailbox) => {
                            if !message.mailboxes.contains(mailbox) {
                                message.mailboxes.push(mailbox.clone());
                            }
                        }
                        RemoteDelta::RemoveMailbox(mailbox) => {
                            message.mailboxes.retain(|value| value != mailbox)
                        }
                        RemoteDelta::SetUnread(unread) => message.unread = *unread,
                    }
                }
                let new_scope = self.scope_of(&message.mailboxes);
                state.version += 1;
                let version = state.version;
                if old_scope != new_scope {
                    state
                        .log
                        .push((version, old_scope, reference.clone(), true));
                }
                state
                    .log
                    .push((version, new_scope.clone(), reference.clone(), false));
                if std::mem::take(&mut state.lose_next_reply) {
                    return Err(ProviderError::Temporary);
                }
                if new_scope == location.scope {
                    Ok(ApplyResult::Applied)
                } else {
                    Ok(ApplyResult::Relocated(vec![RemoteLocation {
                        scope: new_scope,
                        reference: reference.clone(),
                    }]))
                }
            })
        })
    }

    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        Box::pin(async move {
            self.begin_request()?;
            if self.block_requests.load(Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            let mailbox = |reference: &str, role| RemoteMailbox {
                reference: reference.to_owned(),
                name: reference.to_owned(),
                role,
                ..RemoteMailbox::default()
            };
            Ok(match self.shape {
                Shape::Labels => {
                    let mut mailboxes = vec![
                        mailbox("INBOX", Some(Role::Inbox)),
                        mailbox("TRASH", Some(Role::Trash)),
                        mailbox("SPAM", Some(Role::Spam)),
                        mailbox("STARRED", Some(Role::Starred)),
                        mailbox("Projects", None),
                    ];
                    if self.with_state(|state| state.files_sent_mail) {
                        mailboxes.push(mailbox("SENT", Some(Role::Sent)));
                    }
                    let custom = self.with_state(|state| state.custom_labels.clone());
                    for (reference, name) in custom {
                        mailboxes.push(RemoteMailbox {
                            reference,
                            name,
                            role: None,
                            ..RemoteMailbox::default()
                        });
                    }
                    mailboxes
                }
                Shape::Folders => {
                    let mut mailboxes = vec![
                        mailbox("INBOX", Some(Role::Inbox)),
                        mailbox("Archive", Some(Role::Archive)),
                        mailbox("Trash", Some(Role::Trash)),
                    ];
                    if self.omit_archive.load(Ordering::SeqCst) {
                        mailboxes.retain(|candidate| candidate.reference != "Archive");
                    }
                    let custom = self.with_state(|state| state.custom_labels.clone());
                    mailboxes.extend(custom.into_iter().map(|(reference, name)| RemoteMailbox {
                        reference,
                        name,
                        role: None,
                        ..RemoteMailbox::default()
                    }));
                    mailboxes
                }
            })
        })
    }

    fn scopes(&self) -> ProviderFuture<'_, Vec<String>> {
        Box::pin(async move {
            self.begin_request()?;
            Ok(match self.shape {
                Shape::Labels => vec![ALL_SCOPE.to_owned()],
                Shape::Folders => {
                    let mut scopes =
                        vec!["INBOX".to_owned(), "Archive".to_owned(), "Trash".to_owned()];
                    if self.omit_archive.load(Ordering::SeqCst) {
                        scopes.retain(|scope| scope != "Archive");
                    }
                    scopes.extend(self.with_state(|state| {
                        state
                            .custom_labels
                            .iter()
                            .map(|(reference, _)| reference.clone())
                            .collect::<Vec<_>>()
                    }));
                    scopes
                }
            })
        })
    }

    fn current_cursor<'a>(&'a self, _scope: &'a str) -> ProviderFuture<'a, String> {
        Box::pin(async move {
            self.begin_request()?;
            Ok(self.with_state(|state| state.version.to_string()))
        })
    }

    fn changes_since<'a>(&'a self, scope: &'a str, cursor: &'a str) -> ProviderFuture<'a, Changes> {
        Box::pin(async move {
            self.begin_request()?;
            let since: u64 = cursor.parse().map_err(|_| ProviderError::Failed)?;
            self.with_state(|state| {
                if since < state.oldest_valid_cursor.saturating_sub(1) {
                    return Err(ProviderError::CursorExpired);
                }
                let mut latest: BTreeMap<String, bool> = BTreeMap::new();
                for (version, entry_scope, reference, removed) in &state.log {
                    if *version > since && entry_scope == scope {
                        latest.insert(reference.clone(), *removed);
                    }
                }
                let mut changes = Changes {
                    cursor: state.version.to_string(),
                    ..Changes::default()
                };
                for (reference, removed) in latest {
                    if removed {
                        changes.removed.push(reference);
                    } else {
                        changes.changed.push(reference);
                    }
                }
                Ok(changes)
            })
        })
    }

    fn changes_page<'a>(
        &'a self,
        scope: &'a str,
        cursor: &'a str,
        page: Option<&'a str>,
    ) -> ProviderFuture<'a, ChangesPage> {
        Box::pin(async move {
            let index = page
                .map_or(Ok(0), str::parse::<usize>)
                .map_err(|_| ProviderError::Failed)?;
            let page_size = self.with_state(|state| {
                if state.fail_history_page == Some(index) {
                    state.fail_history_page = None;
                    return Err(ProviderError::Temporary);
                }
                Ok(state.history_page_size)
            })?;
            let mut changes = self.changes_since(scope, cursor).await?;
            let Some(page_size) = page_size else {
                return Ok(ChangesPage {
                    changes,
                    next_page: None,
                });
            };
            if !changes.removed.is_empty() {
                return Err(ProviderError::Failed);
            }
            let end = index.saturating_add(page_size).min(changes.changed.len());
            let references = changes
                .changed
                .get(index..end)
                .ok_or(ProviderError::Failed)?
                .to_vec();
            let next_page = (end < changes.changed.len()).then(|| end.to_string());
            changes.changed = references;
            Ok(ChangesPage { changes, next_page })
        })
    }

    fn mailbox_counts<'a>(
        &'a self,
        _reference: &'a str,
    ) -> ProviderFuture<'a, Option<hotkey_engine::provider::RemoteMailboxCounts>> {
        Box::pin(async move { Ok(self.with_state(|state| state.mailbox_counts)) })
    }
    fn inbox_list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, Option<ListedPage>> {
        Box::pin(async move {
            if !self.with_state(|state| state.inbox_first) {
                return Ok(None);
            }
            self.with_state(|state| state.inbox_pages.push(page.map(str::to_owned)));
            self.list(scope, page, limit).await.map(Some)
        })
    }
    fn list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, ListedPage> {
        Box::pin(async move {
            self.begin_request()?;
            let start: usize = page
                .map_or(Ok(0), str::parse)
                .map_err(|_| ProviderError::Failed)?;
            if self.with_state(|state| {
                if state.fail_list_page == Some(start) {
                    state.fail_list_page = None;
                    true
                } else {
                    false
                }
            }) {
                return Err(ProviderError::Temporary);
            }
            let limit = usize::try_from(limit).map_err(|_| ProviderError::Failed)?;
            let messages = self.messages_in(scope);
            let end = (start + limit).min(messages.len());
            let references = messages
                .get(start..end)
                .unwrap_or_default()
                .iter()
                .map(|message| message.reference.clone())
                .collect();
            let next_page = (end < messages.len()).then(|| end.to_string());
            Ok(ListedPage {
                references,
                next_page,
            })
        })
    }

    fn priority_list<'a>(
        &'a self,
        _scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, Option<PriorityPage>> {
        Box::pin(async move {
            let start = page
                .map_or(Ok(0), str::parse::<usize>)
                .map_err(|_| ProviderError::Failed)?;
            let limit = usize::try_from(limit).map_err(|_| ProviderError::Failed)?;
            self.with_state(|state| {
                let Some(threads) = &state.priority_threads else {
                    return Ok(None);
                };
                let end = start.saturating_add(limit).min(threads.len());
                let selected = threads.get(start..end).ok_or(ProviderError::Failed)?;
                Ok(Some(PriorityPage {
                    references: selected.iter().flatten().cloned().collect(),
                    conversations: u32::try_from(selected.len())
                        .map_err(|_| ProviderError::Failed)?,
                    next_page: (end < threads.len()).then(|| end.to_string()),
                }))
            })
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
            if !self.with_state(|state| state.staged) {
                return Ok(None);
            }
            self.begin_request()?;
            let expired = self.with_state(|state| {
                state.recent_cutoffs.push(since);
                page.is_some() && std::mem::take(&mut state.expire_recent_page)
            });
            if expired {
                return Err(ProviderError::PageExpired);
            }
            let start = page
                .map_or(Ok(0), str::parse::<usize>)
                .map_err(|_| ProviderError::Failed)?;
            let limit = usize::try_from(limit).map_err(|_| ProviderError::Failed)?;
            let messages: Vec<_> = self
                .messages_in(scope)
                .into_iter()
                .filter(|message| message.received_at >= since)
                .collect();
            let end = start.saturating_add(limit).min(messages.len());
            let selected = messages.get(start..end).ok_or(ProviderError::Failed)?;
            Ok(Some(ListedPage {
                references: selected
                    .iter()
                    .map(|message| message.reference.clone())
                    .collect(),
                next_page: (end < messages.len()).then(|| end.to_string()),
            }))
        })
    }

    fn headers<'a>(
        &'a self,
        scope: &'a str,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            if !self.with_state(|state| state.staged) {
                return Ok(None);
            }
            self.begin_request()?;
            self.with_state(|state| state.header_requests.push(reference.to_owned()));
            let message = self
                .messages_in(scope)
                .into_iter()
                .find(|message| message.reference == reference)
                .ok_or(ProviderError::Temporary)?;
            let mut raw = raw_message(&message.subject, reference);
            if let Some(end) = raw.windows(4).position(|part| part == b"\r\n\r\n") {
                raw.truncate(end + 4);
            }
            Ok(Some(raw))
        })
    }

    fn states<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteState>> {
        Box::pin(async move {
            self.begin_request()?;
            Ok(self
                .messages_in(scope)
                .into_iter()
                .filter(|message| references.contains(&message.reference))
                .map(|message| RemoteState {
                    reference: message.reference,
                    thread: message.thread,
                    mailboxes: message.mailboxes,
                    unread: message.unread,
                    received_at: message.received_at,
                })
                .collect())
        })
    }

    fn raw<'a>(&'a self, _scope: &'a str, reference: &'a str) -> ProviderFuture<'a, Vec<u8>> {
        Box::pin(async move {
            self.begin_request()?;
            let blocked = self.with_state(|state| {
                state.raw_requests.push(reference.to_owned());
                state.blocks_sent_fetches && reference.starts_with("sent-")
            });
            if blocked {
                std::future::pending::<()>().await;
            }
            self.with_state(|state| {
                if let Some((target, error)) = &state.failed_raw
                    && target == reference
                {
                    let error = *error;
                    state.failed_raw = None;
                    return Err(error);
                }
                if let Some(raw) = state.raw_overrides.get(reference) {
                    return Ok(raw.clone());
                }
                state
                    .messages
                    .iter()
                    .find(|message| message.reference == reference)
                    .map(|message| raw_message(&message.subject, &message.reference))
                    .ok_or(ProviderError::Failed)
            })
        })
    }
}
