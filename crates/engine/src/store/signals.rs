use super::{AccountStore, StoreError, WriteTransaction};
use crate::ThreadId;
use crate::signals::{EXTRACTOR_VERSION, Signal, SignalKind};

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
}
