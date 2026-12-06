//! Attachment files: which are stored, who refers to them, and which may go.
//!
//! The bytes live in a [`FileStore`]; the database says what each file is for. Every
//! operation that changes both holds `file_gate`, so a file is never deleted between
//! being written and being recorded, and eviction and the startup sweep cannot race
//! a download. The order for a new file is: write it durably, then record it and its
//! first reference in one transaction.
use std::collections::HashSet;
use std::fs::File;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;

use sqlx::Connection;

use super::{AccountStore, StoreError, open_writer};
use crate::file_store::{FileError, FileStore, StoredFile};
use crate::{MAX_DRAFT_ATTACHMENT_COUNT, MAX_DRAFT_ATTACHMENTS_TOTAL_BYTES};

/// Where the bytes of a new file come from.
pub(crate) enum FileSource {
    Bytes(Vec<u8>),
    /// A file on this device, read in chunks and never held in memory whole.
    Path(PathBuf),
}

/// Why a file could not be stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileFailure {
    TooLarge,
    DraftLimit,
    /// The source could not be read, or the disk refused the write.
    Storage,
    /// The thing the file was for no longer exists (a draft that was discarded).
    Gone,
}

impl From<StoreError> for FileFailure {
    fn from(_: StoreError) -> Self {
        Self::Storage
    }
}

impl From<sqlx::Error> for FileFailure {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}

/// What a new file is attached to.
pub(crate) enum Link<'a> {
    /// The downloaded bytes of a received attachment.
    Received { attachment_id: i64 },
    /// A file attached to a draft.
    Draft {
        draft_id: i64,
        file_name: &'a str,
        content_type: &'a str,
    },
}

pub(super) struct StagedDraftFile {
    file: StoredFile,
    file_name: String,
    content_type: String,
}

