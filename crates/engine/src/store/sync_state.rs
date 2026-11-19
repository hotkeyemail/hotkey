//! Where synchronization stands, per scope: cursors, backfill checkpoints, and
//! which stored messages still need a body.
use std::collections::BTreeSet;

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
}

struct SyncStateRow {
    cursor: Option<String>,
    backfill_page: Option<String>,
    backfill_complete: i64,
    recent_since: Option<i64>,
    recent_page: Option<String>,
    recent_complete: i64,
}

impl AccountStore {
    pub(crate) async fn sync_state(&self, scope: &str) -> Result<SyncState, StoreError> {
        let row = sqlx::query_as!(
            SyncStateRow,
            "SELECT cursor, backfill_page, backfill_complete, recent_since, recent_page, recent_complete FROM sync_scopes WHERE scope = ?",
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
        let saved = sqlx::query!(
            "INSERT INTO sync_scopes (scope, cursor, backfill_page, backfill_complete, recent_since, recent_page, recent_complete)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (scope) DO UPDATE SET
                 cursor = ?2, backfill_page = ?3, backfill_complete = ?4,
                 recent_since = ?5, recent_page = ?6, recent_complete = ?7
             WHERE sync_scopes.cursor IS NOT ?2 OR sync_scopes.backfill_page IS NOT ?3
                OR sync_scopes.backfill_complete <> ?4 OR sync_scopes.recent_since IS NOT ?5
                OR sync_scopes.recent_page IS NOT ?6 OR sync_scopes.recent_complete <> ?7",
            scope, state.cursor, state.backfill_page, backfill_complete,
            state.recent_since, state.recent_page, recent_complete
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

    pub(crate) async fn sync_coverage(&self) -> Result<SyncCoverage, StoreError> {
        let progress = sqlx::query!(
            r#"SELECT EXISTS(SELECT 1 FROM sync_scopes) AS "started!: bool",
                      EXISTS(SELECT 1 FROM sync_scopes WHERE recent_complete = 0)
                          AS "recent_pending!: bool",
                      (EXISTS(SELECT 1 FROM sync_scopes WHERE backfill_complete = 0)
                        OR EXISTS(SELECT 1 FROM messages JOIN message_locations USING (message_id)
                                  WHERE body_complete = 0 AND remote_missing = 0))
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
