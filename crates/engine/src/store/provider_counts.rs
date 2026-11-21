//! Provider counts with the local outbox projected at conversation granularity.
//! Cached in memory: restart/offline falls back to local counts until refreshed.
use super::{AccountStore, StoreError, mailboxes::role_mailboxes};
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
        let previous = self
            .provider_counts
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(mailbox, counts);
        // A repeat of the same count does not invalidate the client.
        if previous != Some(counts) {
            self.notify_change();
        }
    }
    /// Provider totals for unread sidebar rows while local history is incomplete.
    pub(crate) async fn provider_unread_conversations(
        &self,
    ) -> Result<Vec<(MailboxId, u32)>, StoreError> {
        let cached: Vec<_> = self
            .provider_counts
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .filter_map(|(&mailbox, counts)| {
                counts.conversations_unread.map(|total| (mailbox, total))
            })
            .collect();
        if cached.is_empty() || self.sync_coverage().await? == SyncCoverage::Complete {
            return Ok(Vec::new());
        }
        let roles = {
            let mut reader = self.readers.acquire().await?;
            role_mailboxes(&mut reader).await?
        };
        let mut projected = Vec::with_capacity(cached.len());
        for (mailbox, total) in cached {
            // A provider's ordinary Starred count does not describe the union with
            // colored stars. Keep the local distinct count, as conversation lists do.
            if roles.starred == Some(mailbox) && !roles.colored_stars.is_empty() {
                continue;
            }
            if let Some(count) = self.projected_count(mailbox, true, total).await? {
                projected.push((mailbox, count));
            }
        }
        Ok(projected)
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
        self.projected_count(mailbox, unread, total).await
    }

    async fn projected_count(
        &self,
        mailbox: MailboxId,
        unread: bool,
        total: u32,
    ) -> Result<Option<u32>, StoreError> {
        // Read the named mailbox first. Only edited messages need the outbox
        // baseline, and UNION deduplicates threads across the two confirmed paths.
        let counts: Option<(i64, i64)> = sqlx::query_as(
            "WITH visible AS (
                SELECT m.message_id, m.thread_id, m.unread
                FROM message_mailboxes mm JOIN messages m USING (message_id)
                WHERE mm.mailbox_id = ?1
             ), confirmed AS (
                SELECT v.thread_id FROM visible v
                WHERE (?2 = 0 OR v.unread = 1)
                  AND NOT EXISTS (SELECT 1 FROM outbox_base b WHERE b.message_id = v.message_id)
                UNION
                SELECT m.thread_id FROM outbox_base_mailboxes bm
                JOIN outbox_base b USING (message_id) JOIN messages m USING (message_id)
                WHERE bm.mailbox_id = ?1 AND (?2 = 0 OR b.unread = 1)
             )
             SELECT (SELECT COUNT(DISTINCT thread_id) FROM visible WHERE ?2 = 0 OR unread = 1),
                    (SELECT COUNT(*) FROM confirmed)
             WHERE EXISTS (SELECT 1 FROM mailboxes WHERE mailbox_id = ?1)",
        )
        .bind(i64::from(mailbox.0))
        .bind(unread)
        .fetch_optional(&self.readers)
        .await?;
        counts
            .map(|(visible, confirmed)| {
                u32::try_from(
                    (i64::from(total) + visible - confirmed).clamp(0, i64::from(u32::MAX)),
                )
                .map_err(|_| StoreError::Corrupt)
            })
            .transpose()
    }
}
