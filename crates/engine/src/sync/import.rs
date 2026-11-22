//! Bringing provider messages into local storage: refreshing messages already
//! stored, importing new ones and completing bodies.
//!
//! Downloads run several at a time, because one request at a time is slow however
//! generous the request budget is. Everything that touches storage still happens one
//! message at a time on the calling task, in its own transaction, so writer
//! contention, crash safety and the order of writes are what they were. A fetch that
//! is cancelled (the worker was told to do something more urgent) leaves nothing
//! half done: a replay skips what was stored.
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use super::SyncFailure;
use crate::provider::{MailProvider, ProviderError, RemoteState};
use crate::raw_mime::RawCopy;
use crate::store::{AccountStore, Download};
use crate::{MailboxId, NewMessage, RemoteLocation, mime, organize::MembershipModel};

/// How much of each message to download first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fetch {
    /// Headers and a preview now, the body later.
    Headers,
    /// The whole message at once.
    Full,
}

/// Downloads and stores messages of one scope through one lane.
pub(super) struct Importer<'a> {
    pub(super) store: &'a AccountStore,
    /// The provider handle of the lane this work belongs to.
    pub(super) provider: &'a Arc<dyn MailProvider>,
    pub(super) scope: &'a str,
    /// How many downloads run at once.
    pub(super) concurrency: usize,
}

/// A message fetched and parsed, ready to store.
struct Downloaded {
    state: RemoteState,
    parsed: mime::ParsedMessage,
    /// What is kept of the raw message: nothing for a download of headers only.
    raw: RawCopy,
    snippet: Option<String>,
    body_complete: bool,
}

/// A message read from its raw bytes, and the copy of those bytes to keep.
struct Parsed {
    message: mime::ParsedMessage,
    raw: RawCopy,
}

impl Importer<'_> {
    /// Updates the mailboxes and read state of the stored messages among
    /// `references`. Unknown ones are left to [`Importer::import`].
    pub(super) async fn refresh(&self, references: &[String]) -> Result<(), SyncFailure> {
        let known: Vec<String> = self
            .store
            .known_references(self.scope, references)
            .await?
            .into_iter()
            .collect();
        self.refresh_known(known).await
    }

    /// Imports the messages among `references` that are not stored yet.
    pub(super) async fn import(
        &self,
        references: &[String],
        fetch: Fetch,
    ) -> Result<(), SyncFailure> {
        let known = self.store.known_references(self.scope, references).await?;
        let unknown = references
            .iter()
            .filter(|reference| !known.contains(*reference))
            .cloned()
            .collect();
        self.download(unknown, fetch, &BTreeSet::new(), false).await
    }

    /// Only incremental change pages may produce desktop alert candidates.
    pub(super) async fn import_incoming(&self, references: &[String]) -> Result<(), SyncFailure> {
        let known = self.store.known_references(self.scope, references).await?;
        let unknown = references
            .iter()
            .filter(|reference| !known.contains(*reference))
            .cloned()
            .collect();
        self.download(unknown, Fetch::Full, &BTreeSet::new(), true)
            .await
    }

    /// Imports one page of history: what is new is downloaded whole, a message
    /// stored with headers only gets its body, and what is complete is left alone
    /// unless `refresh_known` says history is downloading again after an expired
    /// cursor, when its mailboxes and read state may have drifted.
    pub(super) async fn import_history(
        &self,
        references: &[String],
        refresh_known: bool,
    ) -> Result<(), SyncFailure> {
        let stored = self.store.stored_bodies(self.scope, references).await?;
        let mut wanted = Vec::new();
        let mut upgrade = BTreeSet::new();
        let mut refresh = Vec::new();
        for reference in references {
            match stored.get(reference) {
                None => wanted.push(reference.clone()),
                Some(false) => {
                    upgrade.insert(reference.clone());
                    wanted.push(reference.clone());
                }
                Some(true) if refresh_known => refresh.push(reference.clone()),
                Some(true) => {}
            }
        }
        self.refresh_known(refresh).await?;
        self.download(wanted, Fetch::Full, &upgrade, false).await
    }

    /// Downloads the bodies of stored messages. A message the provider no longer has
    /// loses its copy there.
    pub(super) async fn complete_bodies(&self, references: Vec<String>) -> Result<(), SyncFailure> {
        let provider = Arc::clone(self.provider);
        let scope: Arc<str> = Arc::from(self.scope);
        let mut bodies = Downloads::start(references, self.concurrency, |reference| {
            fetch_body(Arc::clone(&provider), Arc::clone(&scope), reference)
        });
        while let Some((reference, parsed)) = bodies.next().await? {
            match parsed {
                Some(parsed) => {
                    self.store
                        .complete_body(self.scope, &reference, &parsed.message, &parsed.raw)
                        .await?;
                }
                None => self.store.remove_location(self.scope, &reference).await?,
            }
        }
        Ok(())
    }

    async fn refresh_known(&self, known: Vec<String>) -> Result<(), SyncFailure> {
        if known.is_empty() {
            return Ok(());
        }
        let mailbox_ids = self.store.mailbox_references().await?;
        let model = MembershipModel::from_capabilities(self.provider.capabilities());
        let provider = Arc::clone(self.provider);
        let scope: Arc<str> = Arc::from(self.scope);
        let mut states = Downloads::start(known, self.concurrency, |reference| {
            fetch_state(Arc::clone(&provider), Arc::clone(&scope), reference)
        });
        while let Some(state) = states.next().await? {
            let Some(state) = state else { continue };
            let mailboxes = mailboxes_of(&state, &mailbox_ids);
            self.store
                .apply_remote_state(
                    self.scope,
                    &state.reference,
                    &mailboxes,
                    state.unread,
                    model,
                )
                .await?;
        }
        Ok(())
    }

    /// Downloads `references` and stores them. A reference in `upgrade` is a message
    /// already stored with headers only: it gets its body and its current state.
    async fn download(
        &self,
        references: Vec<String>,
        fetch: Fetch,
        upgrade: &BTreeSet<String>,
        incoming: bool,
    ) -> Result<(), SyncFailure> {
        if references.is_empty() {
            return Ok(());
        }
        let mailbox_ids = self.store.mailbox_references().await?;
        let model = MembershipModel::from_capabilities(self.provider.capabilities());
        let provider = Arc::clone(self.provider);
        let scope: Arc<str> = Arc::from(self.scope);
        let mut messages =
            Downloads::start(references, self.concurrency, |reference| -> Fetching {
                let (provider, scope) = (Arc::clone(&provider), Arc::clone(&scope));
                match fetch {
                    Fetch::Headers => Box::pin(fetch_head(provider, scope, reference)),
                    Fetch::Full => Box::pin(fetch_full(provider, scope, reference)),
                }
            });
        while let Some(downloaded) = messages.next().await? {
            let Some(downloaded) = downloaded else {
                continue;
            };
            if upgrade.contains(&downloaded.state.reference) {
                let mailboxes = mailboxes_of(&downloaded.state, &mailbox_ids);
                let reference = downloaded.state.reference.clone();
                self.store
                    .complete_body(self.scope, &reference, &downloaded.parsed, &downloaded.raw)
                    .await?;
                self.store
                    .apply_remote_state(
                        self.scope,
                        &reference,
                        &mailboxes,
                        downloaded.state.unread,
                        model,
                    )
                    .await?;
                continue;
            }
            let snippet = downloaded.snippet;
            let raw = downloaded.raw;
            let attachments = downloaded.parsed.attachments.clone();
            let message = new_message(
                self.scope,
                downloaded.state,
                downloaded.parsed,
                &mailbox_ids,
            );
            if downloaded.body_complete {
                let download = Download {
                    raw: &raw,
                    attachments: &attachments,
                };
                if incoming {
                    self.store.add_incoming(&message, &download).await?;
                } else {
                    self.store.add_downloaded(&message, &download).await?;
                }
            } else {
                self.store.add_header(&message, snippet.as_deref()).await?;
            }
        }
        Ok(())
    }
}

