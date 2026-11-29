use sqlx::Connection;

use super::{AccountStore, StoreError, open_writer};
use crate::ThreadId;
use crate::intent::{Intent, Reading};

pub(crate) struct NewestMessage {
    pub(crate) message: i64,
    pub(crate) subject: String,
    pub(crate) body: String,
    pub(crate) complete: bool,
}

impl AccountStore {
    pub(crate) async fn newest_complete_message(
        &self,
        thread: ThreadId,
    ) -> Result<Option<NewestMessage>, StoreError> {
        let thread_id = i64::from(thread.0);
        let row = sqlx::query!(
            r#"SELECT message_id AS "message_id!", subject, body, body_complete FROM messages
               WHERE thread_id = ?
               ORDER BY received_at DESC, message_id DESC LIMIT 1"#,
            thread_id
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(row.map(|row| NewestMessage {
            message: row.message_id,
            subject: row.subject,
            body: row.body,
            complete: row.body_complete == 1,
        }))
    }

    pub(crate) async fn stored_reading(
        &self,
        message: i64,
        task_version: u32,
        fingerprint: &str,
    ) -> Result<Option<Reading>, StoreError> {
        let version = i64::from(task_version);
        let row = sqlx::query!(
            "SELECT intent, phrase FROM message_intents
             WHERE message_id = ? AND task_version = ? AND fingerprint = ?",
            message,
            version,
            fingerprint
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(row.and_then(|row| {
            Some(Reading {
                intent: Intent::from_column(&row.intent)?,
                phrase: row.phrase,
            })
        }))
    }

    pub(crate) async fn record_reading(
        &self,
        message: i64,
        task_version: u32,
        fingerprint: &str,
        reading: &Reading,
    ) -> Result<(), StoreError> {
        let version = i64::from(task_version);
        let intent = reading.intent.as_column();
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let exists = sqlx::query_scalar!(
            "SELECT message_id FROM messages WHERE message_id = ?",
            message
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if exists.is_some() {
            sqlx::query!(
                "INSERT INTO message_intents (message_id, task_version, fingerprint, intent, phrase)
                 VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT (message_id) DO UPDATE SET
                     task_version = excluded.task_version,
                     fingerprint = excluded.fingerprint,
                     intent = excluded.intent,
                     phrase = excluded.phrase",
                message,
                version,
                fingerprint,
                intent,
                reading.phrase
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) async fn has_readings(&self) -> Result<bool, StoreError> {
        let found = sqlx::query_scalar!("SELECT message_id FROM message_intents LIMIT 1")
            .fetch_optional(&self.readers)
            .await?;
        Ok(found.is_some())
    }

    pub(crate) async fn purge_readings(&self) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        sqlx::query!("DELETE FROM message_intents")
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) fn announce_readings(&self) {
        self.notify_change();
    }
}
