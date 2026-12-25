//! The full-text index over stored messages.
use std::collections::HashSet;
use std::fmt::Write as _;

use sqlx::{Connection, SqliteConnection};

use super::conversations::{ConversationRow, record_from_row};
use super::mailboxes::role_mailboxes;
use super::{AccountStore, ConversationRecord, StoreError, open_writer};
use crate::PageCursor;
use crate::search::SearchFilters;

/// Messages indexed per step of a rebuild.
const REBUILD_CHUNK: i64 = 2_000;

/// Initial bounded candidate window per search pass. Absorbs typical multi-message
/// threads (including ~120-message threads) in one pass while keeping SQLite's
/// top-K sorter tiny.
const INITIAL_BATCH_MIN: i64 = 256;
const INITIAL_BATCH_MULTIPLIER: i64 = 10;

/// Expanded window before falling back to a single-pass full ranking query.
const SECOND_BATCH_MIN: i64 = 2_048;
const SECOND_BATCH_MULTIPLIER: i64 = 64;

/// Up to this many rows, a filter-only search with `in:` or `has:attachment`
/// drives directly from that selective set instead of walking arrival order.
const SELECTIVE_FILTER_LIMIT: i64 = 2_000;

struct SearchCandidate {
    message_id: i64,
    thread_id: i64,
    received_at: i64,
}

struct SpanningSibling {
    thread_id: i64,
    message_id: i64,
}

struct SearchParams<'a> {
    expression: Option<&'a str>,
    sender: Option<&'a str>,
    recipient: Option<&'a str>,
    since: Option<i64>,
    before: Option<i64>,
    mailbox: Option<i64>,
    has_attachment: bool,
    unread_only: bool,
    trash: i64,
    after_received_at: i64,
    after_message_id: i64,
}

impl SearchParams<'_> {
    fn has_cursor(&self) -> bool {
        self.after_received_at < i64::MAX || self.after_message_id < i64::from(u32::MAX)
    }

    fn has_text_filters(&self) -> bool {
        self.sender.is_some() || self.recipient.is_some()
    }

    fn is_trivially_empty(&self) -> bool {
        (self.trash > 0 && self.mailbox == Some(self.trash))
            || matches!((self.since, self.before), (Some(since), Some(before)) if since >= before)
    }
}

fn ids_json(ids: &[i64]) -> String {
    let mut out = String::with_capacity(ids.len().saturating_mul(8) + 2);
    out.push('[');
    for (index, id) in ids.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let _ = write!(out, "{id}");
    }
    out.push(']');
    out
}

impl AccountStore {
    /// Up to `limit` conversations with a match older than this account's position
    /// `older_than`, newest first: each one's newest matching message,
    /// with the counts of its whole conversation. Trash and messages with no mailbox
    /// (copies the provider no longer has) never match.
    pub(crate) async fn matching_conversations(
        &self,
        expression: Option<&str>,
        filters: &SearchFilters,
        limit: i64,
        unread_only: bool,
        older_than: PageCursor,
    ) -> Result<Vec<ConversationRecord>, StoreError> {
        if limit <= 0 {
            return Ok(Vec::new());
        }
        let mut reader = self.readers.begin().await?;
        let roles = role_mailboxes(&mut reader).await?;
        // No Trash mailbox yet: no message can be in it. IDs start at 1.
        let trash = roles.trash.map_or(0, |trash| i64::from(trash.0));
        let params = SearchParams {
            expression,
            sender: filters.sender.as_deref(),
            recipient: filters.recipient.as_deref(),
            since: filters.received_after,
            before: filters.received_before,
            mailbox: filters.mailbox.map(|id| i64::from(id.0)),
            has_attachment: filters.has_attachment,
            unread_only,
            trash,
            after_received_at: older_than.received_at,
            after_message_id: i64::from(older_than.message_id.0),
        };
        if params.is_trivially_empty() {
            reader.commit().await?;
            return Ok(Vec::new());
        }
        let winners = match expression {
            Some(expr) => fts_candidate_ids(&mut reader, expr, &params, limit).await?,
            None => filter_only_candidate_ids(&mut reader, &params, limit).await?,
        };
        let rows = if winners.is_empty() {
            Vec::new()
        } else {
            hydrate_conversations(&mut reader, &winners).await?
        };
        reader.commit().await?;
        rows.into_iter()
            .map(|row| record_from_row(row, &roles))
            .collect()
    }

