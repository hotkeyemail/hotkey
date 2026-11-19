//! Provider-independent desktop alert selection. Initial/history imports never
//! enter the candidate queue; only new incremental messages do.
use crate::{AccountId, Engine, Error};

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
    ) -> Result<bool, Error> {
        Ok(self
            .find_account(account)?
            .store_or_unavailable()?
            .claim_incoming_alerts(since)
            .await?)
    }
}
