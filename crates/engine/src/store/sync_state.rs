//! Where synchronization stands, per scope: cursors, backfill checkpoints, and
//! which stored messages still need a body.
use std::collections::{BTreeMap, BTreeSet};

use super::{AccountStore, StoreError, open_writer};
use crate::SyncCoverage;

/// Where synchronization of one scope stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SyncState {
    pub cursor: Option<String>,
    pub backfill_page: Option<String>,
    pub backfill_complete: bool,
    pub recent_since: Option<i64>,
    pub recent_page: Option<String>,
    pub recent_complete: bool,
    /// History is downloading again after an expired cursor, so messages it already
    /// holds are refreshed as it meets them (see migration 0014).
    pub refresh_known: bool,
}

struct SyncStateRow {
    cursor: Option<String>,
    backfill_page: Option<String>,
    backfill_complete: i64,
    recent_since: Option<i64>,
    recent_page: Option<String>,
    recent_complete: i64,
    refresh_known: i64,
}

impl AccountStore {
    pub(crate) async fn sync_state(&self, scope: &str) -> Result<SyncState, StoreError> {
        let row = sqlx::query_as!(
            SyncStateRow,
            "SELECT cursor, backfill_page, backfill_complete, recent_since, recent_page, recent_complete, refresh_known FROM sync_scopes WHERE scope = ?",
            scope
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(row.map_or_else(SyncState::default, |row| SyncState {
            cursor: row.cursor,
            backfill_page: row.backfill_page,
            backfill_complete: row.backfill_complete != 0,
            recent_since: row.recent_since,
            recent_page: row.recent_page,
            recent_complete: row.recent_complete != 0,
            refresh_known: row.refresh_known != 0,
        }))
    }

    pub(crate) async fn save_sync_state(
        &self,
        scope: &str,
        state: &SyncState,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let backfill_complete = i64::from(state.backfill_complete);
        let recent_complete = i64::from(state.recent_complete);
        let refresh_known = i64::from(state.refresh_known);
        let saved = sqlx::query!(
            "INSERT INTO sync_scopes (scope, cursor, backfill_page, backfill_complete, recent_since, recent_page, recent_complete, refresh_known)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (scope) DO UPDATE SET
                 cursor = ?2, backfill_page = ?3, backfill_complete = ?4,
                 recent_since = ?5, recent_page = ?6, recent_complete = ?7, refresh_known = ?8
             WHERE sync_scopes.cursor IS NOT ?2 OR sync_scopes.backfill_page IS NOT ?3
                OR sync_scopes.backfill_complete <> ?4 OR sync_scopes.recent_since IS NOT ?5
                OR sync_scopes.recent_page IS NOT ?6 OR sync_scopes.recent_complete <> ?7
                OR sync_scopes.refresh_known <> ?8",
            scope, state.cursor, state.backfill_page, backfill_complete,
            state.recent_since, state.recent_page, recent_complete, refresh_known
        )
        .execute(writer)
        .await?;
        if saved.rows_affected() > 0 {
            self.notify_change();
        }
        Ok(())
    }

    pub(crate) async fn stored_message_count(&self) -> Result<u32, StoreError> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages")
            .fetch_one(&self.readers)
            .await?;
        u32::try_from(count).map_err(|_| StoreError::Corrupt)
    }

