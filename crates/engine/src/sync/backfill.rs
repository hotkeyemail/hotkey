//! Backfill: what downloads after the first screen, in three phases, each resumable
//! from a checkpoint.
//!
//! - **A, the first batch:** the newest Inbox messages as headers and previews, so
//!   the list is usable within minutes. Providers that cannot list the Inbox alone
//!   fall back to a recent window of everything.
//! - **B, bodies of the newest messages:** the newest few hundred become readable
//!   offline before any older history is touched.
//! - **C, history:** everything else in the provider's order (Inbox, Sent, the rest,
//!   Spam and Trash last), each message fetched once with its body. A message stored
//!   with headers only gets its body when history reaches it.
//!
//! Work happens in steps small enough to cancel: a step that is cancelled leaves what
//! it stored and the next step replays the rest, skipping what is already there.
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use super::import::{Fetch, Importer};
use super::page_walk::reject_stalled_page;
use super::{SyncActivity, SyncFailure, SyncSettings};
use crate::provider::{MailProvider, ProviderError};
use crate::store::{AccountStore, SyncState};

/// What one step of backfill did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// It downloaded something; there may be more.
    Worked,
    /// There is nothing left to download.
    Idle,
}

/// What a phase did when asked for its next piece of work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress {
    /// It downloaded or listed something.
    Worked,
    /// It had nothing to do and only noted that it is finished.
    Skipped,
}

/// Backfill of one scope, through the backfill lane of the provider.
pub(super) struct Backfill<'a> {
    pub(super) store: &'a AccountStore,
    pub(super) provider: &'a Arc<dyn MailProvider>,
    pub(super) settings: SyncSettings,
    pub(super) scope: &'a str,
    pub(super) report: &'a (dyn Fn(SyncActivity) + Sync),
}