    /// Recreates the index from the stored messages, a chunk at a time, reporting
    /// `(messages indexed, total)` after each chunk.
    ///
    /// The whole rebuild is one transaction on the writer, so readers keep using the
    /// old index until it commits, nothing writes while the index is half built (an
    /// update would then delete index entries that are not there yet), and a failure
    /// leaves the old index in place.
    pub(crate) async fn rebuild_search_index(
        &self,
        progress: &(dyn Fn(u32, u32) + Send + Sync),
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let total = sqlx::query_scalar!(r#"SELECT COUNT(*) AS "total!: i64" FROM messages"#)
            .fetch_one(&mut *transaction)
            .await?;
        let total = u32::try_from(total).map_err(|_| StoreError::Corrupt)?;
        sqlx::query!("INSERT INTO mail_search (mail_search) VALUES ('delete-all')")
            .execute(&mut *transaction)
            .await?;
        progress(0, total);
        let mut after = 0_i64;
        let mut indexed = 0_u32;
        loop {
            let chunk_end = sqlx::query_scalar!(
                r#"SELECT message_id AS "message_id!" FROM messages
                   WHERE message_id > ? ORDER BY message_id LIMIT 1 OFFSET ?"#,
                after,
                REBUILD_CHUNK - 1
            )
            .fetch_optional(&mut *transaction)
            .await?;
            // The last, short chunk has no row at the offset: take everything left.
            let upto = chunk_end.unwrap_or(i64::MAX);
            let added = sqlx::query!(
                "INSERT INTO mail_search (rowid, sender, subject, body)
                 SELECT message_id, sender, subject, body FROM messages
                 WHERE message_id > ? AND message_id <= ? ORDER BY message_id",
                after,
                upto
            )
            .execute(&mut *transaction)
            .await?;
            indexed =
                indexed.saturating_add(u32::try_from(added.rows_affected()).unwrap_or(u32::MAX));
            progress(indexed.min(total), total);
            match chunk_end {
                Some(end) => after = end,
                None => break,
            }
            // Let other tasks run between chunks of a large mailbox.
            tokio::task::yield_now().await;
        }
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }
}

/// Selects up to `limit` winning conversation message IDs for an FTS5 search.
///
/// Drives from `mail_search` into the narrow covering index `messages_search_meta`
/// with a bounded top-K `LIMIT`, avoiding wide `messages` table reads and avoiding
/// sorting all matching hits when a common word matches tens of thousands of rows.
/// Falls back to a single-pass ranked query if bounded batches cannot fill `limit`
/// (e.g., thousands of trashed matches or a highly selective `from:`/`to:` filter).
async fn fts_candidate_ids(
    reader: &mut SqliteConnection,
    expr: &str,
    params: &SearchParams<'_>,
    limit: i64,
) -> Result<Vec<i64>, StoreError> {
    let target = usize::try_from(limit).map_err(|_| StoreError::Corrupt)?;
    let first_batch = limit
        .saturating_mul(INITIAL_BATCH_MULTIPLIER)
        .max(INITIAL_BATCH_MIN);
    let second_batch = limit
        .saturating_mul(SECOND_BATCH_MULTIPLIER)
        .max(SECOND_BATCH_MIN);
    // When `from:`/`to:` is present, a second FTS top-K pass over rejected rows
    // wastes work; go directly to the single-pass fallback if batch 1 falls short.
    let batch_sizes: &[i64] = if params.has_text_filters() {
        &[first_batch]
    } else {
        &[first_batch, second_batch]
    };

    let mut seen_threads = HashSet::new();
    let mut winners = Vec::with_capacity(target);
    let (mut cur_ts, mut cur_id) = (params.after_received_at, params.after_message_id);

    for &batch_size in batch_sizes {
        let batch = fts_top_k_batch(reader, expr, params, cur_ts, cur_id, batch_size).await?;
        let batch_limit = usize::try_from(batch_size).map_err(|_| StoreError::Corrupt)?;
        let exhausted = batch.len() < batch_limit;
        let Some(last) = batch.last() else {
            return Ok(winners);
        };
        let next_cursor = (last.received_at, last.message_id);

        let valid_ids = validate_fts_batch(reader, params, &batch).await?;
        let valid_candidates = batch
            .into_iter()
            .filter(|candidate| valid_ids.contains(&candidate.message_id));
        collect_batch_winners(
            reader,
            params,
            valid_candidates,
            &mut seen_threads,
            &mut winners,
            target,
        )
        .await?;

        if winners.len() >= target || exhausted {
            return Ok(winners);
        }
        (cur_ts, cur_id) = next_cursor;
    }

    fts_fallback_ids(reader, expr, params, limit).await
}

/// Fetches the `batch_size` newest FTS5 hits strictly older than `(cur_ts, cur_id)`
/// using the narrow covering index `messages_search_meta`.
///
/// Explicit `INDEXED BY messages_search_meta` is required because SQLite otherwise
/// chooses `INTEGER PRIMARY KEY (rowid=?)`, dragging wide `messages` table pages
/// (holding multi-kilobyte `body` text) into the reader cache for every FTS5 hit.
async fn fts_top_k_batch(
    reader: &mut SqliteConnection,
    expr: &str,
    params: &SearchParams<'_>,
    cur_ts: i64,
    cur_id: i64,
    batch_size: i64,
) -> Result<Vec<SearchCandidate>, StoreError> {
    let unread_only = i64::from(params.unread_only);
    if params.mailbox.is_none() && !params.has_attachment {
        Ok(sqlx::query_as!(
            SearchCandidate,
            r#"SELECT m.message_id AS "message_id!", m.thread_id, m.received_at
               FROM mail_search AS ms
               JOIN messages AS m INDEXED BY messages_search_meta ON m.message_id = ms.rowid
               WHERE ms.mail_search MATCH ?1
                 AND (m.received_at, m.message_id) < (?2, ?3)
                 AND (?4 = 0 OR m.unread)
                 AND (?5 IS NULL OR m.received_at >= ?5)
                 AND (?6 IS NULL OR m.received_at < ?6)
               ORDER BY m.received_at DESC, m.message_id DESC
               LIMIT ?7"#,
            expr,
            cur_ts,
            cur_id,
            unread_only,
            params.since,
            params.before,
            batch_size
        )
        .fetch_all(reader)
        .await?)
    } else {
        let attachment = i64::from(params.has_attachment);
        Ok(sqlx::query_as!(
            SearchCandidate,
            r#"SELECT m.message_id AS "message_id!", m.thread_id, m.received_at
               FROM mail_search AS ms
               JOIN messages AS m INDEXED BY messages_search_meta ON m.message_id = ms.rowid
               WHERE ms.mail_search MATCH ?1
                 AND (m.received_at, m.message_id) < (?2, ?3)
                 AND (?4 = 0 OR m.unread)
                 AND (?5 IS NULL OR m.received_at >= ?5)
                 AND (?6 IS NULL OR m.received_at < ?6)
                 AND (?7 IS NULL OR EXISTS (
                     SELECT 1 FROM message_mailboxes AS filtered
                     WHERE filtered.message_id = m.message_id
                       AND filtered.mailbox_id = ?7
                 ))
                 AND (?8 = 0 OR EXISTS (
                     SELECT 1 FROM message_attachments AS attachment
                     WHERE attachment.message_id = m.message_id
                       AND attachment.inline = 0
                 ))
               ORDER BY m.received_at DESC, m.message_id DESC
               LIMIT ?9"#,
            expr,
            cur_ts,
            cur_id,
            unread_only,
            params.since,
            params.before,
            params.mailbox,
            attachment,
            batch_size
        )
        .fetch_all(reader)
        .await?)
    }
}

/// Validates a bounded batch of FTS candidates against mailbox membership, Trash
/// exclusion, and any `from:`/`to:` text filters.
async fn validate_fts_batch(
    reader: &mut SqliteConnection,
    params: &SearchParams<'_>,
    batch: &[SearchCandidate],
) -> Result<HashSet<i64>, StoreError> {
    let ids: Vec<i64> = batch.iter().map(|candidate| candidate.message_id).collect();
    let json = ids_json(&ids);
    let valid = if !params.has_text_filters() {
        sqlx::query_scalar!(
            r#"SELECT CAST(j.value AS INTEGER) AS "message_id!: i64"
               FROM json_each(?1) AS j
               WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                             WHERE member.message_id = j.value)
                 AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                 WHERE trashed.message_id = j.value
                                   AND trashed.mailbox_id = ?2)"#,
            json,
            params.trash
        )
        .fetch_all(reader)
        .await?
    } else {
        sqlx::query_scalar!(
            r#"SELECT m.message_id AS "message_id!"
               FROM json_each(?1) AS j
               JOIN messages AS m ON m.message_id = j.value
               WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                             WHERE member.message_id = m.message_id)
                 AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                 WHERE trashed.message_id = m.message_id
                                   AND trashed.mailbox_id = ?2)
                 AND (?3 IS NULL OR instr(lower(m.sender), lower(?3)) > 0)
                 AND (?4 IS NULL OR instr(lower(m.to_recipients), lower(?4)) > 0
                      OR instr(lower(m.cc_recipients), lower(?4)) > 0)"#,
            json,
            params.trash,
            params.sender,
            params.recipient
        )
        .fetch_all(reader)
        .await?
    };
    Ok(valid.into_iter().collect())
}

