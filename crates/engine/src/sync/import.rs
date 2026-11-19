//! Bringing provider messages into local storage: refreshing messages already
//! stored and importing new ones, a message at a time to bound writer contention.
use std::collections::{BTreeMap, BTreeSet};

use tokio::sync::Semaphore;

use super::SyncFailure;
use crate::provider::{MailProvider, ProviderError, RemoteState};
use crate::store::AccountStore;
use crate::{MailboxId, NewMessage, RemoteLocation, mime, organize::MembershipModel};

/// Updates the mailboxes and read state of the stored messages among
/// `references`. Unknown ones are left to `import`.
pub(super) async fn refresh(
    store: &AccountStore,
    provider: &dyn MailProvider,
    scope: &str,
    references: &[String],
) -> Result<(), SyncFailure> {
    let known: Vec<String> = store
        .known_references(scope, references)
        .await?
        .into_iter()
        .collect();
    if known.is_empty() {
        return Ok(());
    }
    let mailbox_ids = store.mailbox_references().await?;
    let model = MembershipModel::from_capabilities(provider.capabilities());
    for state in provider.states(scope, &known).await? {
        let mailboxes: BTreeSet<_> = state
            .mailboxes
            .iter()
            .filter_map(|reference| mailbox_ids.get(reference).copied())
            .collect();
        store
            .apply_remote_state(scope, &state.reference, &mailboxes, state.unread, model)
            .await?;
    }
    Ok(())
}

/// Stores new messages one at a time to bound SQLite writer contention and
/// memory use. A replay skips locations already committed.
pub(super) async fn import(
    store: &AccountStore,
    provider: &dyn MailProvider,
    scope: &str,
    references: &[String],
    headers_first: bool,
) -> Result<(), SyncFailure> {
    let known = store.known_references(scope, references).await?;
    let unknown: Vec<String> = references
        .iter()
        .filter(|reference| !known.contains(*reference))
        .cloned()
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    let mailbox_ids = store.mailbox_references().await?;
    for state in provider.states(scope, &unknown).await? {
        let headers = if headers_first {
            match provider.headers(scope, &state.reference).await {
                Ok(headers) => headers,
                Err(ProviderError::MessageMissing) => continue,
                Err(error) => return Err(error.into()),
            }
        } else {
            None
        };
        if let Some(headers) = headers {
            let parsed = parse_message(headers).await?;
            let message = new_message(scope, state, parsed, &mailbox_ids);
            store.add_header(&message).await?;
        } else {
            let raw = match provider.raw(scope, &state.reference).await {
                Ok(raw) => raw,
                Err(ProviderError::MessageMissing) => continue,
                Err(error) => return Err(error.into()),
            };
            let parsed = parse_message(raw).await?;
            let message = new_message(scope, state, parsed, &mailbox_ids);
            store.add_messages(&[message]).await?;
        }
    }
    Ok(())
}

pub(super) async fn parse_message(raw: Vec<u8>) -> Result<mime::ParsedMessage, SyncFailure> {
    static PARSERS: Semaphore = Semaphore::const_new(2);
    let permit = PARSERS.acquire().await.map_err(|_| SyncFailure::Storage)?;
    tokio::task::spawn_blocking(move || {
        // Keep the permit until the parse ends, even when the worker stops.
        let _permit = permit;
        mime::parse(&raw)
    })
    .await
    .map_err(|_| SyncFailure::Storage)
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
        // A mailbox the provider did not list (a race with a new label) is
        // picked up on the next pass's refresh.
        mailboxes: state
            .mailboxes
            .iter()
            .filter_map(|reference| mailbox_ids.get(reference).copied())
            .collect(),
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
    }
}
