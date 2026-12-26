mod common;

use common::{TestEngine, TestResult, target};
use hotkey_engine::{
    AccountId, Change, Command, ConversationPage, ConversationScope, Engine, Error, Folder,
    MessageId, MessageTarget, Outcome, PageRequest,
};

/// Two accounts with distinct mail, like a personal and a work account.
async fn two_accounts() -> Result<TestEngine, Box<dyn std::error::Error>> {
    TestEngine::new()
        .with_account(1, "Personal", 240)
        .await?
        .with_account(2, "Work", 125)
        .await
}

/// The newest page of an Inbox, where each message is a conversation of its own.
async fn inbox_page(engine: &Engine, account_id: u32) -> Result<ConversationPage, Error> {
    let scope = ConversationScope::Mailbox {
        account: AccountId(account_id),
        mailbox: None,
    };
    engine
        .conversation_page(scope, PageRequest::newest(3)?)
        .await
}

async fn inbox_ids(engine: &Engine, account_id: u32) -> Result<Vec<u32>, Error> {
    let page = inbox_page(engine, account_id).await?;
    Ok(page
        .conversations
        .iter()
        .map(|conversation| conversation.latest.id.0)
        .collect())
}

async fn inbox_total(engine: &Engine, account_id: u32) -> Result<u32, Error> {
    Ok(inbox_page(engine, account_id).await?.total)
}

/// Executes a command that must change state and returns its undo command.
async fn record(engine: &Engine, target: MessageTarget, change: Change) -> Result<Command, Error> {
    let command = Command {
        target,
        change: change.clone(),
    };
    match engine.execute(command).await? {
        Outcome::Recorded { undo, .. } => Ok(undo),
        Outcome::Unchanged | Outcome::Undone => panic!("expected {change:?} to change the message"),
    }
}

#[tokio::test]
async fn archive_leaves_the_inbox_and_undo_restores_it() -> TestResult {
    let test = two_accounts().await?;
    let engine = &test.engine;
    let undo = record(engine, target(1, 1), Change::Move(Folder::Archive)).await?;
    assert!(matches!(undo.change, Change::Undo(_)));
    assert_eq!(inbox_ids(engine, 1).await?, [2, 3, 4]);
    assert_eq!(inbox_total(engine, 1).await?, 239);
    let archived = engine.message(AccountId(1), MessageId(1)).await?;
    assert_eq!(archived.state.folder, Folder::Archive);

    assert_eq!(engine.execute(undo).await?, Outcome::Undone);
    assert_eq!(inbox_ids(engine, 1).await?, [1, 2, 3]);
    assert_eq!(inbox_total(engine, 1).await?, 240);
    Ok(())
}

#[tokio::test]
async fn repeating_a_change_records_nothing() -> TestResult {
    let test = two_accounts().await?;
    let engine = &test.engine;
    let undo = record(engine, target(1, 1), Change::SetUnread(false)).await?;
    assert!(matches!(undo.change, Change::Undo(_)));
    let repeated = Command {
        target: target(1, 1),
        change: Change::SetUnread(false),
    };
    assert_eq!(engine.execute(repeated).await?, Outcome::Unchanged);
    let message = engine.message(AccountId(1), MessageId(1)).await?;
    assert!(!message.state.unread);
    Ok(())
}

#[tokio::test]
async fn undo_restores_only_the_changed_property() -> TestResult {
    let test = two_accounts().await?;
    let engine = &test.engine;
    let message = target(1, 1);
    let undo_trash = record(engine, message, Change::Move(Folder::Trash)).await?;
    record(engine, message, Change::SetUnread(false)).await?;

    assert_eq!(engine.execute(undo_trash).await?, Outcome::Undone);
    let restored = engine.message(AccountId(1), MessageId(1)).await?;
    assert_eq!(restored.state.folder, Folder::Inbox);
    assert!(
        !restored.state.unread,
        "undoing the move keeps the later read"
    );
    Ok(())
}

#[tokio::test]
async fn changes_are_scoped_to_their_account() -> TestResult {
    let test = two_accounts().await?;
    let engine = &test.engine;
    record(engine, target(1, 1), Change::Move(Folder::Archive)).await?;
    assert_eq!(inbox_ids(engine, 2).await?, [1, 2, 3]);
    assert_eq!(inbox_total(engine, 2).await?, 125);
    Ok(())
}

#[tokio::test]
async fn invalid_targets_record_nothing() -> TestResult {
    let test = two_accounts().await?;
    let engine = &test.engine;
    let archive = |target| Command {
        target,
        change: Change::Move(Folder::Archive),
    };
    assert!(matches!(
        engine.execute(archive(target(9, 1))).await,
        Err(Error::UnknownAccount)
    ));
    assert!(matches!(
        engine.execute(archive(target(2, 126))).await,
        Err(Error::MessageNotFound)
    ));
    assert_eq!(inbox_total(engine, 2).await?, 125);
    assert_eq!(
        engine.unsent_work(AccountId(2)).await?.pending_operations,
        0
    );
    Ok(())
}

#[tokio::test]
async fn folder_accounts_move_between_folders_and_undo_to_the_original_folder() -> TestResult {
    use hotkey_engine::{Capabilities, NewMailbox, Role};

    let test = TestEngine::new();
    let engine = &test.engine;
    let folders = Capabilities {
        multi_membership: false,
        ..common::FULL_ACCESS
    };
    engine
        .open_account(AccountId(1), common::profile("IMAP", folders))
        .await?;
    let folder = |name: &str, role: Option<Role>| NewMailbox {
        name: name.into(),
        role,
        provider_ref: Some(name.into()),
        ..NewMailbox::default()
    };
    let ids = engine
        .add_mailboxes(
            AccountId(1),
            &[
                folder("INBOX", Some(Role::Inbox)),
                folder("Archive", Some(Role::Archive)),
                folder("Trash", Some(Role::Trash)),
                folder("Projects", None),
            ],
        )
        .await?;
    let (archive, projects) = (ids[1], ids[3]);
    let message = common::synthetic_message(1, "IMAP", &[projects]);
    let message_id = engine.add_messages(AccountId(1), &[message]).await?[0];
    let target = MessageTarget {
        account_id: AccountId(1),
        message_id,
    };

    let undo = record(engine, target, Change::Move(Folder::Archive)).await?;
    let archived = engine.message(AccountId(1), message_id).await?;
    assert_eq!(archived.mailboxes, [archive]);

    assert_eq!(engine.execute(undo).await?, Outcome::Undone);
    let restored = engine.message(AccountId(1), message_id).await?;
    assert_eq!(
        restored.mailboxes,
        [projects],
        "undo returns to Projects, not Inbox"
    );
    Ok(())
}
