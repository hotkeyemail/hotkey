mod common;

use common::complete;
use hotkey_engine::synthetic::demo_engine;
use hotkey_engine::{
    AccountId, Change, Command, Engine, Error, Folder, MessageId, MessageTarget, Outcome,
    PageRequest,
};

fn target(account_id: u32, message_id: u32) -> MessageTarget {
    MessageTarget {
        account_id: AccountId(account_id),
        message_id: MessageId(message_id),
    }
}

fn inbox_ids(engine: &Engine, account_id: u32) -> Result<Vec<u32>, Error> {
    let page = complete(engine.inbox(AccountId(account_id), PageRequest::new(0, 3)?))?;
    Ok(page.messages.iter().map(|message| message.id.0).collect())
}

fn inbox_total(engine: &Engine, account_id: u32) -> Result<u32, Error> {
    let page = complete(engine.inbox(AccountId(account_id), PageRequest::new(0, 1)?))?;
    Ok(page.total)
}

/// Executes a command that must change state and returns its undo command.
fn record(engine: &Engine, target: MessageTarget, change: Change) -> Result<Command, Error> {
    match complete(engine.execute(Command { target, change }))? {
        Outcome::Recorded { undo } => Ok(undo),
        Outcome::Unchanged => panic!("expected {change:?} to change the message"),
    }
}

#[test]
fn archive_leaves_the_inbox_and_undo_restores_it() -> Result<(), Error> {
    let engine = demo_engine()?;
    let undo = record(&engine, target(1, 0), Change::Move(Folder::Archive))?;
    assert_eq!(undo.change, Change::Move(Folder::Inbox));
    assert_eq!(inbox_ids(&engine, 1)?, [1, 2, 3]);
    assert_eq!(inbox_total(&engine, 1)?, 239);
    let archived = complete(engine.message(AccountId(1), MessageId(0)))?;
    assert_eq!(archived.state.folder, Folder::Archive);

    record(&engine, undo.target, undo.change)?;
    assert_eq!(inbox_ids(&engine, 1)?, [0, 1, 2]);
    assert_eq!(inbox_total(&engine, 1)?, 240);
    Ok(())
}

#[test]
fn repeating_a_change_records_nothing() -> Result<(), Error> {
    let engine = demo_engine()?;
    let undo = record(&engine, target(1, 0), Change::SetUnread(false))?;
    assert_eq!(undo.change, Change::SetUnread(true));
    let repeated = Command {
        target: target(1, 0),
        change: Change::SetUnread(false),
    };
    assert_eq!(complete(engine.execute(repeated))?, Outcome::Unchanged);
    assert!(
        !complete(engine.message(AccountId(1), MessageId(0)))?
            .state
            .unread
    );
    Ok(())
}

#[test]
fn undo_restores_only_the_changed_property() -> Result<(), Error> {
    let engine = demo_engine()?;
    let message = target(1, 0);
    let undo_trash = record(&engine, message, Change::Move(Folder::Trash))?;
    record(&engine, message, Change::SetUnread(false))?;

    record(&engine, undo_trash.target, undo_trash.change)?;
    let restored = complete(engine.message(AccountId(1), MessageId(0)))?;
    assert_eq!(restored.state.folder, Folder::Inbox);
    assert!(
        !restored.state.unread,
        "undoing the move keeps the later read"
    );
    Ok(())
}

#[test]
fn changes_are_scoped_to_their_account() -> Result<(), Error> {
    let engine = demo_engine()?;
    record(&engine, target(1, 0), Change::Move(Folder::Archive))?;
    assert_eq!(inbox_ids(&engine, 2)?, [0, 1, 2]);
    assert_eq!(inbox_total(&engine, 2)?, 125);
    Ok(())
}

#[test]
fn invalid_targets_record_nothing() -> Result<(), Error> {
    let engine = demo_engine()?;
    let archive = |target| Command {
        target,
        change: Change::Move(Folder::Archive),
    };
    assert!(matches!(
        complete(engine.execute(archive(target(9, 0)))),
        Err(Error::UnknownAccount)
    ));
    assert!(matches!(
        complete(engine.execute(archive(target(2, 125)))),
        Err(Error::MessageNotFound)
    ));
    assert_eq!(inbox_total(&engine, 2)?, 125);
    Ok(())
}
