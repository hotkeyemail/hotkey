//! What one round of synchronization does, split by who is waiting for it:
//!
//! - [`foreground`]: the person's own work. Pushing their changes, delivering what
//!   they sent, synchronizing their drafts and downloading bodies they opened.
//! - [`incremental`]: keeping up with the provider. Mailboxes, counts, and the
//!   changes since the stored cursor (or the whole scope again when the cursor
//!   expired).
//! - Backfill, in `backfill.rs`: older history, last and always interruptible.
//!
//! The worker runs them on their own schedules so that history can never delay a
//! send. [`synchronize`] runs one of each in order, for explicit passes.
use std::collections::BTreeSet;
use std::sync::Arc;

use super::backfill::{Backfill, Step};
use super::import::{Fetch, Importer};
use super::lanes::Lanes;
use super::page_walk::PageWalk;
use super::{SyncActivity, SyncFailure, SyncSettings};
use crate::NewMailbox;
use crate::mailbox::is_label_color;
use crate::provider::{MailProvider, ProviderError};
use crate::store::{AccountStore, SyncState};

/// How many opened messages download their bodies in one foreground round.
const REQUESTED_BODIES_PER_ROUND: u32 = 8;

/// One explicit synchronization pass over every scope.
pub(super) async fn synchronize(
    store: &AccountStore,
    provider: &Arc<dyn MailProvider>,
    settings: SyncSettings,
    report: &(dyn Fn(SyncActivity) + Sync),
) -> Result<(), SyncFailure> {
    validate(settings)?;
    // A single pass may run for an account at a time, including explicit passes.
    let _synchronization = store.synchronization.lock().await;
    let lanes = Lanes::new(provider);
    foreground(store, &lanes, settings, &mut false).await?;
    incremental(store, &lanes, settings, report).await?;
    let mut checkpointed = false;
    for scope in lanes.incremental.scopes().await? {
        let backfill = Backfill {
            store,
            provider: &lanes.backfill,
            settings,
            scope: &scope,
            report,
        };
        for _ in 0..settings.backfill_pages_per_pass {
            if backfill.step().await? == Step::Idle {
                break;
            }
            // Fold unpinned WAL frames incrementally between backfill pages.
            store.checkpoint().await;
            checkpointed = true;
        }
    }
    if !checkpointed {
        // Between passes nothing is mid-write, which is when the log can be folded or reset.
        store.checkpoint().await;
    }
    Ok(())
}

/// Rejects settings that could never make progress.
pub(super) fn validate(settings: SyncSettings) -> Result<(), SyncFailure> {
    let percents = 1..=100;
    if settings.page_size == 0
        || settings.fetch_concurrency == 0
        || !percents.contains(&settings.budget_percent)
        || !percents.contains(&settings.first_run_budget_percent)
    {
        return Err(SyncFailure::InvalidSettings);
    }
    Ok(())
}

/// What the foreground round leaves for the worker's schedule.
pub(super) struct ForegroundResult {
    /// The round stopped at its bound with more changes waiting.
    pub more_push_work: bool,
    /// Something was pushed, so the provider's state changed and is worth reading.
    pub pushed: bool,
    /// When the earliest waiting message becomes due (ms since the epoch).
    pub next_send: Option<i64>,
    /// When the earliest edited draft is due to be pushed.
    pub next_draft_push: Option<i64>,
}

/// The person's own work.
pub(super) async fn foreground(
    store: &AccountStore,
    lanes: &Lanes,
    settings: SyncSettings,
    accepted_send: &mut bool,
) -> Result<ForegroundResult, SyncFailure> {
    let provider = lanes.foreground.as_ref();
    let push = crate::outbox::push_outbox(store, provider).await?;
    let next_send =
        super::sending::deliver_outgoing(store, &lanes.foreground, settings, accepted_send).await?;
    let next_draft_push = super::drafts::synchronize_drafts(store, provider, settings).await?;
    download_requested_bodies(store, lanes, settings).await?;
    Ok(ForegroundResult {
        more_push_work: push.more,
        pushed: push.pushed,
        next_send,
        next_draft_push,
    })
}

