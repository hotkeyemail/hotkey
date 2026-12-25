//! Provider counts with the local outbox projected at conversation granularity.
//! Cached in memory: restart/offline falls back to local counts until refreshed.
use super::conversations::Selection;
use super::{AccountStore, StoreError, id_from_column};
use crate::provider::RemoteMailboxCounts;
use crate::{MailboxId, SyncCoverage};

/// A conversation count the provider reported for the one mailbox a list reads.
struct ReportedTotal {
    mailbox_id: i64,
    hide_reminded: bool,
    total: u32,
}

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

    /// The provider's total for the list `selection` describes, with local edits applied
    /// and hidden conversations left out. `None` when local mail gives the total: it is
    /// all downloaded, or the provider reported no count for exactly this list.
    pub(super) async fn provider_total(
        &self,
        selection: &Selection,
        unread: bool,
    ) -> Result<Option<u32>, StoreError> {
        let Some(reported) = self.reported_total(selection, unread)? else {
            return Ok(None);
        };
        if self.sync_coverage().await? == SyncCoverage::Complete {
            return Ok(None);
        }
        self.projected_total(&reported, unread).await
    }

    /// The [`provider_total`](Self::provider_total) of each unread list that has one.
    pub(super) async fn provider_unread_totals(
        &self,
        selections: &[(MailboxId, Selection)],
    ) -> Result<Vec<(MailboxId, u32)>, StoreError> {
        let mut reported = Vec::new();
        for (mailbox, selection) in selections {
            if let Some(total) = self.reported_total(selection, true)? {
                reported.push((*mailbox, total));
            }
        }
        if reported.is_empty() || self.sync_coverage().await? == SyncCoverage::Complete {
            return Ok(Vec::new());
        }
        let mut totals = Vec::with_capacity(reported.len());
        for (mailbox, reported) in reported {
            if let Some(total) = self.projected_total(&reported, true).await? {
                totals.push((mailbox, total));
            }
        }
        Ok(totals)
    }

    /// The count last reported for the mailbox `selection` reads. A provider counts whole
    /// mailboxes, so a merged list or a category within the Inbox has none.
    fn reported_total(
        &self,
        selection: &Selection,
        unread: bool,
    ) -> Result<Option<ReportedTotal>, StoreError> {
        let (mailbox_id, hide_reminded) = match selection {
            Selection::Single {
                mailbox_id,
                hide_reminded,
            } => (*mailbox_id, *hide_reminded),
            Selection::Empty | Selection::Union { .. } | Selection::Category { .. } => {
                return Ok(None);
            }
        };
        let mailbox = MailboxId(id_from_column(mailbox_id)?);
        let counts = self
            .provider_counts
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(&mailbox)
            .copied();
        let total = counts.and_then(|counts| {
            if unread {
                counts.conversations_unread
            } else {
                counts.conversations
            }
        });
        Ok(total.map(|total| ReportedTotal {
            mailbox_id,
            hide_reminded,
            total,
        }))
    }

    async fn projected_total(
        &self,
        reported: &ReportedTotal,
        unread: bool,
    ) -> Result<Option<u32>, StoreError> {
        // Read the named mailbox first. Only edited messages need the outbox
        // baseline, and UNION deduplicates threads across the two confirmed paths.
        // The provider counts reminded conversations, so they stay in `confirmed`.
        let counts: Option<(i64, i64)> = sqlx::query_as(
            "WITH local AS (
                SELECT m.message_id, m.thread_id, m.unread
                FROM message_mailboxes mm JOIN messages m USING (message_id)
                WHERE mm.mailbox_id = ?1
             ), confirmed AS (
                SELECT l.thread_id FROM local l
                WHERE (?2 = 0 OR l.unread = 1)
                  AND NOT EXISTS (SELECT 1 FROM outbox_base b WHERE b.message_id = l.message_id)
                UNION
                SELECT m.thread_id FROM outbox_base_mailboxes bm
                JOIN outbox_base b USING (message_id) JOIN messages m USING (message_id)
                WHERE bm.mailbox_id = ?1 AND (?2 = 0 OR b.unread = 1)
             )
             SELECT (SELECT COUNT(DISTINCT l.thread_id) FROM local l
                     WHERE (?2 = 0 OR l.unread = 1)
                       AND (?3 = 0 OR NOT EXISTS (SELECT 1 FROM reminders r
                                                  WHERE r.thread_id = l.thread_id))),
                    (SELECT COUNT(*) FROM confirmed)
             WHERE EXISTS (SELECT 1 FROM mailboxes WHERE mailbox_id = ?1)",
        )
        .bind(reported.mailbox_id)
        .bind(unread)
        .bind(reported.hide_reminded)
        .fetch_optional(&self.readers)
        .await?;
        counts
            .map(|(listed, confirmed)| {
                u32::try_from(
                    (i64::from(reported.total) + listed - confirmed).clamp(0, i64::from(u32::MAX)),
                )
                .map_err(|_| StoreError::Corrupt)
            })
            .transpose()
    }
}
