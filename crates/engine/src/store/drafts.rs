//! Drafts: what the person is writing. A draft is saved here before the
//! interface is told it is saved; the provider's copy follows later.
//!
//! A draft's `version` counts local edits and `pushed_version` is the edit the
//! provider last received, so the draft is in step with the provider exactly when
//! they are equal, and an edit made while a push is in flight is never lost.
use std::collections::BTreeSet;

use sqlx::Connection;

use super::outgoing::StoredDraft;
use super::{AccountStore, StoreError, open_writer};

/// Where a draft belongs in a conversation. Empty for a new conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DraftThreading {
    /// The replied-to message's identifier, without angle brackets.
    pub in_reply_to_id: Option<String>,
    /// The thread's identifiers separated by spaces, oldest first.
    pub references: String,
    /// The provider's thread to file the draft in.
    pub thread_ref: Option<String>,
}

/// A stored draft with everything needed to push or send it.
pub(crate) struct DraftRecord {
    pub draft_id: i64,
    pub rfc_message_id: String,
    pub draft: StoredDraft,
    pub threading: DraftThreading,
    pub updated_at: i64,
    pub version: i64,
    pub pushed_version: i64,
    pub remote_ref: Option<String>,
    pub remote_revision: Option<String>,
}

impl DraftRecord {
    pub(crate) fn is_in_step_with_provider(&self) -> bool {
        self.version == self.pushed_version
    }
}

/// A draft in a list.
pub(crate) struct DraftSummary {
    pub draft_id: i64,
    pub subject: String,
    pub to_text: String,
    pub updated_at: i64,
    pub in_step_with_provider: bool,
    pub has_provider_copy: bool,
}

/// A draft that has a copy on the provider.
pub(crate) struct LinkedDraft {
    pub draft_id: i64,
    pub remote_ref: String,
    pub remote_revision: Option<String>,
    pub version: i64,
    pub in_step_with_provider: bool,
}

/// A draft that came from the provider, or replaces the local one after an edit
/// made elsewhere.
pub(crate) struct ImportedDraft<'a> {
    pub rfc_message_id: &'a str,
    pub draft: &'a StoredDraft,
    pub threading: &'a DraftThreading,
    pub remote_ref: &'a str,
    pub remote_revision: &'a str,
}

struct DraftRow {
    draft_id: i64,
    rfc_message_id: String,
    to_text: String,
    cc_text: String,
    bcc_text: String,
    subject: String,
    body: String,
    body_html_v1: Option<String>,
    reply_to_message: Option<i64>,
    in_reply_to_id: Option<String>,
    references_text: String,
    thread_ref: Option<String>,
    updated_at: i64,
    version: i64,
    pushed_version: i64,
    remote_ref: Option<String>,
    remote_revision: Option<String>,
}

impl From<DraftRow> for DraftRecord {
    fn from(row: DraftRow) -> Self {
        Self {
            draft_id: row.draft_id,
            rfc_message_id: row.rfc_message_id,
            draft: StoredDraft {
                to: row.to_text,
                cc: row.cc_text,
                bcc: row.bcc_text,
                subject: row.subject,
                body: row.body,
                body_html_v1: row.body_html_v1,
                reply_to_message: row.reply_to_message,
            },
            threading: DraftThreading {
                in_reply_to_id: row.in_reply_to_id,
                references: row.references_text,
                thread_ref: row.thread_ref,
            },
            updated_at: row.updated_at,
            version: row.version,
            pushed_version: row.pushed_version,
            remote_ref: row.remote_ref,
            remote_revision: row.remote_revision,
        }
    }
}