/// Downloads the bodies of messages the person opened, ahead of any backfill.
async fn download_requested_bodies(
    store: &AccountStore,
    lanes: &Lanes,
    settings: SyncSettings,
) -> Result<(), SyncFailure> {
    let requested = store.requested_bodies(REQUESTED_BODIES_PER_ROUND).await?;
    let scopes: BTreeSet<&String> = requested.iter().map(|(scope, _)| scope).collect();
    for scope in scopes {
        let references = requested
            .iter()
            .filter(|(candidate, _)| candidate == scope)
            .map(|(_, reference)| reference.clone())
            .collect();
        Importer {
            store,
            provider: &lanes.foreground,
            scope,
            // The person is waiting for these, and there are few of them.
            concurrency: usize::try_from(settings.fetch_concurrency)
                .unwrap_or(1)
                .min(2),
        }
        .complete_bodies(references)
        .await?;
    }
    Ok(())
}

/// Keeping up with the provider.
pub(super) async fn incremental(
    store: &AccountStore,
    lanes: &Lanes,
    settings: SyncSettings,
    report: &(dyn Fn(SyncActivity) + Sync),
) -> Result<(), SyncFailure> {
    let provider = lanes.incremental.as_ref();
    report(SyncActivity::CheckingMailboxes);
    store_mailboxes(store, provider).await?;
    for (reference, mailbox) in store.mailbox_references().await? {
        if let Ok(Some(counts)) = provider.mailbox_counts(&reference).await {
            store.set_provider_counts(mailbox, counts);
        }
    }
    for scope in provider.scopes().await? {
        catch_up_scope(store, &lanes.incremental, settings, &scope, report).await?;
    }
    Ok(())
}

async fn store_mailboxes(
    store: &AccountStore,
    provider: &dyn MailProvider,
) -> Result<(), SyncFailure> {
    let listed = provider.mailboxes().await?;
    let present: Vec<String> = listed
        .iter()
        .map(|mailbox| mailbox.reference.clone())
        .collect();
    let mailboxes: Vec<NewMailbox> = listed
        .into_iter()
        .map(|mailbox| NewMailbox {
            name: mailbox.name,
            role: mailbox.role,
            provider_ref: Some(mailbox.reference),
            kind: mailbox.kind,
            color: mailbox.color.filter(|color| is_label_color(color)),
        })
        .collect();
    store.add_mailboxes(&mailboxes).await?;
    // A label deleted in another client disappears here too. Its messages keep
    // everything else. An empty list is a provider glitch, never "all deleted".
    if !present.is_empty() {
        store.remove_labels_missing_from(&present).await?;
    }
    Ok(())
}

async fn catch_up_scope(
    store: &AccountStore,
    provider: &Arc<dyn MailProvider>,
    settings: SyncSettings,
    scope: &str,
    report: &(dyn Fn(SyncActivity) + Sync),
) -> Result<(), SyncFailure> {
    let mut state = store.sync_state(scope).await?;
    let importer = Importer {
        store,
        provider,
        scope,
        concurrency: usize::try_from(settings.fetch_concurrency).unwrap_or(1),
    };
    let caught_up = match &state.cursor {
        Some(cursor) => {
            report(SyncActivity::CheckingForChanges);
            apply_changes(store, &importer, cursor).await
        }
        None => Err(SyncFailure::Provider(ProviderError::CursorExpired)),
    };
    match caught_up {
        Ok(cursor) => state.cursor = Some(cursor),
        Err(SyncFailure::Provider(ProviderError::CursorExpired)) => {
            // First sync, or the provider forgot our cursor: read the scope again.
            let expired = state.cursor.is_some();
            report(if expired {
                SyncActivity::ReconcilingMailbox
            } else {
                SyncActivity::DownloadingInbox
            });
            let cursor = provider.current_cursor(scope).await?;
            if expired {
                reconcile_missing(store, provider.as_ref(), scope).await?;
            }
            state = start_scope(&importer, settings, cursor, expired).await?;
        }
        Err(failure) => return Err(failure),
    }
    store.save_sync_state(scope, &state).await?;
    Ok(())
}

