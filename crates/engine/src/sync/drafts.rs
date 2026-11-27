//! Keeping drafts in step with the provider (docs/email-engine-design.md,
//! "Drafts").
//!
//! The local draft is the one the person edits; it is always saved first. Here the
//! provider's copy follows:
//!
//! - Edits are pushed once the draft has been left alone for the push delay.
//! - A draft edited elsewhere is read back. If the local one was not edited
//!   meanwhile the provider's text replaces it; if both were edited, both are kept
//!   (the provider's becomes a separate draft). Nothing is ever overwritten.
//! - Drafts created elsewhere are imported. A draft deleted elsewhere is removed
//!   locally unless it holds edits the provider never saw.
//! - Drafts the person discarded, or sent, are deleted on the provider.
//!
//! This is best effort: a provider that fails drafts never fails the pass, since
//! mail and sending matter more. Only rejected credentials end the pass.
use std::collections::{BTreeMap, BTreeSet};

use super::{SyncFailure, SyncSettings, now_ms};
use crate::mime::{self, Address, Composition};
use crate::provider::{
    DraftSave, DraftSaveOutcome, MailProvider, ProviderError, RemoteDraft, RemoteDraftContent,
};
use crate::store::{
    AccountStore, DraftRecord, DraftThreading, ImportedDraft, LinkedDraft, StoredDraft,
};

/// What stopped drafts for this pass.
enum Stop {
    /// Rejected credentials: the whole account needs attention.
    Authorization,
    /// Anything else: try again next pass.
    Later,
}

impl From<ProviderError> for Stop {
    fn from(error: ProviderError) -> Self {
        match error {
            ProviderError::AuthorizationRejected => Self::Authorization,
            _ => Self::Later,
        }
    }
}

impl From<crate::store::StoreError> for Stop {
    fn from(_: crate::store::StoreError) -> Self {
        Self::Later
    }
}

/// Runs drafts for one pass and returns when the next draft will be due for a
/// push (milliseconds since the epoch), if one is waiting.
pub(super) async fn synchronize_drafts(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
) -> Result<Option<i64>, SyncFailure> {
    // Drafts are written from the account's own address; without one there is
    // nothing to push and the provider is left alone.
    if !provider.supports_drafts() || store.sender().is_none() {
        return Ok(None);
    }
    match run(store, provider, settings).await {
        Ok(()) => Ok(next_push_time(store, provider, settings).await),
        Err(Stop::Authorization) => Err(ProviderError::AuthorizationRejected.into()),
        // Not due again soon: the next pass retries, which avoids a tight loop on
        // a provider that keeps failing.
        Err(Stop::Later) => Ok(None),
    }
}

/// When the earliest draft that is ahead of the provider is due for a push, or
/// now when a deletion is waiting.
pub(super) async fn next_push_time(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
) -> Option<i64> {
    // Without an address of its own the account cannot write a draft, so no push
    // would ever be due.
    if !provider.supports_drafts() || store.sender().is_none() {
        return None;
    }
    let deletions_waiting = store
        .pending_draft_deletions()
        .await
        .is_ok_and(|waiting| !waiting.is_empty());
    if deletions_waiting {
        return Some(now_ms());
    }
    let edited = store.earliest_unpushed_edit().await.ok()??;
    Some(edited.saturating_add(push_delay_ms(settings)))
}

fn push_delay_ms(settings: SyncSettings) -> i64 {
    i64::try_from(settings.draft_push_delay.as_millis()).unwrap_or(i64::MAX)
}

async fn run(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
) -> Result<(), Stop> {
    delete_discarded(store, provider).await?;
    let remote = provider.list_drafts().await?;
    reconcile(store, provider, &remote).await?;
    push_edited(store, provider, settings).await
}

/// Deletes the provider's copy of drafts that were discarded or sent.
async fn delete_discarded(store: &AccountStore, provider: &dyn MailProvider) -> Result<(), Stop> {
    for remote_ref in store.pending_draft_deletions().await? {
        provider.delete_draft(&remote_ref).await?;
        store.finish_draft_deletion(&remote_ref).await?;
    }
    Ok(())
}