    /// How many messages are in the mailbox with this fixed role, such as `sent` or `spam`.
    pub(crate) async fn role_message_count(&self, role: &str) -> Result<u32, StoreError> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT message_mailboxes.message_id)
             FROM message_mailboxes JOIN mailboxes USING (mailbox_id)
             WHERE mailboxes.role = ?",
        )
        .bind(role)
        .fetch_one(&self.readers)
        .await?;
        u32::try_from(count).map_err(|_| StoreError::Corrupt)
    }

    pub(crate) async fn sync_coverage(&self) -> Result<SyncCoverage, StoreError> {
        // Keep the `message_locations` check nested under `messages WHERE body_complete = 0`
        // so SQLite drives from the partial index `messages_pending_body` instead of
        // scanning every row of `message_locations` once history is complete.
        let progress = sqlx::query!(
            r#"SELECT EXISTS(SELECT 1 FROM sync_scopes) AS "started!: bool",
                      EXISTS(SELECT 1 FROM sync_scopes WHERE recent_complete = 0)
                          AS "recent_pending!: bool",
                      (EXISTS(SELECT 1 FROM sync_scopes WHERE backfill_complete = 0)
                        OR EXISTS(SELECT 1 FROM messages
                                  WHERE body_complete = 0
                                    AND EXISTS(SELECT 1 FROM message_locations
                                               WHERE message_locations.message_id = messages.message_id
                                                 AND remote_missing = 0)))
                          AS "history_pending!: bool""#
        )
        .fetch_one(&self.readers)
        .await?;
        Ok(if !progress.started {
            SyncCoverage::NotStarted
        } else if progress.recent_pending {
            SyncCoverage::RecentHeaders
        } else if progress.history_pending {
            SyncCoverage::History
        } else {
            SyncCoverage::Complete
        })
    }

    /// Up to `limit` references whose bodies are still missing: the ones the person
    /// asked for first, then the rest newest first.
    pub(crate) async fn pending_bodies(
        &self,
        scope: &str,
        limit: u32,
    ) -> Result<Vec<String>, StoreError> {
        let limit = i64::from(limit);
        let mut references = sqlx::query_scalar!(
            r#"SELECT location.reference AS "reference!"
               FROM message_locations AS location JOIN messages USING (message_id)
               WHERE location.scope = ? AND location.remote_missing = 0
                 AND messages.body_complete = 0 AND messages.body_requested = 1
               ORDER BY messages.message_id
               LIMIT ?"#,
            scope,
            limit
        )
        .fetch_all(&self.readers)
        .await?;
        let remaining = limit - i64::try_from(references.len()).unwrap_or(limit);
        if remaining > 0 {
            references.extend(
                sqlx::query_scalar!(
                    r#"SELECT location.reference AS "reference!"
                       FROM message_locations AS location JOIN messages USING (message_id)
                       WHERE location.scope = ? AND location.remote_missing = 0
                         AND messages.body_complete = 0 AND messages.body_requested = 0
                       ORDER BY messages.received_at DESC, messages.message_id DESC
                       LIMIT ?"#,
                    scope,
                    remaining
                )
                .fetch_all(&self.readers)
                .await?,
            );
        }
        Ok(references)
    }

    /// The copies whose bodies a person asked for by opening the message, as
    /// (scope, reference), oldest request first. These are served ahead of everything
    /// else.
    pub(crate) async fn requested_bodies(
        &self,
        limit: u32,
    ) -> Result<Vec<(String, String)>, StoreError> {
        let limit = i64::from(limit);
        Ok(sqlx::query!(
            r#"SELECT location.scope AS "scope!", location.reference AS "reference!"
               FROM message_locations AS location JOIN messages USING (message_id)
               WHERE location.remote_missing = 0
                 AND messages.body_complete = 0 AND messages.body_requested = 1
               ORDER BY messages.message_id
               LIMIT ?"#,
            limit
        )
        .fetch_all(&self.readers)
        .await?
        .into_iter()
        .map(|row| (row.scope, row.reference))
        .collect())
    }

    /// Up to `limit` references whose bodies are missing among the `newest` messages
    /// by arrival, newest first: what downloads before older history does.
    pub(crate) async fn newest_pending_bodies(
        &self,
        scope: &str,
        newest: u32,
        limit: u32,
    ) -> Result<Vec<String>, StoreError> {
        let newest = i64::from(newest);
        let limit = i64::from(limit);
        Ok(sqlx::query_scalar!(
            r#"SELECT location.reference AS "reference!"
               FROM message_locations AS location JOIN messages USING (message_id)
               WHERE location.scope = ? AND location.remote_missing = 0
                 AND messages.body_complete = 0
                 AND messages.message_id IN (SELECT message_id FROM messages
                                             ORDER BY received_at DESC, message_id DESC
                                             LIMIT ?)
               ORDER BY messages.received_at DESC, messages.message_id DESC
               LIMIT ?"#,
            scope,
            newest,
            limit
        )
        .fetch_all(&self.readers)
        .await?)
    }

    /// Which of `references` in `scope` are stored, and whether each has its body.
    pub(crate) async fn stored_bodies(
        &self,
        scope: &str,
        references: &[String],
    ) -> Result<BTreeMap<String, bool>, StoreError> {
        let mut stored = BTreeMap::new();
        let mut reader = self.readers.acquire().await?;
        for reference in references {
            let found = sqlx::query_scalar!(
                "SELECT messages.body_complete FROM message_locations
                 JOIN messages USING (message_id)
                 WHERE message_locations.scope = ? AND message_locations.reference = ?",
                scope,
                reference
            )
            .fetch_optional(&mut *reader)
            .await?;
            if let Some(complete) = found {
                stored.insert(reference.clone(), complete != 0);
            }
        }
        Ok(stored)
    }

    /// Which of `references` in `scope` are already stored.
    pub(crate) async fn known_references(
        &self,
        scope: &str,
        references: &[String],
    ) -> Result<BTreeSet<String>, StoreError> {
        let mut known = BTreeSet::new();
        let mut reader = self.readers.acquire().await?;
        for reference in references {
            let found = sqlx::query_scalar!(
                "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
                scope,
                reference
            )
            .fetch_optional(&mut *reader)
            .await?;
            if found.is_some() {
                known.insert(reference.clone());
            }
        }
        Ok(known)
    }

    /// A bounded page of copies, used to reconcile an expired cursor.
    pub(crate) async fn scope_references_after(
        &self,
        scope: &str,
        after: Option<&str>,
    ) -> Result<Vec<String>, StoreError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT reference FROM message_locations
               WHERE scope = ?1 AND (?2 IS NULL OR reference > ?2)
               ORDER BY reference LIMIT 100"#,
            scope,
            after
        )
        .fetch_all(&self.readers)
        .await?)
    }
}
