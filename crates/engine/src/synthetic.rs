//! Deterministic fixture content and a volatile fixture source. No real account
//! or network access.
use std::collections::BTreeMap;
use std::future::ready;
use std::sync::{Mutex, MutexGuard};

use crate::{
    AccountId, Capabilities, Change, Engine, Error, Folder, Mailbox, MailboxFuture, Message,
    MessageId, MessageState, Page, PageRequest,
};

/// A fixture account whose messages have IDs `0..message_count`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DemoAccount {
    pub id: AccountId,
    pub label: &'static str,
    pub message_count: u32,
}

/// Two independent synthetic accounts, not working Gmail/IMAP integrations.
pub const DEMO_ACCOUNTS: [DemoAccount; 2] = [
    DemoAccount {
        id: AccountId(1),
        label: "Personal demo",
        message_count: 240,
    },
    DemoAccount {
        id: AccountId(2),
        label: "Work demo",
        message_count: 125,
    },
];

/// The state a fixture message starts in before anything changes it.
pub fn initial_state(id: MessageId) -> MessageState {
    MessageState {
        folder: Folder::Inbox,
        unread: id.0.is_multiple_of(3),
    }
}

/// Generated on demand rather than allocating an entire mailbox at startup.
///
/// Recorded changes live in memory for the life of the process only. This
/// fixture does not satisfy the durability that production adapters owe
/// [`Mailbox::record`], and it has no provider to synchronize with.
pub struct SyntheticMailbox {
    count: u32,
    label: String,
    /// Only messages whose state differs from their generated initial state.
    changed_states: Mutex<BTreeMap<MessageId, MessageState>>,
}

impl SyntheticMailbox {
    pub fn new(count: u32, label: String) -> Self {
        Self {
            count,
            label,
            changed_states: Mutex::default(),
        }
    }

    fn changed_states(&self) -> Result<MutexGuard<'_, BTreeMap<MessageId, MessageState>>, Error> {
        self.changed_states
            .lock()
            .map_err(|_| Error::SourceUnavailable)
    }

    fn contains(&self, id: MessageId) -> bool {
        id.0 < self.count
    }

    fn current_state(
        changed_states: &BTreeMap<MessageId, MessageState>,
        id: MessageId,
    ) -> MessageState {
        changed_states
            .get(&id)
            .copied()
            .unwrap_or_else(|| initial_state(id))
    }

    // Scans every generated ID, which is acceptable for small fixture counts only.
    fn read_inbox(&self, request: PageRequest) -> Result<Page, Error> {
        let changed_states = self.changed_states()?;
        let inbox_messages = (0..self.count).filter_map(|id| {
            let state = Self::current_state(&changed_states, MessageId(id));
            (state.folder == Folder::Inbox).then_some((MessageId(id), state))
        });

        let total = inbox_messages.clone().count();
        let offset = usize::try_from(request.offset()).unwrap_or(usize::MAX);
        let limit = usize::try_from(request.limit()).unwrap_or(usize::MAX);
        let messages = inbox_messages
            .skip(offset)
            .take(limit)
            .map(|(id, state)| message(id, &self.label, state))
            .collect();

        Ok(Page {
            messages,
            total: u32::try_from(total).unwrap_or(u32::MAX),
        })
    }

    fn read_message(&self, id: MessageId) -> Result<Message, Error> {
        if !self.contains(id) {
            return Err(Error::MessageNotFound);
        }
        let state = Self::current_state(&*self.changed_states()?, id);
        Ok(message(id, &self.label, state))
    }

    fn apply(&self, id: MessageId, change: Change) -> Result<MessageState, Error> {
        if !self.contains(id) {
            return Err(Error::MessageNotFound);
        }
        let mut changed_states = self.changed_states()?;
        let previous = Self::current_state(&changed_states, id);
        let next = change.apply_to(previous);
        if next == initial_state(id) {
            changed_states.remove(&id);
        } else {
            changed_states.insert(id, next);
        }
        Ok(previous)
    }
}

