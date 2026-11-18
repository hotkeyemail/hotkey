mod common;

use common::complete;
use hotkey_engine::synthetic::demo_engine;
use hotkey_engine::{AccountId, DraftPreview, Error, MessageId, MessageTarget, ReplyMode};

fn target(account_id: u32, message_id: u32) -> MessageTarget {
    MessageTarget {
        account_id: AccountId(account_id),
        message_id: MessageId(message_id),
    }
}

#[test]
fn temporary_stars_are_account_scoped_and_validate_targets() -> Result<(), Error> {
    let engine = demo_engine()?;
    let first = target(1, 0);
    let second = target(2, 0);
    assert_eq!(complete(engine.toggle_star(first))?.stars, [first]);
    assert_eq!(complete(engine.toggle_star(second))?.stars, [first, second]);
    assert_eq!(complete(engine.toggle_star(first))?.stars, [second]);
    assert!(matches!(
        complete(engine.toggle_star(target(99, 0))),
        Err(Error::UnknownAccount)
    ));
    assert!(matches!(
        complete(engine.toggle_star(target(1, 999))),
        Err(Error::MessageNotFound)
    ));
    assert_eq!(engine.session()?.stars, [second]);
    assert!(demo_engine()?.session()?.stars.is_empty());
    Ok(())
}

#[test]
fn reply_preview_never_invents_addresses_or_overwrites_a_draft() -> Result<(), Error> {
    let engine = demo_engine()?;
    let preview = complete(engine.prepare_reply(target(1, 0), ReplyMode::Reply))?;
    assert!(preview.draft.to.is_empty());
    assert!(preview.draft.subject.starts_with("Re: "));
    assert_eq!(preview.draft.account_id, Some(AccountId(1)));
    let draft = DraftPreview {
        account_id: Some(AccountId(1)),
        to: "recipient@example.test".into(),
        subject: "Keep this subject".into(),
        body: "Unsaved local editing".into(),
    };
    engine.update_draft(draft.clone())?;
    let preserved = complete(engine.prepare_reply(target(2, 0), ReplyMode::Forward))?;
    assert!(preserved.draft == draft);
    assert!(matches!(
        complete(engine.prepare_reply(target(2, 999), ReplyMode::Reply)),
        Err(Error::MessageNotFound)
    ));
    assert!(engine.session()?.draft == draft);
    let discarded = engine.discard_draft()?;
    assert!(discarded.draft == DraftPreview::default());
    let forward = complete(engine.prepare_reply(target(2, 0), ReplyMode::Forward))?;
    assert!(forward.draft.subject.starts_with("Fwd: "));
    assert!(demo_engine()?.session()?.draft == DraftPreview::default());
    Ok(())
}

#[test]
fn rejected_draft_updates_preserve_the_previous_preview() -> Result<(), Error> {
    let engine = demo_engine()?;
    let draft = DraftPreview {
        subject: "Original".into(),
        ..DraftPreview::default()
    };
    engine.update_draft(draft.clone())?;
    let unknown_account = DraftPreview {
        account_id: Some(AccountId(99)),
        ..draft.clone()
    };
    assert!(matches!(
        engine.update_draft(unknown_account),
        Err(Error::UnknownAccount)
    ));
    let oversized = DraftPreview {
        body: "x".repeat(DraftPreview::MAX_BODY_BYTES + 1),
        ..draft.clone()
    };
    assert!(matches!(
        engine.update_draft(oversized),
        Err(Error::PreviewTooLarge)
    ));
    let oversized_header = DraftPreview {
        to: "x".repeat(DraftPreview::MAX_HEADER_BYTES + 1),
        ..draft.clone()
    };
    assert!(matches!(
        engine.update_draft(oversized_header),
        Err(Error::PreviewTooLarge)
    ));
    assert!(engine.session()?.draft == draft);
    Ok(())
}

#[test]
fn temporary_star_storage_has_a_fixed_bound() -> Result<(), Error> {
    use hotkey_engine::{Engine, synthetic::SyntheticMailbox};
    let mut engine = Engine::default();
    engine.register(
        AccountId(1),
        "Bounded fixture".into(),
        "Synthetic".into(),
        SyntheticMailbox::new(4097, "Bounded".into()),
    )?;
    for message_id in 0..4096 {
        complete(engine.toggle_star(target(1, message_id)))?;
    }
    assert!(matches!(
        complete(engine.toggle_star(target(1, 4096))),
        Err(Error::PreviewTooLarge)
    ));
    complete(engine.toggle_star(target(1, 0)))?;
    assert_eq!(
        complete(engine.toggle_star(target(1, 4096)))?.stars.len(),
        4096
    );
    Ok(())
}
