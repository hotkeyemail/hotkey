use super::{AccountStore, StoreError};
use crate::recipients::Exchange;

impl AccountStore {
    /// The people on the newest `limit` messages outside Spam, Trash and drafts.
    pub(crate) async fn exchanges(&self, limit: i64) -> Result<Vec<Exchange>, StoreError> {
        let rows: Vec<(String, String, String, String, i64, bool)> = sqlx::query_as(
            "SELECT m.sender_name, m.sender_address, m.to_recipients, m.cc_recipients,
                    m.received_at,
                    EXISTS (SELECT 1 FROM message_mailboxes AS member
                            JOIN mailboxes AS box ON box.mailbox_id = member.mailbox_id
                            WHERE member.message_id = m.message_id AND box.role = 'sent')
             FROM messages AS m
             WHERE NOT EXISTS (SELECT 1 FROM message_mailboxes AS member
                               JOIN mailboxes AS box ON box.mailbox_id = member.mailbox_id
                               WHERE member.message_id = m.message_id
                                 AND box.role IN ('spam', 'trash', 'drafts'))
             ORDER BY m.received_at DESC, m.message_id DESC
             LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.readers)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(sender_name, sender_address, to, cc, received_at, sent)| Exchange {
                    sender_name,
                    sender_address,
                    to,
                    cc,
                    received_at,
                    sent,
                },
            )
            .collect())
    }
}