impl AccountStore {
    /// Stores a new draft and returns its ID.
    pub(crate) async fn create_draft(
        &self,
        rfc_message_id: &str,
        draft: &StoredDraft,
        threading: &DraftThreading,
        now: i64,
    ) -> Result<i64, StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let id = sqlx::query_scalar!(
            r#"INSERT INTO drafts
                   (rfc_message_id, to_text, cc_text, bcc_text, subject, body, body_html_v1,
                    reply_to_message, in_reply_to_id, references_text, thread_ref,
                    created_at, updated_at)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
               RETURNING draft_id AS "draft_id!""#,
            rfc_message_id,
            draft.to,
            draft.cc,
            draft.bcc,
            draft.subject,
            draft.body,
            draft.body_html_v1,
            draft.reply_to_message,
            threading.in_reply_to_id,
            threading.references,
            threading.thread_ref,
            now,
            now
        )
        .fetch_one(writer)
        .await?;
        self.notify_change();
        Ok(id)
    }

    /// Replaces a draft's content as one more edit. `threading` is `None` to keep
    /// the stored threading. `false` when the draft no longer exists (it was sent
    /// or discarded).
    pub(crate) async fn update_draft(
        &self,
        id: i64,
        draft: &StoredDraft,
        threading: Option<&DraftThreading>,
        now: i64,
    ) -> Result<bool, StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let (replace_threading, in_reply_to_id, references, thread_ref) = match threading {
            Some(threading) => (
                1_i64,
                threading.in_reply_to_id.as_deref(),
                threading.references.as_str(),
                threading.thread_ref.as_deref(),
            ),
            None => (0, None, "", None),
        };
        let updated = sqlx::query!(
            "UPDATE drafts
             SET to_text = ?, cc_text = ?, bcc_text = ?, subject = ?, body = ?, body_html_v1 = ?,
                 reply_to_message = ?, updated_at = ?, version = version + 1,
                 in_reply_to_id = CASE WHEN ? THEN ? ELSE in_reply_to_id END,
                 references_text = CASE WHEN ? THEN ? ELSE references_text END,
                 thread_ref = CASE WHEN ? THEN ? ELSE thread_ref END
             WHERE draft_id = ?",
            draft.to,
            draft.cc,
            draft.bcc,
            draft.subject,
            draft.body,
            draft.body_html_v1,
            draft.reply_to_message,
            now,
            replace_threading,
            in_reply_to_id,
            replace_threading,
            references,
            replace_threading,
            thread_ref,
            id
        )
        .execute(writer)
        .await?;
        let updated = updated.rows_affected() > 0;
        if updated {
            self.notify_change();
        }
        Ok(updated)
    }

    pub(crate) async fn draft_record(&self, id: i64) -> Result<Option<DraftRecord>, StoreError> {
        let row = sqlx::query_as!(
            DraftRow,
            r#"SELECT draft_id AS "draft_id!", rfc_message_id, to_text, cc_text, bcc_text,
                      subject, body, body_html_v1, reply_to_message, in_reply_to_id, references_text,
                      thread_ref, updated_at, version, pushed_version, remote_ref,
                      remote_revision
               FROM drafts WHERE draft_id = ?"#,
            id
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(row.map(DraftRecord::from))
    }

    /// Drafts, most recently edited first.
    pub(crate) async fn draft_summaries(&self) -> Result<Vec<DraftSummary>, StoreError> {
        Ok(sqlx::query_as!(
            DraftSummary,
            r#"SELECT draft_id AS "draft_id!", subject, to_text, updated_at,
                      (version = pushed_version) AS "in_step_with_provider!: bool",
                      (remote_ref IS NOT NULL) AS "has_provider_copy!: bool"
               FROM drafts ORDER BY updated_at DESC, draft_id DESC"#
        )
        .fetch_all(&self.readers)
        .await?)
    }

    /// Removes a draft, and has the provider's copy deleted too. `false` when the
    /// draft no longer exists.
    pub(crate) async fn discard_draft(&self, id: i64) -> Result<bool, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let removed = sqlx::query_scalar!(
            r#"DELETE FROM drafts WHERE draft_id = ?
               RETURNING remote_ref AS "remote_ref?""#,
            id
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(remote_ref) = removed else {
            return Ok(false);
        };
        if let Some(remote_ref) = remote_ref {
            sqlx::query!(
                "INSERT OR IGNORE INTO draft_deletions (remote_ref) VALUES (?)",
                remote_ref
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        self.notify_change();
        Ok(true)
    }

    /// Drafts that are ahead of the provider and have been left alone for
    /// `idle_ms`, oldest edit first.
    pub(crate) async fn drafts_to_push(
        &self,
        now: i64,
        idle_ms: i64,
    ) -> Result<Vec<DraftRecord>, StoreError> {
        let edited_before = now.saturating_sub(idle_ms);
        let rows = sqlx::query_as!(
            DraftRow,
            r#"SELECT draft_id AS "draft_id!", rfc_message_id, to_text, cc_text, bcc_text,
                      subject, body, body_html_v1, reply_to_message, in_reply_to_id, references_text,
                      thread_ref, updated_at, version, pushed_version, remote_ref,
                      remote_revision
               FROM drafts
               WHERE version <> pushed_version AND updated_at <= ?
               ORDER BY updated_at, draft_id"#,
            edited_before
        )
        .fetch_all(&self.readers)
        .await?;
        Ok(rows.into_iter().map(DraftRecord::from).collect())
    }

    /// When the earliest draft that is ahead of the provider was last edited.
    pub(crate) async fn earliest_unpushed_edit(&self) -> Result<Option<i64>, StoreError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT MIN(updated_at) AS "edited?: i64" FROM drafts
               WHERE version <> pushed_version"#
        )
        .fetch_one(&self.readers)
        .await?)
    }

    /// Records that the provider now holds `version` of the draft.
    pub(crate) async fn record_draft_push(
        &self,
        id: i64,
        version: i64,
        remote_ref: &str,
        remote_revision: &str,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let recorded = sqlx::query!(
            "UPDATE drafts SET pushed_version = ?, remote_ref = ?, remote_revision = ?
             WHERE draft_id = ?",
            version,
            remote_ref,
            remote_revision,
            id
        )
        .execute(&mut *transaction)
        .await?;
        if recorded.rows_affected() == 0 {
            // The draft was sent or discarded while the push was in flight, so the
            // provider holds a copy nobody owns. Delete it, unless it is the copy
            // of a message waiting to be sent, which an undo would take back.
            sqlx::query!(
                "INSERT OR IGNORE INTO draft_deletions (remote_ref)
                 SELECT ? WHERE NOT EXISTS
                     (SELECT 1 FROM outgoing_messages WHERE draft_remote_ref = ?)",
                remote_ref,
                remote_ref
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }

    /// Forgets the provider's copy, which is gone: the draft is pushed as new next.
    pub(crate) async fn forget_provider_copy(&self, id: i64) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        sqlx::query!(
            "UPDATE drafts SET remote_ref = NULL, remote_revision = NULL, pushed_version = 0
             WHERE draft_id = ?",
            id
        )
        .execute(writer)
        .await?;
        self.notify_change();
        Ok(())
    }

    /// Links a draft the provider already holds, found by its `Message-ID`: it was
    /// stored just before a crash kept the engine from recording it.
    pub(crate) async fn link_provider_copy(
        &self,
        id: i64,
        remote_ref: &str,
        remote_revision: &str,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        // pushed_version stays behind: the local text, not this copy, is what counts.
        sqlx::query!(
            "UPDATE drafts SET remote_ref = ?, remote_revision = ?
             WHERE draft_id = ? AND remote_ref IS NULL",
            remote_ref,
            remote_revision,
            id
        )
        .execute(writer)
        .await?;
        Ok(())
    }

    /// The local draft with this `Message-ID`, and whether it has a provider copy.
    pub(crate) async fn draft_by_message_id(
        &self,
        rfc_message_id: &str,
    ) -> Result<Option<(i64, bool)>, StoreError> {
        let row = sqlx::query!(
            r#"SELECT draft_id AS "draft_id!", (remote_ref IS NOT NULL) AS "linked!: bool"
               FROM drafts WHERE rfc_message_id = ?"#,
            rfc_message_id
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(row.map(|row| (row.draft_id, row.linked)))
    }

    /// Drafts that have a provider copy.
    pub(crate) async fn linked_drafts(&self) -> Result<Vec<LinkedDraft>, StoreError> {
        Ok(sqlx::query_as!(
            LinkedDraft,
            r#"SELECT draft_id AS "draft_id!", remote_ref AS "remote_ref!", remote_revision,
                      version, (version = pushed_version) AS "in_step_with_provider!: bool"
               FROM drafts WHERE remote_ref IS NOT NULL"#
        )
        .fetch_all(&self.readers)
        .await?)
    }

    /// Provider drafts that must not be imported: being deleted, or the copy of a
    /// draft that is being sent.
    pub(crate) async fn blocked_remote_drafts(&self) -> Result<BTreeSet<String>, StoreError> {
        let deleted =
            sqlx::query_scalar!(r#"SELECT remote_ref AS "remote_ref!" FROM draft_deletions"#)
                .fetch_all(&self.readers)
                .await?;
        let being_sent = sqlx::query_scalar!(
            r#"SELECT draft_remote_ref AS "draft_remote_ref!" FROM outgoing_messages
               WHERE draft_remote_ref IS NOT NULL"#
        )
        .fetch_all(&self.readers)
        .await?;
        Ok(deleted.into_iter().chain(being_sent).collect())
    }

    /// Stores a draft that came from the provider, already in step with it.
    pub(crate) async fn import_draft(
        &self,
        imported: &ImportedDraft<'_>,
        files: Vec<crate::attachments::LoadedAttachment>,
        now: i64,
    ) -> Result<(), StoreError> {
        let (_files, staged) = self.stage_draft_files(files).await?;
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let id = insert_imported(&mut transaction, imported, now).await?;
        super::files::link_draft_files(&mut transaction, id, &staged, now).await?;
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }

    /// The provider's copy of a draft changed elsewhere and the local one was not
    /// edited meanwhile: the provider's text and attachments replace it together.
    /// Skipped when it was edited after all.
    pub(crate) async fn replace_from_provider(
        &self,
        id: i64,
        seen_version: i64,
        imported: &ImportedDraft<'_>,
        files: Vec<crate::attachments::LoadedAttachment>,
        now: i64,
    ) -> Result<(), StoreError> {
        let (_files, staged) = self.stage_draft_files(files).await?;
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let replaced = sqlx::query!(
            "UPDATE drafts
             SET to_text = ?, cc_text = ?, bcc_text = ?, subject = ?, body = ?, body_html_v1 = ?,
                 in_reply_to_id = ?, references_text = ?, thread_ref = ?,
                 updated_at = ?, version = version + 1, pushed_version = version + 1,
                 remote_revision = ?
             WHERE draft_id = ? AND version = ? AND pushed_version = version",
            imported.draft.to,
            imported.draft.cc,
            imported.draft.bcc,
            imported.draft.subject,
            imported.draft.body,
            imported.draft.body_html_v1,
            imported.threading.in_reply_to_id,
            imported.threading.references,
            imported.threading.thread_ref,
            now,
            imported.remote_revision,
            id,
            seen_version
        )
        .execute(&mut *transaction)
        .await?;
        if replaced.rows_affected() == 0 {
            return Ok(());
        }
        sqlx::query("DELETE FROM draft_attachments WHERE draft_id = ?")
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        super::files::link_draft_files(&mut transaction, id, &staged, now).await?;
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }

    /// Both copies of a draft were edited: keep both. The provider's version
    /// becomes a draft of its own and keeps the provider's copy; the local one is
    /// pushed as a new draft.
    pub(crate) async fn keep_both(
        &self,
        id: i64,
        imported: &ImportedDraft<'_>,
        files: Vec<crate::attachments::LoadedAttachment>,
        now: i64,
    ) -> Result<(), StoreError> {
        let (_files, staged) = self.stage_draft_files(files).await?;
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        // The provider copy belongs to one draft; a concurrent discard or send
        // takes precedence over importing a copy we read before it.
        let unlinked = sqlx::query!(
            "UPDATE drafts SET remote_ref = NULL, remote_revision = NULL, pushed_version = 0
             WHERE draft_id = ? AND remote_ref = ?",
            id,
            imported.remote_ref
        )
        .execute(&mut *transaction)
        .await?;
        if unlinked.rows_affected() == 0 {
            return Ok(());
        }
        let kept = insert_imported(&mut transaction, imported, now).await?;
        super::files::link_draft_files(&mut transaction, kept, &staged, now).await?;
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }

    /// Removes a draft that was deleted elsewhere, unless it was edited since.
    pub(crate) async fn remove_draft_deleted_elsewhere(
        &self,
        id: i64,
        seen_version: i64,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        let removed = sqlx::query!(
            "DELETE FROM drafts WHERE draft_id = ? AND version = ? AND pushed_version = version",
            id,
            seen_version
        )
        .execute(writer)
        .await?;
        if removed.rows_affected() > 0 {
            self.notify_change();
        }
        Ok(())
    }

    /// Provider drafts waiting to be deleted.
    pub(crate) async fn pending_draft_deletions(&self) -> Result<Vec<String>, StoreError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT remote_ref AS "remote_ref!" FROM draft_deletions ORDER BY remote_ref"#
        )
        .fetch_all(&self.readers)
        .await?)
    }

    pub(crate) async fn finish_draft_deletion(&self, remote_ref: &str) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        sqlx::query!(
            "DELETE FROM draft_deletions WHERE remote_ref = ?",
            remote_ref
        )
        .execute(writer)
        .await?;
        Ok(())
    }

    /// Drafts the provider does not hold as written: removing the account would
    /// lose them.
    pub(crate) async fn unsynced_draft_count(&self) -> Result<u32, StoreError> {
        let count = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "count!: i64" FROM drafts WHERE version <> pushed_version"#
        )
        .fetch_one(&self.readers)
        .await?;
        u32::try_from(count).map_err(|_| StoreError::Corrupt)
    }
}

async fn insert_imported(
    transaction: &mut super::WriteTransaction<'_>,
    imported: &ImportedDraft<'_>,
    now: i64,
) -> Result<i64, StoreError> {
    let draft = imported.draft;
    let threading = imported.threading;
    Ok(sqlx::query_scalar!(
        r#"INSERT INTO drafts
               (rfc_message_id, to_text, cc_text, bcc_text, subject, body, body_html_v1,
                reply_to_message, in_reply_to_id, references_text, thread_ref,
                created_at, updated_at, version, pushed_version, remote_ref, remote_revision)
           VALUES (?, ?, ?, ?, ?, ?, ?, NULL, ?, ?, ?, ?, ?, 1, 1, ?, ?)
           RETURNING draft_id AS "draft_id!""#,
        imported.rfc_message_id,
        draft.to,
        draft.cc,
        draft.bcc,
        draft.subject,
        draft.body,
        draft.body_html_v1,
        threading.in_reply_to_id,
        threading.references,
        threading.thread_ref,
        now,
        now,
        imported.remote_ref,
        imported.remote_revision
    )
    .fetch_one(&mut **transaction)
    .await?)
}
