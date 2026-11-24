use super::{AccountStore, StoreError, WriteTransaction, open_writer};
use crate::ThreadId;
use crate::signals::{EXTRACTOR_VERSION, Signal, SignalKind, extract};
use sqlx::Connection;

pub(super) async fn record(
    transaction: &mut WriteTransaction<'_>,
    message: i64,
    signals: &[Signal],
) -> Result<(), StoreError> {
    let version = i64::from(EXTRACTOR_VERSION);
    sqlx::query!("DELETE FROM message_signals WHERE message_id = ?", message)
        .execute(&mut **transaction)
        .await?;
    sqlx::query!(
        "INSERT INTO message_signal_runs (message_id, extractor_version) VALUES (?, ?)
         ON CONFLICT (message_id) DO UPDATE SET extractor_version = excluded.extractor_version",
        message,
        version
    )
    .execute(&mut **transaction)
    .await?;
    for (ordinal, signal) in signals.iter().enumerate() {
        let ordinal = i64::try_from(ordinal).map_err(|_| StoreError::Unavailable)?;
        let kind = signal.kind.as_column();
        let confidence = i64::from(signal.confidence);
        sqlx::query!(
            "INSERT INTO message_signals (message_id, ordinal, kind, value, evidence, confidence)
             VALUES (?, ?, ?, ?, ?, ?)",
            message,
            ordinal,
            kind,
            signal.value,
            signal.evidence,
            confidence
        )
        .execute(&mut **transaction)
        .await?;
    }
    Ok(())
}

impl AccountStore {
    pub(crate) async fn thread_signals(&self, thread: ThreadId) -> Result<Vec<Signal>, StoreError> {
        let thread_id = i64::from(thread.0);
        let version = i64::from(EXTRACTOR_VERSION);
        let rows = sqlx::query!(
            "SELECT kind, value, evidence, confidence FROM message_signals
             WHERE message_id = (SELECT message_id FROM messages WHERE thread_id = ?
                                 ORDER BY received_at DESC, message_id DESC LIMIT 1)
               AND EXISTS (SELECT 1 FROM message_signal_runs
                           WHERE message_signal_runs.message_id = message_signals.message_id
                             AND extractor_version = ?)
             ORDER BY confidence DESC, ordinal",
            thread_id,
            version
        )
        .fetch_all(&self.readers)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                Some(Signal {
                    kind: SignalKind::from_column(&row.kind)?,
                    value: row.value,
                    evidence: row.evidence,
                    confidence: u8::try_from(row.confidence).ok()?,
                })
            })
            .collect())
    }

    pub(crate) async fn backfill_signals(
        &self,
        before: i64,
        limit: u32,
    ) -> Result<Option<i64>, StoreError> {
        let version = i64::from(EXTRACTOR_VERSION);
        let rows = sqlx::query!(
            r#"SELECT messages.message_id AS "message_id!", messages.subject, messages.body
               FROM messages
               LEFT JOIN message_signal_runs ON message_signal_runs.message_id = messages.message_id
               WHERE messages.message_id < ? AND messages.body_complete = 1
                 AND (message_signal_runs.message_id IS NULL
                      OR message_signal_runs.extractor_version < ?)
               ORDER BY messages.message_id DESC LIMIT ?"#,
            before,
            version,
            limit
        )
        .fetch_all(&self.readers)
        .await?;
        let Some(oldest) = rows.last().map(|row| row.message_id) else {
            return Ok(None);
        };
        let analyzed: Vec<(i64, Vec<Signal>)> = rows
            .iter()
            .map(|row| (row.message_id, extract(&row.subject, &row.body)))
            .collect();
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        for (message, signals) in &analyzed {
            let exists = sqlx::query_scalar!(
                "SELECT message_id FROM messages WHERE message_id = ?",
                message
            )
            .fetch_optional(&mut *transaction)
            .await?;
            if exists.is_some() {
                record(&mut transaction, *message, signals).await?;
            }
        }
        transaction.commit().await?;
        let full = u32::try_from(rows.len()).is_ok_and(|count| count >= limit);
        Ok(full.then_some(oldest))
    }
}