pub(super) async fn link_draft_files(
    tx: &mut super::WriteTransaction<'_>,
    draft_id: i64,
    files: &[StagedDraftFile],
    now: i64,
) -> Result<(), StoreError> {
    for staged in files {
        record_attachment_file(tx, &staged.file, now).await?;
        sqlx::query(
            "INSERT INTO draft_attachments (draft_id, file_hash, file_name, content_type, size)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(draft_id)
        .bind(&staged.file.hash)
        .bind(&staged.file_name)
        .bind(&staged.content_type)
        .bind(i64::try_from(staged.file.size).map_err(|_| StoreError::Corrupt)?)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn record_attachment_file(
    tx: &mut super::WriteTransaction<'_>,
    stored: &StoredFile,
    now: i64,
) -> Result<(), StoreError> {
    let size = i64::try_from(stored.size).map_err(|_| StoreError::Corrupt)?;
    sqlx::query!(
        "INSERT INTO attachment_files (file_hash, size, last_access) VALUES (?, ?, ?)
         ON CONFLICT (file_hash) DO UPDATE SET last_access = excluded.last_access",
        stored.hash,
        size,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// A received attachment with what a download needs.
pub(crate) struct ReceivedTarget {
    pub attachment_id: i64,
    pub message_id: i64,
    pub part: i64,
    pub file_name: String,
    pub content_type: String,
    pub size: i64,
    pub file_hash: Option<String>,
    /// The server copy to fetch from, when the provider still lists one.
    pub scope: Option<String>,
    pub reference: Option<String>,
}

/// A file attached to a draft or a queued message.
#[derive(Clone)]
pub(crate) struct AttachedFile {
    /// The row's own ID for a draft attachment.
    pub id: i64,
    pub file_hash: String,
    pub file_name: String,
    pub content_type: String,
    pub size: i64,
}

/// Eviction's result: files whose rows were removed and are being deleted.
pub(crate) struct Evicted {
    pub files: u32,
    pub bytes: u64,
}

/// What the startup sweep did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SweepReport {
    /// Files on disk that no row referred to, deleted.
    pub orphan_files: u32,
    /// Rows whose file was missing or damaged, forgotten so the bytes download again.
    pub forgotten_rows: u32,
}

impl AccountStore {
    fn file_store(&self) -> Result<Arc<FileStore>, StoreError> {
        self.files.clone().ok_or(StoreError::Unavailable)
    }

    /// Publishes and links the file, returning its bytes' identity and the ID of
    /// the exact attachment row written by this call.
    pub(crate) async fn store_file(
        &self,
        source: FileSource,
        limit: u64,
        link: Link<'_>,
        now: i64,
    ) -> Result<(StoredFile, i64), FileFailure> {
        let gate = Arc::clone(&self.file_gate).lock_owned().await;
        if self.writer.lock().await.is_none() {
            return Err(FileFailure::Storage);
        }
        let store = self.file_store().map_err(|_| FileFailure::Storage)?;
        let (_gate, stored) = publish(store, source, limit, gate).await?;
        let attachment_id = self.link_file(&stored, &link, now).await?;
        self.notify_change();
        Ok((stored, attachment_id))
    }

    /// Records the file and its reference in one transaction. Draft limits use
    /// the stored size and the current rows, even if other callers edit the draft
    /// while this file is being copied.
    async fn link_file(
        &self,
        stored: &StoredFile,
        link: &Link<'_>,
        now: i64,
    ) -> Result<i64, FileFailure> {
        let size = i64::try_from(stored.size).map_err(|_| StoreError::Corrupt)?;
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        record_attachment_file(&mut transaction, stored, now).await?;

        let id = match *link {
            Link::Received { attachment_id } => {
                let updated = sqlx::query!(
                    "UPDATE message_attachments SET file_hash = ? WHERE attachment_id = ?",
                    stored.hash,
                    attachment_id
                )
                .execute(&mut *transaction)
                .await?;
                if updated.rows_affected() == 0 {
                    return Err(FileFailure::Gone);
                }
                attachment_id
            }
            Link::Draft {
                draft_id,
                file_name,
                content_type,
            } => {
                let (count, total): (i64, i64) = sqlx::query_as(
                        "SELECT COUNT(*), COALESCE(SUM(size), 0) FROM draft_attachments WHERE draft_id = ?",
                    )
                    .bind(draft_id)
                    .fetch_one(&mut *transaction)
                    .await?;
                if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_DRAFT_ATTACHMENT_COUNT
                    || u64::try_from(total)
                        .unwrap_or(u64::MAX)
                        .saturating_add(stored.size)
                        > MAX_DRAFT_ATTACHMENTS_TOTAL_BYTES
                {
                    return Err(FileFailure::DraftLimit);
                }
                let edited = sqlx::query!(
                    "UPDATE drafts SET version = version + 1, updated_at = ? WHERE draft_id = ?",
                    now,
                    draft_id
                )
                .execute(&mut *transaction)
                .await?;
                if edited.rows_affected() == 0 {
                    return Err(FileFailure::Gone);
                }
                sqlx::query!(
                    "INSERT INTO draft_attachments
                         (draft_id, file_hash, file_name, content_type, size)
                     VALUES (?, ?, ?, ?, ?)",
                    draft_id,
                    stored.hash,
                    file_name,
                    content_type,
                    size
                )
                .execute(&mut *transaction)
                .await?
                .last_insert_rowid()
            }
        };
        transaction.commit().await?;
        Ok(id)
    }

    /// Makes every provider attachment durable before recording any part of the
    /// draft. Keep the returned gate until the draft transaction commits.
    pub(super) async fn stage_draft_files(
        &self,
        files: Vec<crate::attachments::LoadedAttachment>,
    ) -> Result<(tokio::sync::OwnedMutexGuard<()>, Vec<StagedDraftFile>), StoreError> {
        let gate = Arc::clone(&self.file_gate).lock_owned().await;
        if self.writer.lock().await.is_none() {
            return Err(StoreError::Unavailable);
        }
        if files.is_empty() {
            return Ok((gate, Vec::new()));
        }
        let store = self.file_store()?;
        tokio::task::spawn_blocking(move || {
            let staged = files
                .into_iter()
                .map(|file| {
                    let stored = store
                        .publish(Cursor::new(file.bytes), crate::MAX_DRAFT_ATTACHMENT_BYTES)
                        .map_err(|_| StoreError::Unavailable)?;
                    Ok(StagedDraftFile {
                        file: stored,
                        file_name: file.file_name,
                        content_type: file.content_type,
                    })
                })
                .collect::<Result<Vec<_>, StoreError>>()?;
            Ok((gate, staged))
        })
        .await
        .map_err(|_| StoreError::Unavailable)?
    }

    /// A received attachment with its download state and server copy.
    pub(crate) async fn received_target(
        &self,
        attachment_id: i64,
    ) -> Result<Option<ReceivedTarget>, StoreError> {
        let row = sqlx::query!(
            r#"SELECT attachment.attachment_id AS "attachment_id!", attachment.message_id,
                      attachment.part, attachment.file_name, attachment.content_type,
                      attachment.size, attachment.file_hash,
                      (SELECT scope FROM message_locations AS location
                       WHERE location.message_id = attachment.message_id
                         AND location.remote_missing = 0
                       ORDER BY location.scope, location.reference LIMIT 1) AS scope,
                      (SELECT reference FROM message_locations AS location
                       WHERE location.message_id = attachment.message_id
                         AND location.remote_missing = 0
                       ORDER BY location.scope, location.reference LIMIT 1) AS reference
               FROM message_attachments AS attachment
               WHERE attachment.attachment_id = ?"#,
            attachment_id
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(row.map(|row| ReceivedTarget {
            attachment_id: row.attachment_id,
            message_id: row.message_id,
            part: row.part,
            file_name: row.file_name,
            content_type: row.content_type,
            size: row.size,
            file_hash: row.file_hash,
            scope: row.scope,
            reference: row.reference,
        }))
    }

    /// The path of a stored file if it is on disk with the recorded size, and notes
    /// that it was used. `None` when it is missing or damaged.
    pub(crate) async fn open_stored_file(
        &self,
        hash: &str,
        now: i64,
    ) -> Result<Option<File>, StoreError> {
        let _gate = self.file_gate.lock().await;
        let store = self.file_store()?;
        let size = sqlx::query_scalar!(
            "SELECT size FROM attachment_files WHERE file_hash = ?",
            hash
        )
        .fetch_optional(&self.readers)
        .await?;
        let Some(size) = size else {
            return Ok(None);
        };
        let expected = u64::try_from(size).map_err(|_| StoreError::Corrupt)?;
        let owned_hash = hash.to_owned();
        let opened =
            tokio::task::spawn_blocking(move || store.open_verified(&owned_hash, expected))
                .await
                .map_err(|_| StoreError::Unavailable)?;
        let Some(file) = opened else {
            return Ok(None);
        };
        let mut guard = self.writer.lock().await;
        sqlx::query!(
            "UPDATE attachment_files SET last_access = ? WHERE file_hash = ?",
            now,
            hash
        )
        .execute(open_writer(&mut guard)?)
        .await?;
        Ok(Some(file))
    }

    /// Whether the person asked to keep this received attachment offline.
    pub(crate) async fn set_keep_offline(
        &self,
        attachment_id: i64,
        keep: bool,
    ) -> Result<bool, StoreError> {
        let keep = i64::from(keep);
        let mut guard = self.writer.lock().await;
        let updated = sqlx::query!(
            "UPDATE message_attachments SET keep_offline = ?
             WHERE attachment_id = ? AND (? = 0 OR file_hash IS NOT NULL)",
            keep,
            attachment_id,
            keep
        )
        .execute(open_writer(&mut guard)?)
        .await?;
        if updated.rows_affected() > 0 {
            self.notify_change();
        }
        Ok(updated.rows_affected() > 0)
    }

    /// Removes the least recently used unprotected files until what remains fits in
    /// `budget` bytes, never touching a file that is kept offline, attached to a
    /// draft, or part of an unsent message. `spare` is a file that must stay (the
    /// one just downloaded).
    pub(crate) async fn evict_to_budget(
        &self,
        budget: u64,
        spare: Option<&str>,
    ) -> Result<Evicted, StoreError> {
        let gate = Arc::clone(&self.file_gate).lock_owned().await;
        let store = self.file_store()?;
        let spare = spare.unwrap_or_default();
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let eligible = "WITH eligible AS (
            SELECT file_hash, size, last_access,
                   EXISTS (SELECT 1 FROM message_attachments AS received
                           WHERE received.file_hash = file.file_hash) AS referenced
            FROM attachment_files AS file
            WHERE NOT EXISTS (SELECT 1 FROM message_attachments AS received
                              WHERE received.file_hash = file.file_hash AND received.keep_offline = 1)
              AND NOT EXISTS (SELECT 1 FROM draft_attachments AS draft
                              WHERE draft.file_hash = file.file_hash)
              AND NOT EXISTS (SELECT 1 FROM outgoing_attachments AS unsent
                              WHERE unsent.file_hash = file.file_hash)
        )";
        let (mut total, has_orphans): (i64, bool) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{eligible} SELECT COALESCE(SUM(size), 0),
                               COALESCE(MAX(NOT referenced AND file_hash <> ?), 0)
                        FROM eligible"
        )))
        .bind(spare)
        .fetch_one(&mut *transaction)
        .await?;
        let budget = i64::try_from(budget).unwrap_or(i64::MAX);
        if !has_orphans && total <= budget {
            transaction.commit().await?;
            return Ok(Evicted { files: 0, bytes: 0 });
        }

        const BATCH_SIZE: usize = 128;
        let batch_query = format!(
            "{eligible} SELECT file_hash, size, referenced FROM eligible
                        WHERE file_hash <> ? AND (NOT referenced OR ?)
                        ORDER BY referenced, last_access, file_hash
                        LIMIT ?"
        );
        let mut removed = Vec::new();
        loop {
            let candidates: Vec<(String, i64, bool)> =
                sqlx::query_as(sqlx::AssertSqlSafe(batch_query.as_str()))
                    .bind(spare)
                    .bind(total > budget)
                    .bind(BATCH_SIZE as i64)
                    .fetch_all(&mut *transaction)
                    .await?;
            let full_batch = candidates.len() == BATCH_SIZE;
            let mut reached_budget = false;
            for (file_hash, size, referenced) in candidates {
                if referenced && total <= budget {
                    reached_budget = true;
                    break;
                }
                sqlx::query!(
                    "UPDATE message_attachments SET file_hash = NULL WHERE file_hash = ?",
                    file_hash
                )
                .execute(&mut *transaction)
                .await?;
                sqlx::query!(
                    "DELETE FROM attachment_files WHERE file_hash = ?",
                    file_hash
                )
                .execute(&mut *transaction)
                .await?;
                total -= size;
                removed.push((file_hash, size));
            }
            if reached_budget || !full_batch {
                break;
            }
        }
        transaction.commit().await?;
        drop(guard);
        if removed.is_empty() {
            return Ok(Evicted { files: 0, bytes: 0 });
        }
        self.notify_change();
        // The rows are gone before the files. Keep the file gate with deletion
        // even if the caller stops waiting, so a concurrent copy stays safe.
        tokio::task::spawn_blocking(move || {
            let _gate = gate;
            let mut bytes = 0_u64;
            for (hash, size) in &removed {
                let _ = store.remove(hash);
                bytes = bytes.saturating_add(u64::try_from(*size).unwrap_or(0));
            }
            Evicted {
                files: u32::try_from(removed.len()).unwrap_or(u32::MAX),
                bytes,
            }
        })
        .await
        .map_err(|_| StoreError::Unavailable)
    }

    /// The files attached to a draft, in the order they were attached.
    pub(crate) async fn draft_files(&self, draft_id: i64) -> Result<Vec<AttachedFile>, StoreError> {
        Ok(sqlx::query_as!(
            AttachedFile,
            r#"SELECT draft_attachment_id AS "id!", file_hash, file_name, content_type, size
               FROM draft_attachments WHERE draft_id = ? ORDER BY draft_attachment_id"#,
            draft_id
        )
        .fetch_all(&self.readers)
        .await?)
    }

    /// Removes one file as a draft edit. Returns false if it was already gone.
    pub(crate) async fn remove_draft_file(
        &self,
        draft_id: i64,
        draft_attachment_id: i64,
        now: i64,
    ) -> Result<bool, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let removed = sqlx::query!(
            "DELETE FROM draft_attachments WHERE draft_attachment_id = ? AND draft_id = ?",
            draft_attachment_id,
            draft_id
        )
        .execute(&mut *transaction)
        .await?;
        if removed.rows_affected() == 0 {
            return Ok(false);
        }
        sqlx::query!(
            "UPDATE drafts SET version = version + 1, updated_at = ? WHERE draft_id = ?",
            now,
            draft_id
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        self.notify_change();
        Ok(true)
    }

    /// The bytes of a stored file with exactly `size` bytes, or `None` when it is
    /// missing or damaged. For files that are protected from eviction (a draft's or
    /// an unsent message's), which cannot be deleted while this reads.
    pub(crate) async fn read_file_bytes(
        &self,
        hash: &str,
        size: u64,
    ) -> Result<Option<Vec<u8>>, StoreError> {
        use std::io::Read;
        let store = self.file_store()?;
        let hash = hash.to_owned();
        let read = tokio::task::spawn_blocking(move || {
            if !store.is_intact(&hash, size) {
                return None;
            }
            let mut bytes = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
            store
                .open_file(&hash)
                .ok()?
                .take(size.saturating_add(1))
                .read_to_end(&mut bytes)
                .ok()?;
            (u64::try_from(bytes.len()).ok() == Some(size)
                && crate::file_store::has_content_hash(&bytes, &hash))
            .then_some(bytes)
        })
        .await
        .map_err(|_| StoreError::Unavailable)?;
        Ok(read)
    }

    /// Reconciles the file store with the database: deletes files no row refers to
    /// (a crash between writing a file and recording it) and forgets rows whose file
    /// is gone or has the wrong size, so a received attachment downloads again.
    ///
    /// A draft's or queued message's file that went missing is not forgotten: the
    /// row stays so sending that message fails loudly instead of sending without it.
    pub(crate) async fn sweep_files(&self) -> Result<SweepReport, StoreError> {
        let gate = Arc::clone(&self.file_gate).lock_owned().await;
        let store = self.file_store()?;
        let rows = sqlx::query!(r#"SELECT file_hash AS "file_hash!", size FROM attachment_files"#)
            .fetch_all(&self.readers)
            .await?;
        let (_gate, swept, missing) = tokio::task::spawn_blocking(move || {
            let known: HashSet<String> = rows.iter().map(|row| row.file_hash.clone()).collect();
            let swept = store.sweep(&known).map_err(|_| StoreError::Unavailable)?;
            let mut missing = Vec::new();
            for row in rows {
                let size = u64::try_from(row.size).map_err(|_| StoreError::Corrupt)?;
                if !store.is_intact(&row.file_hash, size) {
                    missing.push(row.file_hash);
                }
            }
            Ok::<_, StoreError>((gate, swept, missing))
        })
        .await
        .map_err(|_| StoreError::Unavailable)??;
        let mut report = SweepReport {
            orphan_files: swept.orphans,
            forgotten_rows: 0,
        };
        if missing.is_empty() {
            return Ok(report);
        }
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        for file_hash in missing {
            let held = sqlx::query_scalar!(
                r#"SELECT (EXISTS (SELECT 1 FROM draft_attachments WHERE file_hash = ?1)
                        OR EXISTS (SELECT 1 FROM outgoing_attachments WHERE file_hash = ?1))
                       AS "held!: bool""#,
                file_hash
            )
            .fetch_one(&mut *transaction)
            .await?;
            if held {
                continue;
            }
            sqlx::query!(
                "UPDATE message_attachments SET file_hash = NULL, keep_offline = 0
                 WHERE file_hash = ?",
                file_hash
            )
            .execute(&mut *transaction)
            .await?;
            sqlx::query!(
                "DELETE FROM attachment_files WHERE file_hash = ?",
                file_hash
            )
            .execute(&mut *transaction)
            .await?;
            report.forgotten_rows += 1;
        }
        transaction.commit().await?;
        if report.forgotten_rows > 0 {
            self.notify_change();
        }
        Ok(report)
    }
}

/// Writes `source` into `store` on a blocking thread.
async fn publish(
    store: Arc<FileStore>,
    source: FileSource,
    limit: u64,
    gate: tokio::sync::OwnedMutexGuard<()>,
) -> Result<(tokio::sync::OwnedMutexGuard<()>, StoredFile), FileFailure> {
    // The gate stays with the copy if its caller is cancelled, so a sweep or
    // account removal cannot race the blocking worker.
    tokio::task::spawn_blocking(move || {
        let outcome = match source {
            FileSource::Bytes(bytes) => store.publish(Cursor::new(bytes), limit),
            FileSource::Path(path) => match File::open(path) {
                Ok(file) => store.publish(file, limit),
                Err(_) => Err(FileError::Io),
            },
        };
        outcome
            .map(|stored| (gate, stored))
            .map_err(|error| match error {
                FileError::TooLarge => FileFailure::TooLarge,
                FileError::Io => FileFailure::Storage,
            })
    })
    .await
    .map_err(|_| FileFailure::Storage)?
}
