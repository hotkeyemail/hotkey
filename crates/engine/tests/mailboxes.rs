use hotkey_engine::synthetic::{SyntheticMailbox, demo_engine};
use hotkey_engine::{
    AccountId, Capabilities, Error, Mailbox, Message, MessageId, Page, PageRequest,
};

#[test]
fn selection_routes_to_account_scoped_data() -> Result<(), Error> {
    let engine = demo_engine()?;
    let request = PageRequest::new(0, 10)?;
    let personal = engine.inbox(AccountId(1), request)?;
    let work = engine.inbox(AccountId(2), request)?;
    assert_eq!((personal.total, work.total), (240, 125));
    assert_ne!(personal.messages[0].sender, work.messages[0].sender);
    assert_eq!(
        engine.message(AccountId(1), MessageId(0))?.sender,
        personal.messages[0].sender
    );
    assert!(matches!(
        engine.inbox(AccountId(3), request),
        Err(Error::UnknownAccount)
    ));
    assert!(matches!(
        engine.message(AccountId(2), MessageId(200)),
        Err(Error::MessageNotFound)
    ));
    Ok(())
}

#[test]
fn pagination_is_bounded_and_handles_extreme_offsets() -> Result<(), Error> {
    let source = SyntheticMailbox::new(105, "Fixture".into());
    assert!(matches!(PageRequest::new(0, 0), Err(Error::InvalidPage)));
    assert!(matches!(PageRequest::new(0, 101), Err(Error::InvalidPage)));
    assert_eq!(source.inbox(PageRequest::new(100, 100)?)?.messages.len(), 5);
    assert!(
        source
            .inbox(PageRequest::new(u32::MAX, 100)?)?
            .messages
            .is_empty()
    );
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
        }
    }
    fn inbox(&self, _: PageRequest) -> Result<Page, Error> {
        Err(Error::SourceUnavailable)
    }
    fn message(&self, _: MessageId) -> Result<Message, Error> {
        Err(Error::SourceUnavailable)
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
        engine.inbox(AccountId(3), request),
        Err(Error::SourceUnavailable)
    ));
    assert!(matches!(
        engine.inbox(AccountId(4), request),
        Err(Error::ReadUnavailable)
    ));
    assert!(matches!(
        engine.message(AccountId(4), MessageId(0)),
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
    assert!(engine.inbox(AccountId(1), request).is_ok());
    assert_eq!(engine.accounts().len(), 4);
    Ok(())
}