/// Downloads started in turn, a few at a time. [`Downloads::next`] hands back each
/// result as it completes, so the caller stores them one at a time on its own task.
///
/// The first failure is for the caller to return, and dropping the value cancels
/// the downloads still running, so a cancelled step leaves nothing behind.
struct Downloads<Item, Output, Work> {
    waiting: std::vec::IntoIter<Item>,
    running: JoinSet<Result<Output, SyncFailure>>,
    limit: usize,
    work: Work,
}

impl<Item, Output, Work, Pending> Downloads<Item, Output, Work>
where
    Output: Send + 'static,
    Work: Fn(Item) -> Pending,
    Pending: Future<Output = Result<Output, SyncFailure>> + Send + 'static,
{
    fn start(items: Vec<Item>, limit: usize, work: Work) -> Self {
        Self {
            waiting: items.into_iter(),
            running: JoinSet::new(),
            limit: limit.max(1),
            work,
        }
    }

    /// The next result to complete, or `None` once every item has finished.
    ///
    /// Cancelling this future loses nothing: a finished download is returned by the
    /// next call.
    async fn next(&mut self) -> Result<Option<Output>, SyncFailure> {
        while self.running.len() < self.limit {
            let Some(item) = self.waiting.next() else {
                break;
            };
            self.running.spawn((self.work)(item));
        }
        let Some(finished) = self.running.join_next().await else {
            return Ok(None);
        };
        // A task that panicked changed nothing in storage; the worker reports it as
        // a failure of storage like any other lost task.
        Ok(Some(finished.map_err(|_| SyncFailure::Storage)??))
    }
}

/// A download in progress, so one closure can return either kind of fetch.
type Fetching = Pin<Box<dyn Future<Output = Result<Option<Downloaded>, SyncFailure>> + Send>>;