/// Takes the cursor first, so nothing that changes while listing is missed, then
/// imports the most recent conversations and leaves backfill to continue after them.
/// `expired` says the scope is starting over after the provider forgot its cursor,
/// so history must refresh the messages it already holds.
async fn start_scope(
    importer: &Importer<'_>,
    settings: SyncSettings,
    cursor: String,
    expired: bool,
) -> Result<SyncState, SyncFailure> {
    let (provider, scope) = (importer.provider, importer.scope);
    let mut page: Option<String> = None;
    let mut imported = 0_u32;
    let mut complete = false;
    let mut priority = None;
    let mut walk = PageWalk::default();
    while imported < settings.recent_messages {
        let limit = settings.page_size.min(settings.recent_messages - imported);
        let priority_page = if priority != Some(false) {
            provider
                .priority_list(scope, page.as_deref(), limit)
                .await?
        } else {
            None
        };
        let (references, count, next_page) = match priority_page {
            Some(listed) => {
                priority = Some(true);
                (listed.references, listed.conversations, listed.next_page)
            }
            None => {
                if priority == Some(true) {
                    return Err(ProviderError::Failed.into());
                }
                priority = Some(false);
                let listed = provider.list(scope, page.as_deref(), limit).await?;
                let count = u32::try_from(listed.references.len()).unwrap_or(u32::MAX);
                (listed.references, count, listed.next_page)
            }
        };
        importer.refresh(&references).await?;
        importer.import(&references, Fetch::Full).await?;
        imported = imported.saturating_add(count);
        page = next_page;
        let Some(next) = &page else {
            complete = true;
            break;
        };
        walk.advance(next)?;
    }
    // Inbox priority is a separate view. Backfill starts at the beginning of
    // the full scope; existing locations make the overlap idempotent.
    if priority == Some(true) {
        page = None;
        complete = false;
    }
    Ok(SyncState {
        cursor: Some(cursor),
        backfill_page: page,
        backfill_complete: complete,
        recent_since: None,
        recent_page: None,
        recent_complete: false,
        refresh_known: expired && !complete,
    })
}

/// Reconcile only after a complete successful listing. Failure never masquerades
/// as absence, even when an earlier page succeeded.
async fn reconcile_missing(
    store: &AccountStore,
    provider: &dyn MailProvider,
    scope: &str,
) -> Result<(), SyncFailure> {
    let mut present = BTreeSet::new();
    let mut page = None;
    let mut walk = PageWalk::default();
    loop {
        let listed = provider.list(scope, page.as_deref(), 500).await?;
        present.extend(listed.references);
        match listed.next_page {
            Some(next) => {
                walk.advance(&next)?;
                page = Some(next);
            }
            None => break,
        }
    }
    let mut after = None;
    loop {
        let references = store
            .scope_references_after(scope, after.as_deref())
            .await?;
        if references.is_empty() {
            break;
        }
        for reference in &references {
            if !present.contains(reference) {
                store.remove_location(scope, reference).await?;
            }
        }
        after = references.last().cloned();
    }
    Ok(())
}

/// Applies the changes since `cursor` and returns the new cursor.
async fn apply_changes(
    store: &AccountStore,
    importer: &Importer<'_>,
    cursor: &str,
) -> Result<String, SyncFailure> {
    let (provider, scope) = (importer.provider, importer.scope);
    let mut page = None;
    let mut walk = PageWalk::default();
    loop {
        let result = provider
            .changes_page(scope, cursor, page.as_deref())
            .await?;
        importer.refresh(&result.changes.changed).await?;
        importer.import_incoming(&result.changes.changed).await?;
        for reference in &result.changes.removed {
            store.remove_location(scope, reference).await?;
        }
        match result.next_page {
            Some(next) => {
                walk.advance(&next)?;
                page = Some(next);
            }
            None => return Ok(result.changes.cursor),
        }
    }
}