/// Single-pass exact FTS ranking fallback when bounded batches do not fill `limit`.
async fn fts_fallback_ids(
    reader: &mut SqliteConnection,
    expr: &str,
    params: &SearchParams<'_>,
    limit: i64,
) -> Result<Vec<i64>, StoreError> {
    let unread_only = i64::from(params.unread_only);
    let attachment = i64::from(params.has_attachment);
    if !params.has_text_filters() {
        Ok(sqlx::query_scalar!(
            r#"SELECT message_id AS "message_id!" FROM (
                   SELECT m.message_id, m.received_at,
                          ROW_NUMBER() OVER (PARTITION BY m.thread_id
                              ORDER BY m.received_at DESC, m.message_id DESC) AS rank
                   FROM mail_search AS ms
                   JOIN messages AS m INDEXED BY messages_search_meta ON m.message_id = ms.rowid
                   WHERE ms.mail_search MATCH ?1
                     AND EXISTS (SELECT 1 FROM message_mailboxes AS member
                                 WHERE member.message_id = m.message_id)
                     AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                     WHERE trashed.message_id = m.message_id
                                       AND trashed.mailbox_id = ?2)
                     AND (?4 = 0 OR m.unread)
                     AND (?7 IS NULL OR m.received_at >= ?7)
                     AND (?8 IS NULL OR m.received_at < ?8)
                     AND (?9 IS NULL OR EXISTS (
                         SELECT 1 FROM message_mailboxes AS filtered
                         WHERE filtered.message_id = m.message_id
                           AND filtered.mailbox_id = ?9
                     ))
                     AND (?10 = 0 OR EXISTS (
                         SELECT 1 FROM message_attachments AS attachment
                         WHERE attachment.message_id = m.message_id
                           AND attachment.inline = 0
                     ))
               )
               WHERE rank = 1
                 AND (received_at, message_id) < (?5, ?6)
               ORDER BY received_at DESC, message_id DESC
               LIMIT ?3"#,
            expr,
            params.trash,
            limit,
            unread_only,
            params.after_received_at,
            params.after_message_id,
            params.since,
            params.before,
            params.mailbox,
            attachment
        )
        .fetch_all(reader)
        .await?)
    } else {
        Ok(sqlx::query_scalar!(
            r#"SELECT message_id AS "message_id!" FROM (
                   SELECT m.message_id, m.received_at,
                          ROW_NUMBER() OVER (PARTITION BY m.thread_id
                              ORDER BY m.received_at DESC, m.message_id DESC) AS rank
                   FROM mail_search AS ms
                   JOIN messages AS m ON m.message_id = ms.rowid
                   WHERE ms.mail_search MATCH ?1
                     AND EXISTS (SELECT 1 FROM message_mailboxes AS member
                                 WHERE member.message_id = m.message_id)
                     AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                     WHERE trashed.message_id = m.message_id
                                       AND trashed.mailbox_id = ?2)
                     AND (?4 = 0 OR m.unread)
                     AND (?7 IS NULL OR instr(lower(m.sender), lower(?7)) > 0)
                     AND (?8 IS NULL OR instr(lower(m.to_recipients), lower(?8)) > 0
                          OR instr(lower(m.cc_recipients), lower(?8)) > 0)
                     AND (?9 IS NULL OR m.received_at >= ?9)
                     AND (?10 IS NULL OR m.received_at < ?10)
                     AND (?11 IS NULL OR EXISTS (
                         SELECT 1 FROM message_mailboxes AS filtered
                         WHERE filtered.message_id = m.message_id
                           AND filtered.mailbox_id = ?11
                     ))
                     AND (?12 = 0 OR EXISTS (
                         SELECT 1 FROM message_attachments AS attachment
                         WHERE attachment.message_id = m.message_id
                           AND attachment.inline = 0
                     ))
               )
               WHERE rank = 1
                 AND (received_at, message_id) < (?5, ?6)
               ORDER BY received_at DESC, message_id DESC
               LIMIT ?3"#,
            expr,
            params.trash,
            limit,
            unread_only,
            params.after_received_at,
            params.after_message_id,
            params.sender,
            params.recipient,
            params.since,
            params.before,
            params.mailbox,
            attachment
        )
        .fetch_all(reader)
        .await?)
    }
}

