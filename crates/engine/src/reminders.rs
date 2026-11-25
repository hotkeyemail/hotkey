//! Local reminders: a conversation set aside until a time, never sent to a provider.
//!
//! A reminder belongs to one account's thread and lives in that account's database.
//! The Inbox hides a reminded conversation; the reminder ends when the conversation
//! leaves the Inbox, when a newer message arrives, or when it is cleared.
use crate::conversations::{Conversation, conversation_of};
use crate::{AccountId, Engine, Error, ThreadId};

const LIST_LIMIT: i64 = 200;

/// A reminded conversation and when it is due, in milliseconds since the Unix epoch.
#[derive(Clone, PartialEq, Eq)]
pub struct Reminder {
    pub due_at: i64,
    pub conversation: Conversation,
}

/// What a reminder was before a change, so that the change can be undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReminderChange {
    pub previous_due_at: Option<i64>,
}

impl Engine {
    /// Sets or moves a thread's reminder. Setting one the thread already has replaces
    /// its time.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable`, `MessageNotFound` when the thread
    /// does not exist, or `SourceUnavailable`.
    pub async fn set_reminder(
        &self,
        account: AccountId,
        thread: ThreadId,
        due_at: i64,
        now: i64,
    ) -> Result<ReminderChange, Error> {
        let store = self.readable(account)?;
        let previous_due_at = store.set_reminder(thread, due_at, now).await?;
        Ok(ReminderChange { previous_due_at })
    }

    /// Removes a thread's reminder. Clearing none is not an error.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn clear_reminder(
        &self,
        account: AccountId,
        thread: ThreadId,
    ) -> Result<ReminderChange, Error> {
        let store = self.readable(account)?;
        let previous_due_at = store.clear_reminder(thread).await?;
        Ok(ReminderChange { previous_due_at })
    }

    /// Puts a reminder back as `change` found it: its earlier time, or none.
    ///
    /// # Errors
    /// The errors of `set_reminder` and `clear_reminder`.
    pub async fn restore_reminder(
        &self,
        account: AccountId,
        thread: ThreadId,
        change: ReminderChange,
        now: i64,
    ) -> Result<ReminderChange, Error> {
        match change.previous_due_at {
            Some(due_at) => self.set_reminder(account, thread, due_at, now).await,
            None => self.clear_reminder(account, thread).await,
        }
    }

    /// Reminders of every readable account, soonest first. With `due_by`, only those
    /// due at or before it.
    ///
    /// An account whose storage did not open is left out, as in every unified list.
    ///
    /// # Errors
    /// Returns `SourceUnavailable` when an open account's database cannot be read.
    pub async fn reminders(&self, due_by: Option<i64>) -> Result<Vec<Reminder>, Error> {
        let mut reminders = Vec::new();
        for (account, store) in self.readable_stores() {
            for record in store.reminders(due_by, LIST_LIMIT).await? {
                reminders.push(Reminder {
                    due_at: record.due_at,
                    conversation: conversation_of(account, record.conversation),
                });
            }
        }
        reminders.sort_by_key(|reminder| {
            (
                reminder.due_at,
                reminder.conversation.account_id,
                reminder.conversation.thread_id,
            )
        });
        reminders.truncate(usize::try_from(LIST_LIMIT).unwrap_or(usize::MAX));
        Ok(reminders)
    }

    /// Marks every reminder of `account` that is due at `now` and was not yet announced, and
    /// returns how many it marked. A reminder is announced once, whether or not an alert is
    /// shown for it; setting a new time makes it announceable again.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn claim_due_reminder_alerts(
        &self,
        account: AccountId,
        now: i64,
    ) -> Result<u32, Error> {
        Ok(self.readable(account)?.claim_due_reminders(now).await?)
    }

    /// How many reminders exist, and how many of them are due at `now`, across
    /// every readable account.
    ///
    /// Accounts whose storage did not open are left out, as in every unified list.
    ///
    /// # Errors
    /// Returns `SourceUnavailable` when an open account's database cannot be read.
    pub async fn reminder_counts(&self, now: i64) -> Result<ReminderCounts, Error> {
        let mut counts = ReminderCounts { total: 0, due: 0 };
        for (_, store) in self.readable_stores() {
            counts.total = counts
                .total
                .saturating_add(store.reminder_count(None).await?);
            counts.due = counts
                .due
                .saturating_add(store.reminder_count(Some(now)).await?);
        }
        Ok(counts)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReminderCounts {
    pub total: u32,
    pub due: u32,
}
