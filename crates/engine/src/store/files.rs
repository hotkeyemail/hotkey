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
    /// The source could not be read, or the disk refused the write.
    Storage,
    /// The thing the file was for no longer exists (a draft that was discarded).
    Gone,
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
        /// Whether this counts as an edit the provider must be sent. Not when the
        /// file came from the provider's own copy of the draft.
        edit: bool,
    },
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

    /// Stores `source` (at most `limit` bytes) and links it, atomically with respect
    /// to eviction and the sweep. Returns the stored file.
    pub(crate) async fn store_file(
        &self,
        source: FileSource,
        limit: u64,
        link: Link<'_>,
        now: i64,
    ) -> Result<StoredFile, FileFailure> {
        let _gate = self.file_gate.lock().await;
        let store = self.file_store().map_err(|_| FileFailure::Storage)?;
        let stored = publish(store, source, limit).await?;
        match self.link_file(&stored, &link, now).await {
            Ok(true) => {
                self.notify_change();
                Ok(stored)
            }
            Ok(false) => Err(FileFailure::Gone),
            Err(_) => Err(FileFailure::Storage),
        }
    }

    /// Records the file and its first reference in one transaction. `false` when the
    /// thing it was for no longer exists; nothing is recorded then.
    async fn link_file(
        &self,
        stored: &StoredFile,
        link: &Link<'_>,
        now: i64,
    ) -> Result<bool, StoreError> {
        let size = i64::try_from(stored.size).map_err(|_| StoreError::Corrupt)?;
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let linked = match link {
            Link::Received { attachment_id } => {
                sqlx::query!(
                    "INSERT INTO attachment_files (file_hash, size, last_access) VALUES (?, ?, ?)
                     ON CONFLICT (file_hash) DO UPDATE SET last_access = excluded.last_access",
                    stored.hash,
                    size,
                    now
                )
                .execute(&mut *transaction)
                .await?;
                let updated = sqlx::query!(
                    "UPDATE message_attachments SET file_hash = ? WHERE attachment_id = ?",
                    stored.hash,
                    attachment_id
                )
                .execute(&mut *transaction)
                .await?;
                updated.rows_affected() > 0
            }
            Link::Draft {
                draft_id,
                file_name,
                content_type,
                edit,
            } => {
                let edit = i64::from(*edit);
                let edited = sqlx::query!(
                    "UPDATE drafts SET version = version + ?, updated_at = ? WHERE draft_id = ?",
                    edit,
                    now,
                    draft_id
                )
                .execute(&mut *transaction)
                .await?;
                if edited.rows_affected() == 0 {
                    false
                } else {
                    sqlx::query!(
                        "INSERT INTO attachment_files (file_hash, size, last_access)
                         VALUES (?, ?, ?)
                         ON CONFLICT (file_hash) DO UPDATE SET last_access = excluded.last_access",
                        stored.hash,
                        size,
                        now
                    )
                    .execute(&mut *transaction)
                    .await?;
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
                    .await?;
                    true
                }
            }
        };
        if linked {
            transaction.commit().await?;
        }
        Ok(linked)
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
        let intact = store.is_intact(hash, u64::try_from(size).map_err(|_| StoreError::Corrupt)?);
        let Ok(file) = store.open_file(hash) else {
            return Ok(None);
        };
        if !intact {
            return Ok(None);
        }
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
        let _gate = self.file_gate.lock().await;
        let store = self.file_store()?;
        let spare = spare.unwrap_or_default();
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        // Unreferenced files first (nothing wants them), then the least recently used.
        let candidates = sqlx::query!(
            r#"SELECT file_hash AS "file_hash!", size,
                      EXISTS (SELECT 1 FROM message_attachments AS received
                              WHERE received.file_hash = file.file_hash) AS "referenced!: bool"
               FROM attachment_files AS file
               WHERE NOT EXISTS (SELECT 1 FROM message_attachments AS received
                                 WHERE received.file_hash = file.file_hash AND received.keep_offline = 1)
                 AND NOT EXISTS (SELECT 1 FROM draft_attachments AS draft
                                 WHERE draft.file_hash = file.file_hash)
                 AND NOT EXISTS (SELECT 1 FROM outgoing_attachments AS unsent
                                 WHERE unsent.file_hash = file.file_hash)
               ORDER BY EXISTS (SELECT 1 FROM message_attachments AS received
                                WHERE received.file_hash = file.file_hash),
                        last_access, file_hash"#
        )
        .fetch_all(&mut *transaction)
        .await?;
        let mut total: i64 = candidates.iter().map(|candidate| candidate.size).sum();
        // Protected files do not count against the budget: it limits the cache of
        // downloads that may be dropped.
        let budget = i64::try_from(budget).unwrap_or(i64::MAX);
        let mut removed = Vec::new();
        for candidate in candidates {
            // The spared file counts toward the total but is never removed.
            if candidate.file_hash == spare {
                continue;
            }
            // A file nothing refers to any more (its draft was discarded, its
            // message deleted) goes whatever the budget; the rest go oldest first
            // until what remains fits.
            if candidate.referenced && total <= budget {
                break;
            }
            sqlx::query!(
                "UPDATE message_attachments SET file_hash = NULL WHERE file_hash = ?",
                candidate.file_hash
            )
            .execute(&mut *transaction)
            .await?;
            sqlx::query!(
                "DELETE FROM attachment_files WHERE file_hash = ?",
                candidate.file_hash
            )
            .execute(&mut *transaction)
            .await?;
            total -= candidate.size;
            removed.push(candidate);
        }
        transaction.commit().await?;
        // The rows are gone before the files, so a crash in between leaves orphans
        // for the sweep, never a row without a file.
        let mut bytes = 0_u64;
        for candidate in &removed {
            let _ = store.remove(&candidate.file_hash);
            bytes = bytes.saturating_add(u64::try_from(candidate.size).unwrap_or(0));
        }
        if !removed.is_empty() {
            self.notify_change();
        }
        Ok(Evicted {
            files: u32::try_from(removed.len()).unwrap_or(u32::MAX),
            bytes,
        })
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

    /// Removes one file from a draft, as one more edit of it unless `edit` is false
    /// (the provider's own copy no longer has it). `false` when the draft or the
    /// attachment is gone.
    pub(crate) async fn remove_draft_file(
        &self,
        draft_id: i64,
        draft_attachment_id: i64,
        edit: bool,
        now: i64,
    ) -> Result<bool, StoreError> {
        let edit = i64::from(edit);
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
            "UPDATE drafts SET version = version + ?, updated_at = ? WHERE draft_id = ?",
            edit,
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
            (u64::try_from(bytes.len()).ok() == Some(size)).then_some(bytes)
        })
        .await
        .map_err(|_| StoreError::Unavailable)?;
        Ok(read)
    }

    /// Marks a draft as edited without changing its text, so it is pushed again.
    pub(crate) async fn mark_draft_edited(
        &self,
        draft_id: i64,
        now: i64,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        sqlx::query!(
            "UPDATE drafts SET version = version + 1, updated_at = ? WHERE draft_id = ?",
            now,
            draft_id
        )
        .execute(open_writer(&mut guard)?)
        .await?;
        self.notify_change();
        Ok(())
    }

    /// Reconciles the file store with the database: deletes files no row refers to
    /// (a crash between writing a file and recording it) and forgets rows whose file
    /// is gone or has the wrong size, so a received attachment downloads again.
    ///
    /// A draft's or queued message's file that went missing is not forgotten: the
    /// row stays so sending that message fails loudly instead of sending without it.
    pub(crate) async fn sweep_files(&self) -> Result<SweepReport, StoreError> {
        let _gate = self.file_gate.lock().await;
        let store = self.file_store()?;
        let rows = sqlx::query!(r#"SELECT file_hash AS "file_hash!", size FROM attachment_files"#)
            .fetch_all(&self.readers)
            .await?;
        let known: HashSet<String> = rows.iter().map(|row| row.file_hash.clone()).collect();
        let mut report = SweepReport::default();
        let swept = {
            let known = known.clone();
            let files = Arc::clone(&store);
            tokio::task::spawn_blocking(move || files.sweep(&known))
                .await
                .map_err(|_| StoreError::Unavailable)?
                .map_err(|_| StoreError::Unavailable)?
        };
        report.orphan_files = swept.orphans;
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        for row in rows {
            let size = u64::try_from(row.size).map_err(|_| StoreError::Corrupt)?;
            if store.is_intact(&row.file_hash, size) {
                continue;
            }
            let held = sqlx::query_scalar!(
                r#"SELECT (EXISTS (SELECT 1 FROM draft_attachments WHERE file_hash = ?1)
                        OR EXISTS (SELECT 1 FROM outgoing_attachments WHERE file_hash = ?1))
                       AS "held!: bool""#,
                row.file_hash
            )
            .fetch_one(&mut *writer)
            .await?;
            if held {
                continue;
            }
            sqlx::query!(
                "UPDATE message_attachments SET file_hash = NULL, keep_offline = 0
                 WHERE file_hash = ?",
                row.file_hash
            )
            .execute(&mut *writer)
            .await?;
            sqlx::query!(
                "DELETE FROM attachment_files WHERE file_hash = ?",
                row.file_hash
            )
            .execute(&mut *writer)
            .await?;
            report.forgotten_rows += 1;
        }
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
) -> Result<StoredFile, FileFailure> {
    tokio::task::spawn_blocking(move || {
        let outcome = match source {
            FileSource::Bytes(bytes) => store.publish(Cursor::new(bytes), limit),
            FileSource::Path(path) => match File::open(path) {
                Ok(file) => store.publish(file, limit),
                Err(_) => Err(FileError::Io),
            },
        };
        outcome.map_err(|error| match error {
            FileError::TooLarge => FileFailure::TooLarge,
            FileError::Io => FileFailure::Storage,
        })
    })
    .await
    .map_err(|_| FileFailure::Storage)?
}