/// Selects up to `limit` winning conversation message IDs for a structured-filter-only
/// search (`expression = None`).
async fn filter_only_candidate_ids(
    reader: &mut SqliteConnection,
    params: &SearchParams<'_>,
    limit: i64,
) -> Result<Vec<i64>, StoreError> {
    let probe_limit = SELECTIVE_FILTER_LIMIT + 1;
    if let Some(mailbox_id) = params.mailbox {
        let count = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "count!: i64"
               FROM (SELECT 1 FROM message_mailboxes WHERE mailbox_id = ?1 LIMIT ?2)"#,
            mailbox_id,
            probe_limit
        )
        .fetch_one(&mut *reader)
        .await?;
        if count <= SELECTIVE_FILTER_LIMIT {
            return small_mailbox_filter_ids(reader, mailbox_id, params, limit).await;
        }
    }
    if params.has_attachment {
        let count = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "count!: i64"
               FROM (SELECT 1 FROM message_attachments WHERE inline = 0 LIMIT ?1)"#,
            probe_limit
        )
        .fetch_one(&mut *reader)
        .await?;
        if count <= SELECTIVE_FILTER_LIMIT {
            return small_attachment_filter_ids(reader, params, limit).await;
        }
    }
    arrival_walk_candidate_ids(reader, params, limit).await
}

