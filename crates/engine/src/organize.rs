//! Typed organizing commands shared by every entry point (keyboard, menu, UI).
//!
//! The engine owns the rules (what a change does, how it is undone, which accounts
//! allow it); each account's store applies a change and its pending
//! synchronization atomically. A recorded command is saved locally; it
//! never implies that the provider has applied it.

use crate::{Engine, Error, MessageTarget};

/// Provider-neutral message location. Adapters map it to labels or folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    Inbox,
    Archive,
    Trash,
}

/// The locally organizable state of one message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageState {
    pub folder: Folder,
    pub unread: bool,
}

/// One state change. Changes set a value rather than toggle it, so replaying a
/// pending change during synchronization cannot flip it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Move(Folder),
    SetUnread(bool),
}

impl Change {
    #[must_use]
    pub fn apply_to(self, state: MessageState) -> MessageState {
        match self {
            Self::Move(folder) => MessageState { folder, ..state },
            Self::SetUnread(unread) => MessageState { unread, ..state },
        }
    }

    /// The change that restores `previous`, the state before `self` was applied.
    fn undo(self, previous: MessageState) -> Self {
        match self {
            Self::Move(_) => Self::Move(previous.folder),
            Self::SetUnread(_) => Self::SetUnread(previous.unread),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub target: MessageTarget,
    pub change: Change,
}

#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The message was already in the requested state; nothing was recorded.
    Unchanged,
    /// The change was saved locally and awaits synchronization. Executing `undo`
    /// records a new change that restores the previous state.
    Recorded { undo: Command },
}

impl Engine {
    /// Applies `command` to the target account's local state and queues it for
    /// synchronization, both in one transaction.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `OrganizeUnavailable`, `MessageNotFound`, or
    /// `SourceUnavailable`. On error nothing was recorded.
    pub async fn execute(&self, command: Command) -> Result<Outcome, Error> {
        let MessageTarget {
            account_id,
            message_id,
        } = command.target;
        let open = self.find_account(account_id)?;
        if !open.account.capabilities.organize {
            return Err(Error::OrganizeUnavailable);
        }
        let store = open.store_or_unavailable()?;

        let previous = store
            .record(message_id, command.change)
            .await?
            .ok_or(Error::MessageNotFound)?;
        if command.change.apply_to(previous) == previous {
            return Ok(Outcome::Unchanged);
        }
        let undo = Command {
            target: command.target,
            change: command.change.undo(previous),
        };
        Ok(Outcome::Recorded { undo })
    }
}