async fn fetch_state(
    provider: Arc<dyn MailProvider>,
    scope: Arc<str>,
    reference: String,
) -> Result<Option<RemoteState>, SyncFailure> {
    match provider.states(&scope, &[reference]).await {
        Ok(states) => Ok(states.into_iter().next()),
        Err(ProviderError::MessageMissing) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

async fn fetch_head(
    provider: Arc<dyn MailProvider>,
    scope: Arc<str>,
    reference: String,
) -> Result<Option<Downloaded>, SyncFailure> {
    let trusted = provider.trusted_authentication_servers();
    let heads = match provider.heads(&scope, &[reference]).await {
        Ok(heads) => heads,
        Err(ProviderError::MessageMissing) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let Some(head) = heads.into_iter().next() else {
        return Ok(None);
    };
    if let Some(headers) = head.headers {
        let parsed = parse_message(headers, false, trusted).await?;
        return Ok(Some(Downloaded {
            state: head.state,
            parsed: parsed.message,
            raw: parsed.raw,
            snippet: head.snippet,
            body_complete: false,
        }));
    }
    // The adapter cannot fetch headers alone: take the whole message.
    let raw = match provider.raw(&scope, &head.state.reference).await {
        Ok(raw) => raw,
        Err(ProviderError::MessageMissing) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let parsed = parse_message(raw, true, trusted).await?;
    Ok(Some(Downloaded {
        state: head.state,
        parsed: parsed.message,
        raw: parsed.raw,
        snippet: None,
        body_complete: true,
    }))
}

async fn fetch_full(
    provider: Arc<dyn MailProvider>,
    scope: Arc<str>,
    reference: String,
) -> Result<Option<Downloaded>, SyncFailure> {
    let trusted = provider.trusted_authentication_servers();
    let full = match provider.full(&scope, &reference).await {
        Ok(full) => full,
        Err(ProviderError::MessageMissing) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let parsed = parse_message(full.raw, true, trusted).await?;
    Ok(Some(Downloaded {
        state: full.state,
        parsed: parsed.message,
        raw: parsed.raw,
        snippet: None,
        body_complete: true,
    }))
}

/// The body of one message, or `None` when the provider no longer has it.
async fn fetch_body(
    provider: Arc<dyn MailProvider>,
    scope: Arc<str>,
    reference: String,
) -> Result<(String, Option<Parsed>), SyncFailure> {
    let trusted = provider.trusted_authentication_servers();
    match provider.raw(&scope, &reference).await {
        Ok(raw) => Ok((reference, Some(parse_message(raw, true, trusted).await?))),
        Err(ProviderError::MessageMissing) => Ok((reference, None)),
        Err(error) => Err(error.into()),
    }
}

/// Parses `raw` and, when `keep_raw`, compresses it for storage. Both are CPU work
/// proportional to the message, so they share the bounded blocking pool.
async fn parse_message(
    raw: Vec<u8>,
    keep_raw: bool,
    trusted: &'static [&'static str],
) -> Result<Parsed, SyncFailure> {
    static PARSERS: Semaphore = Semaphore::const_new(2);
    let permit = PARSERS.acquire().await.map_err(|_| SyncFailure::Storage)?;
    tokio::task::spawn_blocking(move || {
        // Keep the permit until the parse ends, even when the worker stops.
        let _permit = permit;
        let message = mime::parse_trusting(&raw, trusted);
        let raw = if keep_raw {
            RawCopy::of(&raw)
        } else {
            RawCopy::Partial
        };
        Parsed { message, raw }
    })
    .await
    .map_err(|_| SyncFailure::Storage)
}

fn mailboxes_of(
    state: &RemoteState,
    mailbox_ids: &BTreeMap<String, MailboxId>,
) -> BTreeSet<MailboxId> {
    // A mailbox the provider did not list (a race with a new label) is picked up
    // on the next pass's refresh.
    state
        .mailboxes
        .iter()
        .filter_map(|reference| mailbox_ids.get(reference).copied())
        .collect()
}

fn new_message(
    scope: &str,
    state: RemoteState,
    parsed: mime::ParsedMessage,
    mailbox_ids: &BTreeMap<String, MailboxId>,
) -> NewMessage {
    NewMessage {
        received_at: state.received_at,
        sender: parsed.sender,
        subject: parsed.subject,
        body: parsed.body,
        unread: state.unread,
        mailboxes: mailboxes_of(&state, mailbox_ids).into_iter().collect(),
        provider_thread: state.thread,
        location: Some(RemoteLocation {
            scope: scope.to_owned(),
            reference: state.reference,
        }),
        reply_headers: crate::ReplyHeaders {
            reply_to: parsed.reply_to,
            recipients: parsed.recipients,
            to: parsed.to,
            cc: parsed.cc,
            references: parsed.references,
        },
        rfc_message_id: parsed.message_id,
        sender_authenticated: parsed.sender_authenticated,
    }
}