async fn small_mailbox_filter_ids(
    reader: &mut SqliteConnection,
    mailbox_id: i64,
    params: &SearchParams<'_>,
    limit: i64,
) -> Result<Vec<i64>, StoreError> {
    let unread_only = i64::from(params.unread_only);
    let attachment = i64::from(params.has_attachment);
    Ok(sqlx::query_scalar!(
        r#"SELECT message_id AS "message_id!" FROM (
               SELECT m.message_id, m.received_at,
                      ROW_NUMBER() OVER (PARTITION BY m.thread_id
                          ORDER BY m.received_at DESC, m.message_id DESC) AS rank
               FROM message_mailboxes AS filtered
               JOIN messages AS m ON m.message_id = filtered.message_id
               WHERE filtered.mailbox_id = ?1
                 AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                 WHERE trashed.message_id = m.message_id
                                   AND trashed.mailbox_id = ?2)
                 AND (?4 = 0 OR m.unread)
                 AND (?7 IS NULL OR instr(lower(m.sender), lower(?7)) > 0)
                 AND (?8 IS NULL OR instr(lower(m.to_recipients), lower(?8)) > 0
                      OR instr(lower(m.cc_recipients), lower(?8)) > 0)
                 AND (?9 IS NULL OR m.received_at >= ?9)
                 AND (?10 IS NULL OR m.received_at < ?10)
                 AND (?11 = 0 OR EXISTS (
                     SELECT 1 FROM message_attachments AS attachment
                     WHERE attachment.message_id = m.message_id
                       AND attachment.inline = 0
                 ))
           )
           WHERE rank = 1
             AND (received_at, message_id) < (?5, ?6)
           ORDER BY received_at DESC, message_id DESC
           LIMIT ?3"#,
        mailbox_id,
        params.trash,
        limit,
        unread_only,
        params.after_received_at,
        params.after_message_id,
        params.sender,
        params.recipient,
        params.since,
        params.before,
        attachment
    )
    .fetch_all(reader)
    .await?)
}

async fn small_attachment_filter_ids(
    reader: &mut SqliteConnection,
    params: &SearchParams<'_>,
    limit: i64,
) -> Result<Vec<i64>, StoreError> {
    let unread_only = i64::from(params.unread_only);
    Ok(sqlx::query_scalar!(
        r#"SELECT message_id AS "message_id!" FROM (
               SELECT m.message_id, m.received_at,
                      ROW_NUMBER() OVER (PARTITION BY m.thread_id
                          ORDER BY m.received_at DESC, m.message_id DESC) AS rank
               FROM (SELECT DISTINCT message_id FROM message_attachments WHERE inline = 0) AS attached
               JOIN messages AS m ON m.message_id = attached.message_id
               WHERE EXISTS (SELECT 1 FROM message_mailboxes AS member
                             WHERE member.message_id = m.message_id)
                 AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                 WHERE trashed.message_id = m.message_id
                                   AND trashed.mailbox_id = ?1)
                 AND (?3 = 0 OR m.unread)
                 AND (?6 IS NULL OR instr(lower(m.sender), lower(?6)) > 0)
                 AND (?7 IS NULL OR instr(lower(m.to_recipients), lower(?7)) > 0
                      OR instr(lower(m.cc_recipients), lower(?7)) > 0)
                 AND (?8 IS NULL OR m.received_at >= ?8)
                 AND (?9 IS NULL OR m.received_at < ?9)
                 AND (?10 IS NULL OR EXISTS (
                     SELECT 1 FROM message_mailboxes AS filtered
                     WHERE filtered.message_id = m.message_id
                       AND filtered.mailbox_id = ?10
                 ))
           )
           WHERE rank = 1
             AND (received_at, message_id) < (?4, ?5)
           ORDER BY received_at DESC, message_id DESC
           LIMIT ?2"#,
        params.trash,
        limit,
        unread_only,
        params.after_received_at,
        params.after_message_id,
        params.sender,
        params.recipient,
        params.since,
        params.before,
        params.mailbox
    )
    .fetch_all(reader)
    .await?)
}

