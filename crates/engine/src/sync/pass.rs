//! One synchronization pass: mailboxes, the outbox, then per scope catching up
//! with the provider's changes (or reading the scope again when its cursor
//! expired) and finally advancing backfill.
use std::collections::BTreeSet;

use super::backfill::advance_backfill;
use super::import::{import, refresh};
use super::page_walk::PageWalk;
use super::{SyncActivity, SyncFailure, SyncSettings};
use crate::NewMailbox;
use crate::provider::{MailProvider, ProviderError};
use crate::store::{AccountStore, SyncState};

/// One synchronization pass over every scope.
pub(super) async fn synchronize(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
    report: &(dyn Fn(SyncActivity) + Sync),
) -> Result<PassResult, SyncFailure> {
    if settings.page_size == 0 {
        return Err(SyncFailure::InvalidSettings);
    }
    // A single pass may run for an account at a time, including explicit passes.
    let _synchronization = store.synchronization.lock().await;
    report(SyncActivity::CheckingMailboxes);
    store_mailboxes(store, provider).await?;
    let more_push_work = crate::outbox::push_outbox(store, provider).await?;
    let next_send = super::sending::deliver_outgoing(store, provider, settings).await?;
    let next_draft_push = super::drafts::synchronize_drafts(store, provider, settings).await?;
    let scopes = provider.scopes().await?;
    let mut states = Vec::with_capacity(scopes.len());
    for scope in &scopes {
        states.push(catch_up_scope(store, provider, settings, scope, report).await?);
    }
    let mut backfill_pending = false;
    for (scope, state) in scopes.iter().zip(states) {
        backfill_pending |=
            advance_backfill(store, provider, settings, scope, state, report).await?;
    }
    // Between passes nothing is mid-write, which is when the log can be reset.
    store.checkpoint().await;
    Ok(PassResult {
        more_work: more_push_work || backfill_pending,
        next_send,
        next_draft_push,
    })
}

/// What a completed pass leaves for the next one.
pub(super) struct PassResult {
    /// Push or backfill work remains: run again soon.
    pub more_work: bool,
    /// When the earliest waiting message becomes due (ms since the epoch), so the
    /// worker can wake for it instead of sleeping a whole poll interval.
    pub next_send: Option<i64>,
    /// When the earliest edited draft is due to be pushed.
    pub next_draft_push: Option<i64>,
}

async fn store_mailboxes(
    store: &AccountStore,
    provider: &dyn MailProvider,
) -> Result<(), SyncFailure> {
    let mailboxes: Vec<NewMailbox> = provider
        .mailboxes()
        .await?
        .into_iter()
        .map(|mailbox| NewMailbox {
            name: mailbox.name,
            role: mailbox.role,
            provider_ref: Some(mailbox.reference),
        })
        .collect();
    store.add_mailboxes(&mailboxes).await?;
    Ok(())
}

async fn catch_up_scope(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
    scope: &str,
    report: &(dyn Fn(SyncActivity) + Sync),
) -> Result<SyncState, SyncFailure> {
    let mut state = store.sync_state(scope).await?;
    let caught_up = match &state.cursor {
        Some(cursor) => {
            report(SyncActivity::CheckingForChanges);
            apply_changes(store, provider, scope, cursor).await
        }
        None => Err(SyncFailure::Provider(ProviderError::CursorExpired)),
    };
    match caught_up {
        Ok(cursor) => state.cursor = Some(cursor),
        Err(SyncFailure::Provider(ProviderError::CursorExpired)) => {
            // First sync, or the provider forgot our cursor: read the scope again.
            report(if state.cursor.is_some() {
                SyncActivity::ReconcilingMailbox
            } else {
                SyncActivity::DownloadingInbox
            });
            let cursor = provider.current_cursor(scope).await?;
            if state.cursor.is_some() {
                reconcile_missing(store, provider, scope).await?;
            }
            state = start_scope(store, provider, settings, scope, cursor).await?;
        }
        Err(failure) => return Err(failure),
    }
    store.save_sync_state(scope, &state).await?;
    Ok(state)
}

/// Takes the cursor first, so nothing that changes while listing is missed, then
/// imports the most recent messages and leaves backfill to continue after them.
async fn start_scope(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
    scope: &str,
    cursor: String,
) -> Result<SyncState, SyncFailure> {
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
        for batch in references.chunks(50) {
            refresh(store, provider, scope, batch).await?;
            import(store, provider, scope, batch, false).await?;
        }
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
    })
}

/// Check previously stored copies after cursor expiry. Each batch is queried
/// before deleting anything in it, so a failed request cannot masquerade as an
/// empty mailbox. The cursor was captured before these checks.
async fn reconcile_missing(
    store: &AccountStore,
    provider: &dyn MailProvider,
    scope: &str,
) -> Result<(), SyncFailure> {
    let mut after = None;
    loop {
        let references = store
            .scope_references_after(scope, after.as_deref())
            .await?;
        if references.is_empty() {
            break;
        }
        let present: BTreeSet<String> = provider
            .states(scope, &references)
            .await?
            .into_iter()
            .map(|state| state.reference)
            .collect();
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
    provider: &dyn MailProvider,
    scope: &str,
    cursor: &str,
) -> Result<String, SyncFailure> {
    let mut page = None;
    let mut walk = PageWalk::default();
    loop {
        let result = provider
            .changes_page(scope, cursor, page.as_deref())
            .await?;
        for batch in result.changes.changed.chunks(50) {
            refresh(store, provider, scope, batch).await?;
            import(store, provider, scope, batch, false).await?;
        }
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
