//! Durable organizing operations and the worker's provider boundary.
use crate::{
    AccountId, Engine, Error, MessageId,
    organize::MembershipModel,
    provider::{ApplyResult, MailProvider, ProviderError},
    store::AccountStore,
    sync::SyncFailure,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperationId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationState {
    Queued,
    Synced,
    Failed,
    /// Reserved for delivery operations that cannot be safely replayed.
    Uncertain,
    Obsolete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationKind {
    MailboxChange,
    MarkRead,
    MarkUnread,
}

/// Contains message content, so it deliberately has no Debug implementation.
pub struct OutboxEntry {
    pub id: OperationId,
    pub message_id: MessageId,
    pub state: OperationState,
    pub can_undo: bool,
    pub subject: String,
    pub kind: OperationKind,
}

pub struct OutboxPage {
    pub entries: Vec<OutboxEntry>,
    pub older: Option<OperationId>,
}

impl Engine {
    /// Returns the newest operations for an account before the optional cursor.
    ///
    /// # Errors
    /// Returns an error when the account or its storage is unavailable.
    pub async fn outbox(
        &self,
        account: AccountId,
        before: Option<OperationId>,
    ) -> Result<OutboxPage, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        Ok(store.outbox(before).await?)
    }

    /// Requeues a failed operation and restores its optimistic effect.
    ///
    /// # Errors
    /// Returns an error when the account, operation, or storage is unavailable.
    pub async fn retry_operation(&self, account: AccountId, id: OperationId) -> Result<(), Error> {
        let open = self.find_account(account)?;
        let model = MembershipModel::from_capabilities(open.account.capabilities);
        let store = open.store_or_unavailable()?;
        store.resolve_failure(id, true, model).await?;
        self.wake_outbox(account).await;
        Ok(())
    }

    /// Drops a failed operation so later operations on its target can proceed.
    ///
    /// # Errors
    /// Returns an error when the account, operation, or storage is unavailable.
    pub async fn discard_operation(
        &self,
        account: AccountId,
        id: OperationId,
    ) -> Result<(), Error> {
        let open = self.find_account(account)?;
        let model = MembershipModel::from_capabilities(open.account.capabilities);
        let store = open.store_or_unavailable()?;
        store.resolve_failure(id, false, model).await?;
        self.wake_outbox(account).await;
        Ok(())
    }
}

/// What one round of pushing did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct PushOutcome {
    /// At least one operation was sent to the provider, so its state has changed.
    pub pushed: bool,
    /// The round stopped at its bound with more waiting.
    pub more: bool,
}

/// Pushes bounded work before polling. A failed target does not block other targets.
pub(crate) async fn push_outbox(
    store: &AccountStore,
    provider: &dyn MailProvider,
) -> Result<PushOutcome, SyncFailure> {
    let mut outcome = PushOutcome::default();
    if !provider.supports_organizing_push() {
        return Ok(outcome);
    }

    const MAX_BATCHES_PER_PASS: usize = 16;
    let model = MembershipModel::from_capabilities(provider.capabilities());
    for _ in 0..MAX_BATCHES_PER_PASS {
        let Some(batch) = store.prepare_push(model).await? else {
            return Ok(outcome);
        };
        let result = match &batch.remote {
            None => ApplyResult::Rejected,
            Some(operation) if operation.deltas.is_empty() => ApplyResult::Applied,
            Some(operation) => {
                // A successful push changes confirmed state even if the following
                // count refresh cannot reach the provider, so the counts it gave
                // are stale from here on.
                store.clear_provider_counts();
                outcome.pushed = true;
                match provider.apply(operation).await {
                    Ok(result) => result,
                    Err(ProviderError::MessageMissing) => ApplyResult::Obsolete,
                    Err(ProviderError::Failed) => ApplyResult::Rejected,
                    Err(error) => return Err(error.into()),
                }
            }
        };
        store.finish_push(batch, result, model).await?;
    }
    outcome.more = true;
    Ok(outcome)
}