/// Walks `messages_by_arrival` in descending arrival order for filter-only queries,
/// stopping as soon as `limit` distinct conversations are found.
async fn arrival_walk_candidate_ids(
    reader: &mut SqliteConnection,
    params: &SearchParams<'_>,
    limit: i64,
) -> Result<Vec<i64>, StoreError> {
    let target = usize::try_from(limit).map_err(|_| StoreError::Corrupt)?;
    let mut seen_threads = HashSet::new();
    let mut winners = Vec::with_capacity(target);
    let (mut cur_ts, mut cur_id) = (params.after_received_at, params.after_message_id);
    let mut batch_size = limit
        .saturating_mul(INITIAL_BATCH_MULTIPLIER)
        .max(INITIAL_BATCH_MIN);
    let max_batch = limit
        .saturating_mul(SECOND_BATCH_MULTIPLIER)
        .max(SECOND_BATCH_MIN);

    loop {
        let batch = arrival_walk_batch(reader, params, cur_ts, cur_id, batch_size).await?;
        let batch_limit = usize::try_from(batch_size).map_err(|_| StoreError::Corrupt)?;
        let exhausted = batch.len() < batch_limit;
        let Some(last) = batch.last() else {
            return Ok(winners);
        };
        let next_cursor = (last.received_at, last.message_id);

        collect_batch_winners(
            reader,
            params,
            batch.into_iter(),
            &mut seen_threads,
            &mut winners,
            target,
        )
        .await?;

        if winners.len() >= target || exhausted {
            return Ok(winners);
        }
        (cur_ts, cur_id) = next_cursor;
        batch_size = max_batch;
    }
}

async fn arrival_walk_batch(
    reader: &mut SqliteConnection,
    params: &SearchParams<'_>,
    cur_ts: i64,
    cur_id: i64,
    batch_size: i64,
) -> Result<Vec<SearchCandidate>, StoreError> {
    let unread_only = i64::from(params.unread_only);
    let attachment = i64::from(params.has_attachment);
    if !params.has_text_filters() {
        Ok(sqlx::query_as!(
            SearchCandidate,
            r#"SELECT m.message_id AS "message_id!", m.thread_id, m.received_at
               FROM messages AS m INDEXED BY messages_by_arrival
               WHERE (m.received_at, m.message_id) < (?1, ?2)
                 AND (?3 = 0 OR m.unread)
                 AND (?4 IS NULL OR m.received_at >= ?4)
                 AND (?5 IS NULL OR m.received_at < ?5)
                 AND EXISTS (SELECT 1 FROM message_mailboxes AS member
                             WHERE member.message_id = m.message_id)
                 AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                 WHERE trashed.message_id = m.message_id
                                   AND trashed.mailbox_id = ?6)
                 AND (?7 IS NULL OR EXISTS (
                     SELECT 1 FROM message_mailboxes AS filtered
                     WHERE filtered.message_id = m.message_id
                       AND filtered.mailbox_id = ?7
                 ))
                 AND (?8 = 0 OR EXISTS (
                     SELECT 1 FROM message_attachments AS attachment
                     WHERE attachment.message_id = m.message_id
                       AND attachment.inline = 0
                 ))
               ORDER BY m.received_at DESC, m.message_id DESC
               LIMIT ?9"#,
            cur_ts,
            cur_id,
            unread_only,
            params.since,
            params.before,
            params.trash,
            params.mailbox,
            attachment,
            batch_size
        )
        .fetch_all(reader)
        .await?)
    } else {
        Ok(sqlx::query_as!(
            SearchCandidate,
            r#"SELECT m.message_id AS "message_id!", m.thread_id, m.received_at
               FROM messages AS m INDEXED BY messages_by_arrival
               WHERE (m.received_at, m.message_id) < (?1, ?2)
                 AND (?3 = 0 OR m.unread)
                 AND (?4 IS NULL OR m.received_at >= ?4)
                 AND (?5 IS NULL OR m.received_at < ?5)
                 AND EXISTS (SELECT 1 FROM message_mailboxes AS member
                             WHERE member.message_id = m.message_id)
                 AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                 WHERE trashed.message_id = m.message_id
                                   AND trashed.mailbox_id = ?6)
                 AND (?7 IS NULL OR EXISTS (
                     SELECT 1 FROM message_mailboxes AS filtered
                     WHERE filtered.message_id = m.message_id
                       AND filtered.mailbox_id = ?7
                 ))
                 AND (?8 = 0 OR EXISTS (
                     SELECT 1 FROM message_attachments AS attachment
                     WHERE attachment.message_id = m.message_id
                       AND attachment.inline = 0
                 ))
                 AND (?9 IS NULL OR instr(lower(m.sender), lower(?9)) > 0)
                 AND (?10 IS NULL OR instr(lower(m.to_recipients), lower(?10)) > 0
                      OR instr(lower(m.cc_recipients), lower(?10)) > 0)
               ORDER BY m.received_at DESC, m.message_id DESC
               LIMIT ?11"#,
            cur_ts,
            cur_id,
            unread_only,
            params.since,
            params.before,
            params.trash,
            params.mailbox,
            attachment,
            params.sender,
            params.recipient,
            batch_size
        )
        .fetch_all(reader)
        .await?)
    }
}