/// Compares the provider's drafts with the local ones and settles every
/// difference without losing either side.
async fn reconcile(
    store: &AccountStore,
    provider: &dyn MailProvider,
    remote: &[RemoteDraft],
) -> Result<(), Stop> {
    let by_reference: BTreeMap<&str, &RemoteDraft> = remote
        .iter()
        .map(|draft| (draft.reference.as_str(), draft))
        .collect();
    let linked = store.linked_drafts().await?;
    for local in &linked {
        match by_reference.get(local.remote_ref.as_str()) {
            Some(copy) if local.remote_revision.as_deref() == Some(copy.revision.as_str()) => {}
            Some(_) => settle_edited_elsewhere(store, provider, local).await?,
            None => settle_missing(store, provider, local).await?,
        }
    }

    let known: BTreeSet<&str> = linked
        .iter()
        .map(|draft| draft.remote_ref.as_str())
        .collect();
    let blocked = store.blocked_remote_drafts().await?;
    for copy in remote {
        let reference = copy.reference.as_str();
        if known.contains(reference) || blocked.contains(reference) {
            continue;
        }
        import_new(store, provider, copy).await?;
    }
    Ok(())
}

/// The provider's copy changed since the last time we saw it.
async fn settle_edited_elsewhere(
    store: &AccountStore,
    provider: &dyn MailProvider,
    local: &LinkedDraft,
) -> Result<(), Stop> {
    let Some(content) = provider.read_draft(&local.remote_ref).await? else {
        // Deleted between the listing and now.
        return settle_missing(store, provider, local).await;
    };
    let (copy, parsed, files) = ParsedDraft::read(content).await?;
    let now = now_ms();
    if local.in_step_with_provider {
        let imported = parsed.as_imported(&parsed.message_id, &copy);
        store
            .replace_from_provider(local.draft_id, local.version, &imported, files, now)
            .await?;
        return Ok(());
    }
    // Both sides were edited: keep both. The copy gets a new Message-ID, since the
    // local draft keeps the old one for the draft it pushes next.
    let copy_message_id = mime::new_message_id(&domain_of(store));
    let kept = parsed.as_imported(&copy_message_id, &copy);
    store.keep_both(local.draft_id, &kept, files, now).await?;
    Ok(())
}

/// The provider no longer lists the draft. Check before believing it: a listing
/// can lag a draft that was just stored.
async fn settle_missing(
    store: &AccountStore,
    provider: &dyn MailProvider,
    local: &LinkedDraft,
) -> Result<(), Stop> {
    if provider.read_draft(&local.remote_ref).await?.is_some() {
        return Ok(());
    }
    if local.in_step_with_provider {
        store
            .remove_draft_deleted_elsewhere(local.draft_id, local.version)
            .await?;
    } else {
        // It holds edits the provider never saw, so it stays and is pushed again.
        store.forget_provider_copy(local.draft_id).await?;
    }
    Ok(())
}

/// A provider draft with no local draft: created in another client, or stored by
/// an earlier attempt of this one whose result was not recorded.
async fn import_new(
    store: &AccountStore,
    provider: &dyn MailProvider,
    copy: &RemoteDraft,
) -> Result<(), Stop> {
    let Some(content) = provider.read_draft(&copy.reference).await? else {
        return Ok(());
    };
    let (copy, parsed, files) = ParsedDraft::read(content).await?;
    let now = now_ms();
    match store.draft_by_message_id(&parsed.message_id).await? {
        Some((draft_id, false)) => {
            store
                .link_provider_copy(draft_id, &copy.reference, &copy.revision)
                .await?;
        }
        Some((_, true)) => {
            // Another draft holds this Message-ID (a copy made elsewhere): import
            // it under a new one.
            let message_id = mime::new_message_id(&domain_of(store));
            let imported = parsed.as_imported(&message_id, &copy);
            store.import_draft(&imported, files, now).await?;
        }
        None => {
            let imported = parsed.as_imported(&parsed.message_id, &copy);
            store.import_draft(&imported, files, now).await?;
        }
    }
    Ok(())
}

/// A provider draft read into what the engine stores.
struct ParsedDraft {
    message_id: String,
    draft: StoredDraft,
    threading: DraftThreading,
}

impl ParsedDraft {
    async fn read(
        content: RemoteDraftContent,
    ) -> Result<(RemoteDraft, Self, Vec<crate::attachments::LoadedAttachment>), Stop> {
        tokio::task::spawn_blocking(move || Self::parse(content))
            .await
            .map_err(|_| Stop::Later)?
            .ok_or(Stop::Later)
    }

