//! Backfill: the recent cross-mailbox window, message bodies and older history,
//! each resumable from a checkpoint saved after every page.
use std::time::{SystemTime, UNIX_EPOCH};

use super::import::{import, parse_message, refresh};
use super::page_walk::reject_stalled_page;
use super::{SyncActivity, SyncFailure, SyncSettings};
use crate::provider::{MailProvider, ProviderError};
use crate::store::{AccountStore, SyncState};

pub(super) async fn advance_backfill(
    store: &AccountStore,
    provider: &dyn MailProvider,
    settings: SyncSettings,
    scope: &str,
    mut state: SyncState,
    report: &(dyn Fn(SyncActivity) + Sync),
) -> Result<bool, SyncFailure> {
    if settings.backfill_pages_per_pass == 0 {
        return Ok(false);
    }

    if !state.recent_complete {
        report(SyncActivity::DownloadingRecentHeaders);
        let since = match state.recent_since {
            Some(since) => since,
            None => {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| SyncFailure::Storage)?;
                let cutoff = now.saturating_sub(settings.recent_window);
                let since = i64::try_from(cutoff.as_millis()).map_err(|_| SyncFailure::Storage)?;
                state.recent_since = Some(since);
                // Persist the fixed cutoff before requesting the first page.
                store.save_sync_state(scope, &state).await?;
                since
            }
        };
        let recent = provider
            .recent_list(
                scope,
                since,
                state.recent_page.as_deref(),
                settings.page_size,
            )
            .await;
        match recent {
            Err(ProviderError::PageExpired) if state.recent_page.is_some() => {
                state.recent_page = None;
                store.save_sync_state(scope, &state).await?;
                return Ok(true);
            }
            Err(error) => return Err(error.into()),
            Ok(Some(listed)) => {
                reject_stalled_page(state.recent_page.as_deref(), listed.next_page.as_deref())?;
                for batch in listed.references.chunks(50) {
                    refresh(store, provider, scope, batch).await?;
                    import(store, provider, scope, batch, true).await?;
                }
                state.recent_complete = listed.next_page.is_none();
                state.recent_page = listed.next_page;
                store.save_sync_state(scope, &state).await?;
                return Ok(true);
            }
            Ok(None) => {
                state.recent_complete = true;
                store.save_sync_state(scope, &state).await?;
            }
        }
    }

    let pending = store.pending_bodies(scope, settings.page_size).await?;
    if !pending.is_empty() {
        report(SyncActivity::DownloadingBodies);
        for reference in pending {
            match provider.raw(scope, &reference).await {
                Ok(raw) => {
                    let parsed = parse_message(raw).await?;
                    store.complete_body(scope, &reference, &parsed).await?;
                }
                Err(ProviderError::MessageMissing) => {
                    store.remove_location(scope, &reference).await?;
                }
                Err(error) => return Err(error.into()),
            }
        }
        return Ok(true);
    }

    for _ in 0..settings.backfill_pages_per_pass {
        if state.backfill_complete {
            break;
        }
        report(SyncActivity::DownloadingOlderMail);
        let page = state.backfill_page.as_deref();
        let listed = match provider.list(scope, page, settings.page_size).await {
            Ok(listed) => listed,
            Err(ProviderError::PageExpired) if page.is_some() => {
                state.backfill_page = None;
                store.save_sync_state(scope, &state).await?;
                return Ok(true);
            }
            Err(error) => return Err(error.into()),
        };
        reject_stalled_page(page, listed.next_page.as_deref())?;
        for batch in listed.references.chunks(50) {
            refresh(store, provider, scope, batch).await?;
            import(store, provider, scope, batch, true).await?;
        }
        state.backfill_complete = listed.next_page.is_none();
        state.backfill_page = listed.next_page;
        store.save_sync_state(scope, &state).await?;
        // Complete this page's bodies before importing the next older page.
        if !store.pending_bodies(scope, 1).await?.is_empty() {
            return Ok(true);
        }
    }
    Ok(!state.backfill_complete)
}