/// Deduplicates validated candidates (in strictly descending arrival order) by
/// `thread_id` and enforces ADR 0013's cursor rule: a thread whose global newest
/// match sits at or newer than the page cursor is excluded rather than repeated
/// under an older matching message.
async fn collect_batch_winners(
    reader: &mut SqliteConnection,
    params: &SearchParams<'_>,
    valid_candidates: impl Iterator<Item = SearchCandidate>,
    seen_threads: &mut HashSet<i64>,
    winners: &mut Vec<i64>,
    target: usize,
) -> Result<(), StoreError> {
    if !params.has_cursor() {
        for candidate in valid_candidates {
            if seen_threads.insert(candidate.thread_id) {
                winners.push(candidate.message_id);
                if winners.len() >= target {
                    break;
                }
            }
        }
        return Ok(());
    }

    let mut unique_in_batch = Vec::new();
    for candidate in valid_candidates {
        if seen_threads.insert(candidate.thread_id) {
            unique_in_batch.push(candidate);
        }
    }

    let mut offset = 0;
    while winners.len() < target && offset < unique_in_batch.len() {
        let remaining = target - winners.len();
        let end = (offset + remaining).min(unique_in_batch.len());
        let slice = &unique_in_batch[offset..end];
        let excluded = threads_with_match_at_or_after_cursor(reader, params, slice).await?;
        for candidate in slice {
            if !excluded.contains(&candidate.thread_id) {
                winners.push(candidate.message_id);
                if winners.len() >= target {
                    break;
                }
            }
        }
        offset = end;
    }
    Ok(())
}

