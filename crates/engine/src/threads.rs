//! Reading a thread and organizing it as one conversation.
//!
//! Organizing stays per message: a thread change is the same recorded, undoable
//! operations the single-message path writes, one for each message it touches. The
//! engine has no grouped operation, so the caller gets every operation's undo and
//! sends them together to undo the whole change.
use crate::{
    AccountId, Change, Command, Engine, Error, Message, MessageId, MessageTarget, OperationId,
    Outcome, ThreadId,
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
    /// If a message fails, the operations already recorded for the thread are undone
    /// before the error is returned, so a failed change leaves the thread as it was.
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
        let thread_messages = store.thread_message_ids(thread).await?;
        if thread_messages.is_empty() {
            return Err(Error::MessageNotFound);
        }

        let mut recorded = Vec::new();
        for message_id in messages_to_change(&thread_messages, &change) {
            let command = Command {
                target: MessageTarget {
                    account_id: account,
                    message_id,
                },
                change: change.clone(),
            };
            match self.execute(command).await {
                Ok(Outcome::Recorded { operation_id, .. }) => recorded.push(RecordedChange {
                    message_id,
                    operation_id,
                }),
                Ok(Outcome::Unchanged | Outcome::Undone) => {}
                Err(error) => {
                    self.undo_recorded(account, &recorded).await;
                    return Err(error);
                }
            }
        }
        Ok(ThreadOutcome { recorded })
    }

    /// Best effort: the change being abandoned already failed, and an undo that is
    /// refused leaves an ordinary recorded change the person can see and resolve.
    async fn undo_recorded(&self, account: AccountId, recorded: &[RecordedChange]) {
        for change in recorded.iter().rev() {
            let undo = Command {
                target: MessageTarget {
                    account_id: account,
                    message_id: change.message_id,
                },
                change: Change::Undo(change.operation_id),
            };
            let _ = self.execute(undo).await;
        }
    }
}

/// The messages of a thread, oldest first, that `change` applies to.
fn messages_to_change(thread: &[MessageId], change: &Change) -> Vec<MessageId> {
    let newest_only = matches!(change, Change::SetUnread(true) | Change::SetStarred(_));
    if newest_only {
        return thread.last().copied().into_iter().collect();
    }
    thread.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Folder;

    const THREAD: [MessageId; 3] = [MessageId(1), MessageId(2), MessageId(3)];

    #[test]
    fn reading_and_moving_reach_every_message() {
        assert_eq!(
            messages_to_change(&THREAD, &Change::SetUnread(false)),
            THREAD
        );
        assert_eq!(
            messages_to_change(&THREAD, &Change::Move(Folder::Archive)),
            THREAD
        );
    }

    #[test]
    fn marking_unread_and_starring_reach_only_the_newest_message() {
        assert_eq!(
            messages_to_change(&THREAD, &Change::SetUnread(true)),
            [MessageId(3)]
        );
        assert_eq!(
            messages_to_change(&THREAD, &Change::SetStarred(true)),
            [MessageId(3)]
        );
    }
}
