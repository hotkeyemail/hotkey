//! Provider-independent desktop alert selection. Initial/history imports never
//! enter the candidate queue; only new incremental messages do.
use crate::{AccountId, Engine, Error, ThreadId};

/// The newest arrival of a claim: enough to word an alert and open its conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingAlert {
    pub thread_id: ThreadId,
    /// The sender's display name, or the address when the message has none.
    pub sender: String,
    pub subject: String,
}

/// Mail one claim consumed. A claim that found nothing is `None`, never a zero count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingAlerts {
    /// At least one. Bounded by the durable candidate queue, so not an exact total.
    pub count: u32,
    pub newest: IncomingAlert,
}

impl Engine {
    /// Claims new, still-unread Inbox arrivals at or after `since` (Unix ms).
    /// Own sent mail, drafts, Spam and Trash are excluded. Claims are durable and
    /// at most once: an OS delivery failure or crash must not replay old alerts.
    /// Call while disabled too, to discard hints instead of building a backlog.
    ///
    /// # Errors
    /// Returns account/storage errors; a failed claim must not produce an alert.
    pub async fn claim_incoming_alerts(
        &self,
        account: AccountId,
        since: i64,
    ) -> Result<Option<IncomingAlerts>, Error> {
        let claimed = self
            .find_account(account)?
            .store_or_unavailable()?
            .claim_incoming_alerts(since)
            .await?;
        let count = u32::try_from(claimed.len()).unwrap_or(u32::MAX);
        Ok(claimed.into_iter().next().map(|newest| IncomingAlerts {
            count,
            newest: IncomingAlert {
                thread_id: ThreadId(newest.thread_id),
                sender: if newest.sender_name.is_empty() {
                    newest.sender_address
                } else {
                    newest.sender_name
                },
                subject: newest.subject,
            },
        }))
    }
}
