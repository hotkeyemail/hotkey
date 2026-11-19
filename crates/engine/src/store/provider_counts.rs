//! Provider counts with the local outbox projected at conversation granularity.
//! Cached in memory: restart/offline falls back to local counts until refreshed.
use super::{AccountStore, StoreError};
use crate::provider::RemoteMailboxCounts;
use crate::{MailboxId, SyncCoverage};
impl AccountStore {
    pub(crate) fn clear_provider_counts(&self) {
        let had_counts = {
            let mut counts = self
                .provider_counts
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let had_counts = !counts.is_empty();
            counts.clear();
            had_counts
        };
        if had_counts {
            self.notify_change();
        }
    }
    pub(crate) fn set_provider_counts(&self, mailbox: MailboxId, counts: RemoteMailboxCounts) {
        self.provider_counts
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(mailbox, counts);
        // Provider-only changes must invalidate lists/sidebar queries too. The
        // callback runs after releasing the cache lock.
        self.notify_change();
    }
    pub(crate) async fn provider_conversations(
        &self,
        mailbox: MailboxId,
        unread: bool,
    ) -> Result<Option<u32>, StoreError> {
        let counts = self
            .provider_counts
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&mailbox)
            .copied();
        let Some(counts) = counts else {
            return Ok(None);
        };
        let total = if unread {
            counts.conversations_unread
        } else {
            counts.conversations
        };
        let Some(total) = total else {
            return Ok(None);
        };
        if self.sync_coverage().await? == SyncCoverage::Complete {
            return Ok(None);
        }
        // Confirmed membership comes from the outbox baseline for edited messages.
        // Count distinct threads so archiving one of several copies does not
        // incorrectly remove the conversation from the count.
        let (visible, confirmed): (i64, i64) = sqlx::query_as(
            "SELECT
              (SELECT COUNT(DISTINCT m.thread_id) FROM messages m
               JOIN message_mailboxes mm USING (message_id)
               WHERE mm.mailbox_id = ?1 AND (?2 = 0 OR m.unread = 1)),
              (SELECT COUNT(DISTINCT m.thread_id) FROM messages m
               LEFT JOIN outbox_base b USING (message_id)
               WHERE (?2 = 0 OR COALESCE(b.unread, m.unread) = 1) AND
                ((b.message_id IS NULL AND EXISTS (SELECT 1 FROM message_mailboxes mm WHERE mm.message_id = m.message_id AND mm.mailbox_id = ?1)) OR
                 (b.message_id IS NOT NULL AND EXISTS (SELECT 1 FROM outbox_base_mailboxes bm WHERE bm.message_id = m.message_id AND bm.mailbox_id = ?1))))"
        ).bind(i64::from(mailbox.0)).bind(unread).fetch_one(&self.readers).await?;
        Ok(Some(
            u32::try_from((i64::from(total) + visible - confirmed).clamp(0, i64::from(u32::MAX)))
                .map_err(|_| StoreError::Corrupt)?,
        ))
    }
}
