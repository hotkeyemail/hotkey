//! Durable, bounded hints for desktop mail alerts. No message content is copied.
use super::{AccountStore, StoreError, WriteTransaction, open_writer};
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

impl AccountStore {
    /// Consume hints durably before handing them to an OS that has no delivery
    /// transaction. A crash may omit an alert but never replays a claimed hint.
    pub(crate) async fn claim_incoming_alerts(&self, since: i64) -> Result<bool, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let eligible: bool = sqlx::query_scalar!(r#"SELECT EXISTS(
            SELECT 1 FROM incoming_alerts a JOIN messages m USING (message_id)
            WHERE m.unread = 1 AND m.received_at >= ?
            AND EXISTS (SELECT 1 FROM message_mailboxes mm JOIN mailboxes b USING (mailbox_id)
                        WHERE mm.message_id = m.message_id AND b.role = 'inbox')
            AND NOT EXISTS (SELECT 1 FROM message_mailboxes mm JOIN mailboxes b USING (mailbox_id)
                            WHERE mm.message_id = m.message_id AND b.role IN ('sent', 'drafts', 'trash', 'spam'))
        ) AS "eligible!: bool""#, since).fetch_one(&mut *transaction).await?;
        sqlx::query!("DELETE FROM incoming_alerts")
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(eligible)
    }
}