    fn parse(
        content: RemoteDraftContent,
    ) -> Option<(RemoteDraft, Self, Vec<crate::attachments::LoadedAttachment>)> {
        let (parsed, body_html_v1, files) = mime::parse_draft(&content.raw)?;
        let message_id = parsed
            .message_id
            .clone()
            .unwrap_or_else(|| mime::new_message_id("imported.invalid"));
        let in_reply_to_id = parsed.references.last().cloned();
        let draft = Self {
            message_id,
            draft: StoredDraft {
                to: mime::format_address_list(&parsed.to),
                cc: mime::format_address_list(&parsed.cc),
                bcc: mime::format_address_list(&parsed.bcc),
                subject: parsed.subject,
                body: parsed.body,
                body_html_v1,
                reply_to_message: None,
            },
            threading: DraftThreading {
                in_reply_to_id,
                references: parsed.references.join(" "),
                thread_ref: content.thread,
            },
        };
        Some((content.draft, draft, files))
    }

    fn as_imported<'a>(&'a self, message_id: &'a str, copy: &'a RemoteDraft) -> ImportedDraft<'a> {
        ImportedDraft {
            rfc_message_id: message_id,
            draft: &self.draft,
            threading: &self.threading,
            remote_ref: &copy.reference,
            remote_revision: &copy.revision,
        }
    }
}

/// The domain Message-IDs are written under.
fn domain_of(store: &AccountStore) -> String {
    store
        .sender()
        .and_then(|address| address.rsplit('@').next().map(str::to_owned))
        .unwrap_or_default()
}

/// Pushes drafts that have been left alone for the push delay.
async fn push_edited(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
) -> Result<(), Stop> {
    let Some(sender) = store.sender().and_then(|address| sender_address(&address)) else {
        // Without an address of its own the account cannot write a draft.
        return Ok(());
    };
    for record in store
        .drafts_to_push(now_ms(), push_delay_ms(settings))
        .await?
    {
        push(store, provider, &sender, &record).await?;
    }
    Ok(())
}

fn sender_address(address: &str) -> Option<Address> {
    let mut parsed = mime::parse_address_list(address).ok()?;
    match (parsed.pop(), parsed.is_empty()) {
        (Some(sender), true) => Some(sender),
        _ => None,
    }
}

async fn push(
    store: &AccountStore,
    provider: &dyn MailProvider,
    sender: &Address,
    record: &DraftRecord,
) -> Result<(), Stop> {
    // A file that cannot be read holds the push back (the next pass retries) rather
    // than replacing the provider's copy with one that lacks it.
    let files = store.draft_files(record.draft_id).await?;
    let loaded = crate::attachments::load(store, &files)
        .await
        .map_err(|_| Stop::Later)?;
    let attachments: Vec<mime::ComposedAttachment<'_>> =
        loaded.iter().map(|file| file.composed()).collect();
    let raw = compose_draft(record, sender, &attachments);
    let thread = record.threading.thread_ref.as_deref();
    let mut replaces = record.remote_ref.as_deref();
    loop {
        let outcome = provider
            .save_draft(DraftSave {
                raw: &raw,
                thread,
                replaces,
            })
            .await?;
        match outcome {
            DraftSaveOutcome::Saved(stored) => {
                store
                    .record_draft_push(
                        record.draft_id,
                        record.version,
                        &stored.reference,
                        &stored.revision,
                    )
                    .await?;
                return Ok(());
            }
            DraftSaveOutcome::Gone if replaces.is_some() => {
                // Deleted elsewhere while edited here: the edits win, as a new draft.
                store.forget_provider_copy(record.draft_id).await?;
                replaces = None;
            }
            DraftSaveOutcome::Gone => return Err(Stop::Later),
        }
    }
}

/// The draft as a message. Lists a person is still typing may not read yet; those
/// fields are left out of the pushed copy and stay in the local draft.
fn compose_draft(
    record: &DraftRecord,
    sender: &Address,
    attachments: &[mime::ComposedAttachment<'_>],
) -> Vec<u8> {
    let read = |text: &str| mime::parse_address_list(text).unwrap_or_default();
    let to = read(&record.draft.to);
    let cc = read(&record.draft.cc);
    let bcc = read(&record.draft.bcc);
    let references: Vec<String> = record
        .threading
        .references
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    mime::compose_with_attachments(
        &Composition {
            from: sender,
            to: &to,
            cc: &cc,
            bcc: &bcc,
            subject: &record.draft.subject,
            text: &record.draft.body,
            html: record.draft.body_html_v1.as_deref(),
            message_id: &record.rfc_message_id,
            in_reply_to: record.threading.in_reply_to_id.as_deref(),
            references: &references,
            date: record.updated_at,
        },
        attachments,
    )
}