/// Generates fixture message `id` for the account labelled `account_label`.
pub fn message(id: MessageId, account_label: &str, state: MessageState) -> Message {
    // Original synthetic correspondence, never mailbox exports.
    let (sender, subject, body) = match id.0 % 8 {
        0 => (
            "Maya Chen",
            "A quieter inbox, by design",
            "Hey,\n\nI've been thinking about the small details that make a tool feel calm. The best ones give you room to think, then get out of the way.\n\nA few notes for our next pass:\n\n— Keep the keyboard path as good as the mouse path.\n— Make the next action obvious, without making it loud.\n— Let the content do the talking.\n\nThe new reading layout is heading in the right direction. Let's take a look together on Thursday.\n\nMaya",
        ),
        1 => (
            "Theo Park",
            "Review: keyboard navigation",
            "Morning!\n\nI walked through the inbox using only the keyboard. Moving between messages feels much better now.\n\nOne detail: focus should return to the message list after closing a dialog. A small thing, but you notice it every time.\n\nHappy to pair on the next pass.\n\nTheo",
        ),
        2 => (
            "Studio North",
            "Your weekly reading list",
            "A few things worth slowing down for.\n\n01 / Designing for attention\nWhy quiet interfaces make space for the work.\n\n02 / The craft of defaults\nGood defaults are a form of care.\n\n03 / Tools that last\nA conversation about local-first software.\n\nUntil next week,\nStudio North",
        ),
        3 => (
            "Alex Rivera",
            "Coffee next Thursday?",
            "Hey!\n\nI'm going to be in the neighborhood next Thursday. Want to grab a coffee around 10?\n\nWould love to hear how the email project is coming along. No slides required.\n\nAlex",
        ),
        4 => (
            "Jordan Lee",
            "The little details",
            "Sharing a few notes from today's review.\n\nThe spacing is more consistent, and the reader finally has room to breathe. I especially like that the shortcuts are there when you need them.\n\nNext up: let's make the empty states just as considered.\n\nJordan",
        ),
        5 => (
            "Field Notes",
            "Good things take a little focus",
            "This week's field note is about making fewer things, better.\n\nA useful question: what can we remove without making the experience harder to understand?\n\nSometimes the answer is another setting. Sometimes it's a border. Usually it's a little more than we expected.\n\nThanks for reading.",
        ),
        6 => (
            "Sam Okafor",
            "Local-first, from the start",
            "A quick architecture note.\n\nThe interface should always be able to tell you what is local, what is pending, and what needs your attention.\n\nNo mystery spinners. No pretending a save succeeded. Just clear states and a way forward.\n\nSam",
        ),
        _ => (
            "Nora Ellis",
            "A few references for the next iteration",
            "Hi team,\n\nI've collected some notes on typography, information density, and the shape of a good settings page.\n\nThe common thread: clear hierarchy beats more decoration.\n\nLet's keep the next iteration small and intentional.\n\nNora",
        ),
    };
    Message {
        id,
        sender: format!("{sender} · {account_label}"),
        subject: subject.into(),
        body: body.into(),
        state,
    }
}

impl Mailbox for SyntheticMailbox {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            read_inbox: true,
            organize: true,
        }
    }

    fn inbox(&self, request: PageRequest) -> MailboxFuture<'_, Page> {
        Box::pin(ready(self.read_inbox(request)))
    }

    fn message(&self, id: MessageId) -> MailboxFuture<'_, Message> {
        Box::pin(ready(self.read_message(id)))
    }

    fn record(&self, id: MessageId, change: Change) -> MailboxFuture<'_, MessageState> {
        Box::pin(ready(self.apply(id, change)))
    }
}

/// The [`DEMO_ACCOUNTS`] backed by in-memory mailboxes.
///
/// # Errors
/// Returns a registration error if fixture identities collide.
pub fn demo_engine() -> Result<Engine, Error> {
    let mut engine = Engine::default();
    for account in DEMO_ACCOUNTS {
        engine.register(
            account.id,
            account.label.into(),
            "Synthetic".into(),
            SyntheticMailbox::new(account.message_count, account.label.into()),
        )?;
    }
    Ok(engine)
}
