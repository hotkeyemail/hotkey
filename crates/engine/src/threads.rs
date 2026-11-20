//! Reading a thread and organizing it as one conversation.
//!
//! Organizing stays per message: a thread change is the same recorded, undoable
//! operations the single-message path writes, one for each message it touches. The
//! engine has no grouped operation, so the caller gets every operation's undo and
//! sends them together to undo the whole change.
use crate::{
    AccountId, Change, Engine, Error, Message, MessageId, OperationId, ThreadId,
    organize::MembershipModel,
};

/// One message's part of a thread change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordedChange {
    pub message_id: MessageId,
    pub operation_id: OperationId,
}

/// What a change to a thread recorded. Empty when every message was already in the
/// requested state.
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadOutcome {
    pub recorded: Vec<RecordedChange>,
}

impl Engine {
    /// Every message of a thread with its text, oldest first. This is the reader's
    /// conversation: the whole thread, whichever mailboxes its messages are in.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable`, `MessageNotFound` when the thread
    /// does not exist, or `SourceUnavailable`.
    pub async fn thread(
        &self,
        account: AccountId,
        thread: ThreadId,
    ) -> Result<Vec<Message>, Error> {
        let store = self.readable(account)?;
        let messages = store.thread_messages(thread).await?;
        if messages.is_empty() {
            return Err(Error::MessageNotFound);
        }
        Ok(messages)
    }

    /// Applies `change` to a thread's messages, each as its own recorded operation.
    ///
    /// Which messages a change touches follows how a conversation behaves: moves,
    /// reading and labels apply to every message, because a half-archived thread
    /// would reappear; marking unread and starring apply to the newest message only,
    /// which is the one a list row shows and the one a person means.
    ///
    /// The local changes and their receipts commit together. A failure rolls
    /// back the whole thread edit before a worker can see it.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `OrganizeUnavailable` (also for `Undo`, which names
    /// one message's operation), `MessageNotFound` when the thread does not exist,
    /// `MailboxNotFound` or `SourceUnavailable`.
    pub async fn execute_thread(
        &self,
        account: AccountId,
        thread: ThreadId,
        change: Change,
    ) -> Result<ThreadOutcome, Error> {
        if matches!(change, Change::Undo(_)) {
            return Err(Error::OrganizeUnavailable);
        }
        let open = self.find_account(account)?;
        if !open.account.capabilities.organize {
            return Err(Error::OrganizeUnavailable);
        }
        let store = open.store_or_unavailable()?;
        let model = MembershipModel::from_capabilities(open.account.capabilities);
        let recorded = store.record_thread(thread, &change, model).await?;
        if !recorded.is_empty() {
            self.wake_outbox(account).await;
        }
        Ok(ThreadOutcome { recorded })
    }
}
