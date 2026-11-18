mod common;

use std::future::ready;

use common::complete;
use hotkey_engine::synthetic::{SyntheticMailbox, demo_engine};
use hotkey_engine::{
    AccountId, Capabilities, Change, Command, Error, Folder, Mailbox, MailboxFuture, Message,
    MessageId, MessageState, MessageTarget, Page, PageRequest,
};

#[test]
fn selection_routes_to_account_scoped_data() -> Result<(), Error> {
    let engine = demo_engine()?;
    let request = PageRequest::new(0, 10)?;
    let personal = complete(engine.inbox(AccountId(1), request))?;
    let work = complete(engine.inbox(AccountId(2), request))?;
    assert_eq!((personal.total, work.total), (240, 125));
    assert_ne!(personal.messages[0].sender, work.messages[0].sender);
    assert_eq!(
        complete(engine.message(AccountId(1), MessageId(0)))?.sender,
        personal.messages[0].sender
    );
    assert!(matches!(
        complete(engine.inbox(AccountId(3), request)),
        Err(Error::UnknownAccount)
    ));
    assert!(matches!(
        complete(engine.message(AccountId(2), MessageId(200))),
        Err(Error::MessageNotFound)
    ));
    Ok(())
}

#[test]
fn pagination_is_bounded_and_handles_extreme_offsets() -> Result<(), Error> {
    let source = SyntheticMailbox::new(105, "Fixture".into());
    assert!(matches!(PageRequest::new(0, 0), Err(Error::InvalidPage)));
    assert!(matches!(PageRequest::new(0, 101), Err(Error::InvalidPage)));
    assert_eq!(
        complete(source.inbox(PageRequest::new(100, 100)?))?
            .messages
            .len(),
        5
    );
    let past_the_end = complete(source.inbox(PageRequest::new(u32::MAX, 100)?))?;
    assert!(past_the_end.messages.is_empty());
    Ok(())
}

/// A distinct adapter exercises capability gating and failure propagation.
struct UnavailableMailbox {
    readable: bool,
}
impl Mailbox for UnavailableMailbox {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            read_inbox: self.readable,
            organize: self.readable,
        }
    }
    fn inbox(&self, _: PageRequest) -> MailboxFuture<'_, Page> {
        Box::pin(ready(Err(Error::SourceUnavailable)))
    }
    fn message(&self, _: MessageId) -> MailboxFuture<'_, Message> {
        Box::pin(ready(Err(Error::SourceUnavailable)))
    }
    fn record(&self, _: MessageId, _: Change) -> MailboxFuture<'_, MessageState> {
        Box::pin(ready(Err(Error::SourceUnavailable)))
    }
}

#[test]
fn heterogeneous_sources_preserve_failures_and_capabilities() -> Result<(), Error> {
    let mut engine = demo_engine()?;
    engine.register(
        AccountId(3),
        "Offline".into(),
        "Test adapter".into(),
        UnavailableMailbox { readable: true },
    )?;
    engine.register(
        AccountId(4),
        "Restricted".into(),
        "Test adapter".into(),
        UnavailableMailbox { readable: false },
    )?;
    let request = PageRequest::new(0, 1)?;
    assert!(matches!(
        complete(engine.inbox(AccountId(3), request)),
        Err(Error::SourceUnavailable)
    ));
    assert!(matches!(
        complete(engine.inbox(AccountId(4), request)),
        Err(Error::ReadUnavailable)
    ));
    assert!(matches!(
        complete(engine.message(AccountId(4), MessageId(0))),
        Err(Error::ReadUnavailable)
    ));
    assert!(matches!(
        engine.register(
            AccountId(1),
            "Replacement".into(),
            "Test".into(),
            UnavailableMailbox { readable: false }
        ),
        Err(Error::DuplicateAccount)
    ));
    assert!(matches!(
        complete(engine.execute(Command {
            target: MessageTarget {
                account_id: AccountId(4),
                message_id: MessageId(0),
            },
            change: Change::Move(Folder::Archive),
        })),
        Err(Error::OrganizeUnavailable)
    ));
    assert!(matches!(
        complete(engine.execute(Command {
            target: MessageTarget {
                account_id: AccountId(3),
                message_id: MessageId(0),
            },
            change: Change::Move(Folder::Archive),
        })),
        Err(Error::SourceUnavailable)
    ));
    assert!(complete(engine.inbox(AccountId(1), request)).is_ok());
    assert_eq!(engine.accounts().len(), 4);
    Ok(())
}