impl Backfill<'_> {
    fn importer(&self) -> Importer<'_> {
        Importer {
            store: self.store,
            provider: self.provider,
            scope: self.scope,
            concurrency: usize::try_from(self.settings.fetch_concurrency).unwrap_or(1),
        }
    }

    /// Takes the share of the provider's allowance the phase deserves: more while
    /// the person waits for the first mail, less once only history remains.
    fn use_share(&self, first_run: bool) {
        self.provider.set_request_budget(if first_run {
            self.settings.first_run_budget_percent
        } else {
            self.settings.budget_percent
        });
    }

    /// Does one bounded piece of backfill. Call it again while it reports `Worked`.
    pub(super) async fn step(&self) -> Result<Step, SyncFailure> {
        if self.settings.backfill_pages_per_pass == 0 {
            return Ok(Step::Idle);
        }
        let mut state = self.store.sync_state(self.scope).await?;
        if !state.recent_complete {
            self.use_share(true);
            if self.first_batch(state).await? == Progress::Worked {
                return Ok(Step::Worked);
            }
            // The first batch had nothing to list: go on to what comes after it.
            state = self.store.sync_state(self.scope).await?;
        }
        let batch = self.settings.page_size;
        let newest = self
            .store
            .newest_pending_bodies(self.scope, self.settings.prioritized_bodies, batch)
            .await?;
        if !newest.is_empty() {
            self.use_share(true);
            (self.report)(SyncActivity::DownloadingBodies);
            self.importer().complete_bodies(newest).await?;
            return Ok(Step::Worked);
        }
        self.use_share(false);
        if !state.backfill_complete {
            return self.history(state).await;
        }
        // Anything still without a body once history is complete.
        let rest = self.store.pending_bodies(self.scope, batch).await?;
        if rest.is_empty() {
            return Ok(Step::Idle);
        }
        (self.report)(SyncActivity::DownloadingBodies);
        self.importer().complete_bodies(rest).await?;
        Ok(Step::Worked)
    }

    /// Phase A: one page of the newest Inbox messages, or of a recent window for
    /// providers that cannot list the Inbox alone.
    async fn first_batch(&self, mut state: SyncState) -> Result<Progress, SyncFailure> {
        let settings = self.settings;
        (self.report)(SyncActivity::DownloadingRecentHeaders);
        let (count, page, complete) = self.store.initial_inbox(self.scope).await?;
        if !complete && count < settings.first_batch_messages {
            let limit = settings
                .page_size
                .min(settings.first_batch_messages - count);
            match self
                .provider
                .inbox_list(self.scope, page.as_deref(), limit)
                .await
            {
                Ok(Some(listed)) => {
                    reject_stalled_page(page.as_deref(), listed.next_page.as_deref())?;
                    if listed.references.len() > usize::try_from(limit).unwrap_or(usize::MAX) {
                        return Err(ProviderError::Failed.into());
                    }
                    self.importer()
                        .import(&listed.references, Fetch::Headers)
                        .await?;
                    let count = count
                        .saturating_add(u32::try_from(listed.references.len()).unwrap_or(u32::MAX));
                    let complete =
                        listed.next_page.is_none() || count >= settings.first_batch_messages;
                    self.store
                        .save_initial_inbox(
                            self.scope,
                            count,
                            listed.next_page.as_deref(),
                            complete,
                        )
                        .await?;
                    state.recent_complete = complete;
                    self.store.save_sync_state(self.scope, &state).await?;
                    return Ok(Progress::Worked);
                }
                Err(ProviderError::PageExpired) if page.is_some() => {
                    self.store
                        .save_initial_inbox(self.scope, 0, None, false)
                        .await?;
                    return Ok(Progress::Worked);
                }
                Err(error) => return Err(error.into()),
                Ok(None) => {}
            }
        } else if complete || settings.first_batch_messages == 0 {
            state.recent_complete = true;
            self.store.save_sync_state(self.scope, &state).await?;
            return Ok(Progress::Skipped);
        }
        self.recent_window(state).await
    }

    /// The first batch for providers without an Inbox listing: a window of recent
    /// mail from every mailbox.
    async fn recent_window(&self, mut state: SyncState) -> Result<Progress, SyncFailure> {
        let settings = self.settings;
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
                self.store.save_sync_state(self.scope, &state).await?;
                since
            }
        };
        let recent = self
            .provider
            .recent_list(
                self.scope,
                since,
                state.recent_page.as_deref(),
                settings.page_size,
            )
            .await;
        match recent {
            Err(ProviderError::PageExpired) if state.recent_page.is_some() => {
                state.recent_page = None;
                self.store.save_sync_state(self.scope, &state).await?;
            }
            Err(error) => return Err(error.into()),
            Ok(Some(listed)) => {
                reject_stalled_page(state.recent_page.as_deref(), listed.next_page.as_deref())?;
                let importer = self.importer();
                importer.refresh(&listed.references).await?;
                importer.import(&listed.references, Fetch::Headers).await?;
                state.recent_complete = listed.next_page.is_none();
                state.recent_page = listed.next_page;
                self.store.save_sync_state(self.scope, &state).await?;
            }
            Ok(None) => {
                state.recent_complete = true;
                self.store.save_sync_state(self.scope, &state).await?;
                return Ok(Progress::Skipped);
            }
        }
        Ok(Progress::Worked)
    }

    /// Phase C: one page of history.
    async fn history(&self, mut state: SyncState) -> Result<Step, SyncFailure> {
        (self.report)(SyncActivity::DownloadingOlderMail);
        let page = state.backfill_page.as_deref();
        let listed = match self
            .provider
            .list(self.scope, page, self.settings.page_size)
            .await
        {
            Ok(listed) => listed,
            Err(ProviderError::PageExpired) if page.is_some() => {
                state.backfill_page = None;
                self.store.save_sync_state(self.scope, &state).await?;
                return Ok(Step::Worked);
            }
            Err(error) => return Err(error.into()),
        };
        reject_stalled_page(page, listed.next_page.as_deref())?;
        self.importer()
            .import_history(&listed.references, state.refresh_known)
            .await?;
        state.backfill_complete = listed.next_page.is_none();
        state.backfill_page = listed.next_page;
        if state.backfill_complete {
            state.refresh_known = false;
        }
        self.store.save_sync_state(self.scope, &state).await?;
        Ok(Step::Worked)
    }
}
