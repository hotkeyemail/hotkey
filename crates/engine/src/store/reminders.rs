use sqlx::{Connection, SqliteConnection};

use super::conversations::{ConversationRecord, conversation_record_of_thread};
use super::{AccountStore, StoreError, open_writer};
use crate::{Error, ThreadId};

pub(crate) struct ReminderRecord {
    pub(crate) due_at: i64,
    pub(crate) conversation: ConversationRecord,
}

/// The reminders that were asked for, and how many match in the whole account.
pub(crate) struct ReminderSlice {
    pub(crate) records: Vec<ReminderRecord>,
    pub(crate) total: u32,
}

impl AccountStore {
    pub(crate) async fn set_reminder(
        &self,
        thread: ThreadId,
        due_at: i64,
        now: i64,
    ) -> Result<Option<i64>, Error> {
        let thread_id = i64::from(thread.0);
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let exists = sqlx::query_scalar!(
            "SELECT thread_id FROM messages WHERE thread_id = ? LIMIT 1",
            thread_id
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if exists.is_none() {
            return Err(Error::MessageNotFound);
        }
        let previous = sqlx::query_scalar!(
            "SELECT due_at FROM reminders WHERE thread_id = ?",
            thread_id
        )
        .fetch_optional(&mut *transaction)
        .await?;
        sqlx::query!(
            "INSERT INTO reminders (thread_id, due_at, created_at) VALUES (?, ?, ?)
             ON CONFLICT (thread_id) DO UPDATE
             SET due_at = excluded.due_at, created_at = excluded.created_at",
            thread_id,
            due_at,
            now
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query("UPDATE reminders SET alerted_at = NULL WHERE thread_id = ?")
            .bind(thread_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        self.notify_change();
        Ok(previous)
    }

    pub(crate) async fn claim_due_reminders(&self, now: i64) -> Result<u32, StoreError> {
        let mut guard = self.writer.lock().await;
        let claimed: Vec<i64> = sqlx::query_scalar(
            "UPDATE reminders SET alerted_at = ?1
             WHERE due_at <= ?1 AND alerted_at IS NULL
               AND EXISTS (SELECT 1 FROM messages WHERE messages.thread_id = reminders.thread_id)
             RETURNING thread_id",
        )
        .bind(now)
        .fetch_all(open_writer(&mut guard)?)
        .await?;
        if !claimed.is_empty() {
            self.notify_change();
        }
        Ok(u32::try_from(claimed.len()).unwrap_or(u32::MAX))
    }

    pub(crate) async fn clear_reminder(&self, thread: ThreadId) -> Result<Option<i64>, StoreError> {
        let thread_id = i64::from(thread.0);
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let previous = sqlx::query_scalar!(
            "SELECT due_at FROM reminders WHERE thread_id = ?",
            thread_id
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if previous.is_some() {
            sqlx::query!("DELETE FROM reminders WHERE thread_id = ?", thread_id)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        if previous.is_some() {
            self.notify_change();
        }
        Ok(previous)
    }

    pub(crate) async fn reminder_count(
        &self,
        due_by: Option<i64>,
        unread_only: bool,
    ) -> Result<u32, StoreError> {
        let mut reader = self.readers.acquire().await?;
        count_reminders(&mut reader, due_by, unread_only).await
    }

    /// Up to `limit` matching reminders, soonest first, and how many match, from one
    /// snapshot.
    pub(crate) async fn reminders(
        &self,
        due_by: Option<i64>,
        unread_only: bool,
        limit: i64,
    ) -> Result<ReminderSlice, StoreError> {
        let mut reader = self.readers.begin().await?;
        let rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT thread_id, due_at FROM reminders
             WHERE (?1 IS NULL OR due_at <= ?1)
               AND EXISTS (SELECT 1 FROM messages WHERE messages.thread_id = reminders.thread_id)
               AND (NOT ?2 OR EXISTS
                   (SELECT 1 FROM messages
                    WHERE messages.thread_id = reminders.thread_id AND messages.unread))
             ORDER BY due_at, thread_id LIMIT ?3",
        )
        .bind(due_by)
        .bind(unread_only)
        .bind(limit)
        .fetch_all(&mut *reader)
        .await?;
        let roles = super::mailboxes::role_mailboxes(&mut reader).await?;
        let mut records = Vec::with_capacity(rows.len());
        for (thread_id, due_at) in rows {
            if let Some(conversation) =
                conversation_record_of_thread(&mut reader, thread_id, &roles).await?
            {
                records.push(ReminderRecord {
                    due_at,
                    conversation,
                });
            }
        }
        let total = count_reminders(&mut reader, due_by, unread_only).await?;
        reader.commit().await?;
        Ok(ReminderSlice { records, total })
    }
}

async fn count_reminders(
    reader: &mut SqliteConnection,
    due_by: Option<i64>,
    unread_only: bool,
) -> Result<u32, StoreError> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reminders
         WHERE (?1 IS NULL OR due_at <= ?1)
           AND EXISTS (SELECT 1 FROM messages WHERE messages.thread_id = reminders.thread_id)
           AND (NOT ?2 OR EXISTS
               (SELECT 1 FROM messages
                WHERE messages.thread_id = reminders.thread_id AND messages.unread))",
    )
    .bind(due_by)
    .bind(unread_only)
    .fetch_one(reader)
    .await?;
    u32::try_from(count).map_err(|_| StoreError::Corrupt)
}