/// Returns the subset of candidate threads that already have a valid matching
/// message at or newer than `(after_received_at, after_message_id)`.
async fn threads_with_match_at_or_after_cursor(
    reader: &mut SqliteConnection,
    params: &SearchParams<'_>,
    candidates: &[SearchCandidate],
) -> Result<HashSet<i64>, StoreError> {
    let thread_ids: Vec<i64> = candidates.iter().map(|c| c.thread_id).collect();
    let threads_json = ids_json(&thread_ids);
    let unread_only = i64::from(params.unread_only);
    let attachment = i64::from(params.has_attachment);

    let siblings = if !params.has_text_filters() {
        sqlx::query_as!(
            SpanningSibling,
            r#"SELECT m.thread_id, m.message_id AS "message_id!"
               FROM json_each(?1) AS t
               JOIN messages AS m INDEXED BY messages_by_thread ON m.thread_id = t.value
               WHERE (m.received_at, m.message_id) >= (?2, ?3)
                 AND (?4 = 0 OR m.unread)
                 AND (?5 IS NULL OR m.received_at >= ?5)
                 AND (?6 IS NULL OR m.received_at < ?6)
                 AND EXISTS (SELECT 1 FROM message_mailboxes AS member
                             WHERE member.message_id = m.message_id)
                 AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                 WHERE trashed.message_id = m.message_id
                                   AND trashed.mailbox_id = ?7)
                 AND (?8 IS NULL OR EXISTS (
                     SELECT 1 FROM message_mailboxes AS filtered
                     WHERE filtered.message_id = m.message_id
                       AND filtered.mailbox_id = ?8
                 ))
                 AND (?9 = 0 OR EXISTS (
                     SELECT 1 FROM message_attachments AS attachment
                     WHERE attachment.message_id = m.message_id
                       AND attachment.inline = 0
                 ))"#,
            threads_json,
            params.after_received_at,
            params.after_message_id,
            unread_only,
            params.since,
            params.before,
            params.trash,
            params.mailbox,
            attachment
        )
        .fetch_all(&mut *reader)
        .await?
    } else {
        sqlx::query_as!(
            SpanningSibling,
            r#"SELECT m.thread_id, m.message_id AS "message_id!"
               FROM json_each(?1) AS t
               JOIN messages AS m INDEXED BY messages_by_thread ON m.thread_id = t.value
               WHERE (m.received_at, m.message_id) >= (?2, ?3)
                 AND (?4 = 0 OR m.unread)
                 AND (?5 IS NULL OR m.received_at >= ?5)
                 AND (?6 IS NULL OR m.received_at < ?6)
                 AND EXISTS (SELECT 1 FROM message_mailboxes AS member
                             WHERE member.message_id = m.message_id)
                 AND NOT EXISTS (SELECT 1 FROM message_mailboxes AS trashed
                                 WHERE trashed.message_id = m.message_id
                                   AND trashed.mailbox_id = ?7)
                 AND (?8 IS NULL OR EXISTS (
                     SELECT 1 FROM message_mailboxes AS filtered
                     WHERE filtered.message_id = m.message_id
                       AND filtered.mailbox_id = ?8
                 ))
                 AND (?9 = 0 OR EXISTS (
                     SELECT 1 FROM message_attachments AS attachment
                     WHERE attachment.message_id = m.message_id
                       AND attachment.inline = 0
                 ))
                 AND (?10 IS NULL OR instr(lower(m.sender), lower(?10)) > 0)
                 AND (?11 IS NULL OR instr(lower(m.to_recipients), lower(?11)) > 0
                      OR instr(lower(m.cc_recipients), lower(?11)) > 0)"#,
            threads_json,
            params.after_received_at,
            params.after_message_id,
            unread_only,
            params.since,
            params.before,
            params.trash,
            params.mailbox,
            attachment,
            params.sender,
            params.recipient
        )
        .fetch_all(&mut *reader)
        .await?
    };

    if siblings.is_empty() {
        return Ok(HashSet::new());
    }
    let Some(expr) = params.expression else {
        return Ok(siblings.into_iter().map(|s| s.thread_id).collect());
    };

    let mut min_id = i64::MAX;
    let mut max_id = i64::MIN;
    let mut sibling_ids = Vec::with_capacity(siblings.len());
    for sibling in &siblings {
        min_id = min_id.min(sibling.message_id);
        max_id = max_id.max(sibling.message_id);
        sibling_ids.push(sibling.message_id);
    }
    let siblings_json = ids_json(&sibling_ids);
    // Unary `+ms.rowid` prevents SQLite from issuing N separate FTS5 `rowid = ?`
    // probes (which reopen prefix cursors per ID) and forces one bounded range scan.
    let matched: HashSet<i64> = sqlx::query_scalar!(
        r#"SELECT ms.rowid AS "message_id!"
           FROM mail_search AS ms
           WHERE ms.mail_search MATCH ?1
             AND ms.rowid >= ?2
             AND ms.rowid <= ?3
             AND (+ms.rowid) IN (SELECT value FROM json_each(?4))"#,
        expr,
        min_id,
        max_id,
        siblings_json
    )
    .fetch_all(reader)
    .await?
    .into_iter()
    .collect();

    Ok(siblings
        .into_iter()
        .filter(|sibling| matched.contains(&sibling.message_id))
        .map(|sibling| sibling.thread_id)
        .collect())
}

/// Hydrates full conversation summary rows for the chosen message IDs only.
async fn hydrate_conversations(
    reader: &mut SqliteConnection,
    winner_ids: &[i64],
) -> Result<Vec<ConversationRow>, StoreError> {
    let json = ids_json(winner_ids);
    Ok(sqlx::query_as!(
        ConversationRow,
        r#"SELECT messages.message_id AS "message_id!", messages.thread_id,
                  messages.received_at, messages.sender_name,
                  messages.sender_address, messages.subject, messages.snippet,
                  messages.body_complete, messages.unread,
                  (SELECT group_concat(mailbox_id) FROM message_mailboxes AS membership
                   WHERE membership.message_id = messages.message_id)
                      AS "mailbox_ids?: String",
                  (SELECT COUNT(*) FROM messages AS sibling
                   WHERE sibling.thread_id = messages.thread_id)
                      AS "message_count!: i64",
                  (SELECT COUNT(*) FROM messages AS sibling
                   WHERE sibling.thread_id = messages.thread_id AND sibling.unread)
                      AS "unread_count!: i64"
           FROM json_each(?1) AS chosen
           JOIN messages ON messages.message_id = chosen.value
           ORDER BY messages.received_at DESC, messages.message_id DESC"#,
        json
    )
    .fetch_all(reader)
    .await?)
}
