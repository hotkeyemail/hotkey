//! Durable, bounded hints for desktop mail alerts. No message content is copied.
use super::{AccountStore, StoreError, WriteTransaction, id_from_column, open_writer};
use sqlx::Connection;

pub(super) async fn record(
    transaction: &mut WriteTransaction<'_>,
    message: i64,
) -> Result<(), StoreError> {
    sqlx::query!(
        "INSERT OR IGNORE INTO incoming_alerts (message_id) VALUES (?)",
        message
    )
    .execute(&mut **transaction)
    .await?;
    // This is a coalesced hint, not an unbounded delivery queue or an exact count.
    sqlx::query!("DELETE FROM incoming_alerts WHERE message_id NOT IN (SELECT message_id FROM incoming_alerts ORDER BY message_id DESC LIMIT 128)")
        .execute(&mut **transaction).await?;
    Ok(())
}

/// What one claim consumed, before the engine shapes it for callers.
pub(crate) struct ClaimedRow {
    pub(crate) thread_id: u32,
    pub(crate) sender_name: String,
    pub(crate) sender_address: String,
    pub(crate) subject: String,
}

impl AccountStore {
    /// Consume hints durably before handing them to an OS that has no delivery
    /// transaction. A crash may omit an alert but never replays a claimed hint.
    /// Returns the eligible arrivals, newest first.
    pub(crate) async fn claim_incoming_alerts(
        &self,
        since: i64,
    ) -> Result<Vec<ClaimedRow>, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let eligible = sqlx::query!(r#"SELECT m.thread_id, m.sender_name, m.sender_address, m.subject
            FROM incoming_alerts a JOIN messages m USING (message_id)
            WHERE m.unread = 1 AND m.received_at >= ?
            AND EXISTS (SELECT 1 FROM message_mailboxes mm JOIN mailboxes b USING (mailbox_id)
                        WHERE mm.message_id = m.message_id AND b.role = 'inbox')
            AND NOT EXISTS (SELECT 1 FROM message_mailboxes mm JOIN mailboxes b USING (mailbox_id)
                            WHERE mm.message_id = m.message_id AND b.role IN ('sent', 'drafts', 'trash', 'spam'))
            ORDER BY m.received_at DESC, m.message_id DESC"#, since)
            .fetch_all(&mut *transaction)
            .await?;
        sqlx::query!("DELETE FROM incoming_alerts")
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        eligible
            .into_iter()
            .map(|row| {
                Ok(ClaimedRow {
                    thread_id: id_from_column(row.thread_id)?,
                    sender_name: row.sender_name,
                    sender_address: row.sender_address,
                    subject: row.subject,
                })
            })
            .collect()
    }
}
