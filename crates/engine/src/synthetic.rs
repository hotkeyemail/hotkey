//! Deterministic, volatile fixture source. No real account or network access.
use crate::{
    AccountId, Capabilities, Engine, Error, Mailbox, Message, MessageId, Page, PageRequest,
};

/// Generated on demand rather than allocating an entire mailbox at startup.
pub struct SyntheticMailbox {
    count: u32,
    label: String,
}

impl SyntheticMailbox {
    pub fn new(count: u32, label: String) -> Self {
        Self { count, label }
    }

    fn make_message(&self, id: u32) -> Message {
        // Original synthetic correspondence, never mailbox exports.
        let (sender, subject, body) = match id % 8 {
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
            id: MessageId(id),
            sender: format!("{sender} · {}", self.label),
            subject: subject.into(),
            body: body.into(),
            unread: id.is_multiple_of(3),
        }
    }
}

impl Mailbox for SyntheticMailbox {
    fn capabilities(&self) -> Capabilities {
        Capabilities { read_inbox: true }
    }

    fn inbox(&self, request: PageRequest) -> Result<Page, Error> {
        let start = request.offset().min(self.count);
        let end = start.saturating_add(request.limit()).min(self.count);
        Ok(Page {
            messages: (start..end).map(|id| self.make_message(id)).collect(),
            total: self.count,
        })
    }

    fn message(&self, id: MessageId) -> Result<Message, Error> {
        if id.0 >= self.count {
            return Err(Error::MessageNotFound);
        }
        Ok(self.make_message(id.0))
    }
}

/// Two independent synthetic accounts, not working Gmail/IMAP integrations.
///
/// # Errors
/// Returns a registration error if fixture identities collide.
pub fn demo_engine() -> Result<Engine, Error> {
    let mut engine = Engine::default();
    for (id, label, count) in [(1, "Personal demo", 240), (2, "Work demo", 125)] {
        engine.register(
            AccountId(id),
            label.into(),
            "Synthetic".into(),
            SyntheticMailbox::new(count, label.into()),
        )?;
    }
    Ok(engine)
}
