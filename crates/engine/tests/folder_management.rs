mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{
    TestEngine, TestResult,
    fake_provider::{FakeProvider, Shape},
    profile,
};
use hotkey_engine::provider::{MailProvider, ProviderError};
use hotkey_engine::{
    AccountId, Change, Command, Engine, Error, Folder, Mailbox, MailboxId, MessageTarget, Outcome,
    PageRequest, SyncSettings,
};

const ACCOUNT: AccountId = AccountId(1);

/// An account synchronized once with a fake provider whose worker is running, so
/// label requests have a provider to ask.
async fn connected(
    shape: Shape,
    labels_enabled: bool,
) -> Result<(TestEngine, Arc<FakeProvider>, MessageTarget), Box<dyn std::error::Error>> {
    let provider = Arc::new(FakeProvider::new(shape));
    if labels_enabled {
        provider.enable_folder_management();
    }
    provider.deliver("m", "Fixture", 10);
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            SyncSettings {
                poll_interval: Duration::from_secs(3600),
                ..SyncSettings::default()
            },
            Arc::new(|_, _| {}),
        )
        .await?;
    let page = test.engine.inbox(ACCOUNT, PageRequest::newest(1)?).await?;
    let target = MessageTarget {
        account_id: ACCOUNT,
        message_id: page.messages[0].id,
    };
    Ok((test, provider, target))
}

async fn label_named(engine: &Engine, name: &str) -> Result<Option<Mailbox>, Error> {
    Ok(engine
        .mailboxes(ACCOUNT)
        .await?
        .into_iter()
        .find(|mailbox| mailbox.name == name))
}

#[tokio::test]
async fn a_created_label_exists_on_the_provider_and_can_be_applied() -> TestResult {
    let (test, provider, target) = connected(Shape::Labels, true).await?;
    let engine = &test.engine;

    let created = engine.create_folder(ACCOUNT, "  Receipts ").await?;

    let label = label_named(engine, "Receipts").await?.expect("stored");
    assert_eq!(label.id, created);
    assert_eq!(label.role, None);
    assert_eq!(
        provider.custom_labels(),
        [("Label_1".to_owned(), "Receipts".to_owned())]
    );
    let applied = engine
        .execute(Command {
            target,
            change: Change::AddLabel(created),
        })
        .await?;
    assert!(matches!(applied, Outcome::Recorded { .. }));
    assert!(
        engine
            .message(ACCOUNT, target.message_id)
            .await?
            .mailboxes
            .contains(&created)
    );
    Ok(())
}

#[tokio::test]
async fn unusable_and_taken_names_are_rejected_without_changing_anything() -> TestResult {
    let (test, provider, _) = connected(Shape::Labels, true).await?;
    let engine = &test.engine;
    let before = engine.mailboxes(ACCOUNT).await?;

    for name in ["", "   ", "Bad\nName", "projects", "PROJECTS "] {
        assert_eq!(
            engine.create_folder(ACCOUNT, name).await,
            Err(Error::FolderRejected),
            "{name:?}"
        );
    }
    assert_eq!(engine.mailboxes(ACCOUNT).await?, before);

    // The provider has the last word on names it dislikes.
    provider.fail_next_folder_creation(ProviderError::Failed);
    assert!(provider.mailboxes().await.is_ok());
    assert_eq!(
        engine.create_folder(ACCOUNT, "Refused").await,
        Err(Error::FolderRejected)
    );
    assert_eq!(engine.mailboxes(ACCOUNT).await?, before);

    engine.create_folder(ACCOUNT, "Taxes").await?;
    assert_eq!(
        engine.create_folder(ACCOUNT, "taxes").await,
        Err(Error::FolderRejected)
    );
    assert_eq!(engine.mailboxes(ACCOUNT).await?.len(), before.len() + 1);
    Ok(())
}

#[tokio::test]
async fn renaming_changes_the_name_everywhere_but_not_the_mailbox() -> TestResult {
    let (test, provider, _) = connected(Shape::Labels, true).await?;
    let engine = &test.engine;
    let created = engine.create_folder(ACCOUNT, "Bills").await?;

    engine.rename_folder(ACCOUNT, created, "Invoices").await?;

    let label = label_named(engine, "Invoices").await?.expect("renamed");
    assert_eq!(label.id, created);
    assert!(label_named(engine, "Bills").await?.is_none());
    assert_eq!(provider.custom_labels()[0].1, "Invoices");

    // Renaming to a name another label has is refused; to its own name is fine.
    engine.create_folder(ACCOUNT, "Other").await?;
    assert_eq!(
        engine.rename_folder(ACCOUNT, created, "other").await,
        Err(Error::FolderRejected)
    );
    engine.rename_folder(ACCOUNT, created, "Invoices").await?;
    Ok(())
}

#[tokio::test]
async fn renaming_a_folder_rewrites_where_its_messages_live() -> TestResult {
    let (test, provider, target) = connected(Shape::Folders, true).await?;
    let engine = &test.engine;
    let created = engine.create_folder(ACCOUNT, "Bills").await?;
    let moved = engine
        .execute(Command {
            target,
            change: Change::MoveToMailbox(created),
        })
        .await?;
    assert!(matches!(moved, Outcome::Recorded { .. }));
    provider.enable_push();
    engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;

    provider.change_references_on_rename();
    engine.rename_folder(ACCOUNT, created, "Invoices").await?;
    let unread = engine
        .execute(Command {
            target,
            change: Change::SetUnread(false),
        })
        .await?;
    assert!(matches!(unread, Outcome::Recorded { .. }));
    engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;

    let scopes = provider
        .applied_scopes()
        .pop()
        .expect("the queued change was applied");
    assert!(
        scopes.contains(&"Label_1:Invoices".to_owned()),
        "{scopes:?}"
    );
    assert!(!scopes.contains(&"Label_1".to_owned()), "{scopes:?}");
    Ok(())
}

#[tokio::test]
async fn deleting_a_label_keeps_its_messages() -> TestResult {
    let (test, provider, target) = connected(Shape::Labels, true).await?;
    let engine = &test.engine;
    let created = engine.create_folder(ACCOUNT, "Temporary").await?;
    let applied = engine
        .execute(Command {
            target,
            change: Change::AddLabel(created),
        })
        .await?;
    assert!(matches!(applied, Outcome::Recorded { .. }));

    engine.delete_folder(ACCOUNT, created).await?;

    assert!(label_named(engine, "Temporary").await?.is_none());
    assert!(provider.custom_labels().is_empty());
    let message = engine.message(ACCOUNT, target.message_id).await?;
    assert!(!message.mailboxes.contains(&created));
    assert_eq!(message.state.folder, Folder::Inbox, "the message is kept");
    let page = engine
        .mailbox_page(ACCOUNT, created, PageRequest::newest(1)?)
        .await;
    assert!(matches!(page, Err(Error::MailboxNotFound)));
    Ok(())
}

#[tokio::test]
async fn only_labels_can_be_renamed_or_deleted() -> TestResult {
    let (test, _, _) = connected(Shape::Labels, true).await?;
    let engine = &test.engine;
    let mailboxes = engine.mailboxes(ACCOUNT).await?;
    let inbox = mailboxes
        .iter()
        .find(|mailbox| mailbox.name == "INBOX")
        .expect("inbox")
        .id;

    assert_eq!(
        engine.rename_folder(ACCOUNT, inbox, "Primary").await,
        Err(Error::MailboxNotFound)
    );
    assert_eq!(
        engine.delete_folder(ACCOUNT, inbox).await,
        Err(Error::MailboxNotFound)
    );
    assert_eq!(
        engine.delete_folder(ACCOUNT, MailboxId(999)).await,
        Err(Error::MailboxNotFound)
    );
    Ok(())
}

#[tokio::test]
async fn providers_or_accounts_without_label_management_refuse() -> TestResult {
    let (without_support, _, _) = connected(Shape::Labels, false).await?;
    assert_eq!(
        without_support.engine.create_folder(ACCOUNT, "X").await,
        Err(Error::OrganizeUnavailable)
    );

    let (folders, _, _) = connected(Shape::Folders, false).await?;
    assert_eq!(
        folders.engine.create_folder(ACCOUNT, "X").await,
        Err(Error::OrganizeUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn a_provider_with_one_folder_per_message_manages_folders_like_one_with_labels() -> TestResult
{
    let (test, provider, target) = connected(Shape::Folders, true).await?;
    let engine = &test.engine;

    let created = engine.create_folder(ACCOUNT, "Receipts").await?;
    assert_eq!(provider.custom_labels().len(), 1);
    engine.rename_folder(ACCOUNT, created, "Invoices").await?;
    assert_eq!(
        label_named(engine, "Invoices")
            .await?
            .map(|folder| folder.id),
        Some(created)
    );

    // A move replaces the folder the message was in.
    let moved = engine
        .execute(Command {
            target,
            change: Change::MoveToMailbox(created),
        })
        .await?;
    assert!(matches!(moved, Outcome::Recorded { .. }));
    let message = engine.message(ACCOUNT, target.message_id).await?;
    assert_eq!(message.mailboxes, vec![created]);
    Ok(())
}

#[tokio::test]
async fn deleting_a_folder_moves_its_messages_to_the_archive() -> TestResult {
    let (test, provider, target) = connected(Shape::Folders, true).await?;
    let engine = &test.engine;
    let created = engine.create_folder(ACCOUNT, "Receipts").await?;
    let moved = engine
        .execute(Command {
            target,
            change: Change::MoveToMailbox(created),
        })
        .await?;
    assert!(matches!(moved, Outcome::Recorded { .. }));
    let archive = engine
        .mailboxes(ACCOUNT)
        .await?
        .into_iter()
        .find(|mailbox| mailbox.role == Some(hotkey_engine::Role::Archive))
        .map(|mailbox| mailbox.id)
        .ok_or("the account has an Archive")?;

    engine.delete_folder(ACCOUNT, created).await?;

    assert!(label_named(engine, "Receipts").await?.is_none());
    assert!(provider.custom_labels().is_empty());
    let message = engine.message(ACCOUNT, target.message_id).await?;
    assert_eq!(
        message.mailboxes,
        vec![archive],
        "the message is kept in the Archive"
    );
    Ok(())
}

#[tokio::test]
async fn an_account_that_is_not_syncing_cannot_reach_the_provider() -> TestResult {
    let (test, _, _) = connected(Shape::Labels, true).await?;
    test.engine.stop_sync(ACCOUNT).await;

    assert_eq!(
        test.engine.create_folder(ACCOUNT, "Later").await,
        Err(Error::ProviderUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn a_failing_provider_changes_nothing_and_can_be_retried() -> TestResult {
    let (test, provider, _) = connected(Shape::Labels, true).await?;
    let engine = &test.engine;
    let before = engine.mailboxes(ACCOUNT).await?;

    provider.fail_next_folder_creation(ProviderError::Temporary);
    assert_eq!(
        engine.create_folder(ACCOUNT, "Retry").await,
        Err(Error::ProviderUnavailable)
    );
    assert_eq!(engine.mailboxes(ACCOUNT).await?, before);

    engine.create_folder(ACCOUNT, "Retry").await?;
    assert!(label_named(engine, "Retry").await?.is_some());
    Ok(())
}

#[tokio::test]
async fn spam_moves_and_restores_through_the_provider() -> TestResult {
    let (test, provider, target) = connected(Shape::Labels, false).await?;
    provider.enable_push();
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            SyncSettings {
                poll_interval: Duration::from_secs(3600),
                ..SyncSettings::default()
            },
            Arc::new(|_, _| {}),
        )
        .await?;
    let engine = &test.engine;

    let outcome = engine
        .execute(Command {
            target,
            change: Change::Move(Folder::Spam),
        })
        .await?;
    assert!(
        matches!(outcome, Outcome::Recorded { .. }),
        "moving to Spam must record a change"
    );
    let message = engine.message(ACCOUNT, target.message_id).await?;
    assert_eq!(message.state.folder, Folder::Spam);
    assert_eq!(
        engine.inbox(ACCOUNT, PageRequest::newest(1)?).await?.total,
        0
    );

    let not_spam = engine
        .execute(Command {
            target,
            change: Change::Move(Folder::Inbox),
        })
        .await?;
    assert!(matches!(not_spam, Outcome::Recorded { .. }));
    let restored = engine.message(ACCOUNT, target.message_id).await?;
    assert_eq!(restored.state.folder, Folder::Inbox);
    Ok(())
}

#[tokio::test]
async fn a_label_deleted_elsewhere_leaves_the_account_and_messages_keep_other_mailboxes()
-> TestResult {
    let (test, provider, target) = connected(Shape::Labels, true).await?;
    let engine = &test.engine;
    let receipts = engine.create_folder(ACCOUNT, "Receipts").await?;
    let applied = engine
        .execute(Command {
            target,
            change: Change::AddLabel(receipts),
        })
        .await?;
    assert!(matches!(applied, Outcome::Recorded { .. }));
    let inbox = engine.mailboxes(ACCOUNT).await?[0].id;
    let before = engine.message(ACCOUNT, target.message_id).await?;
    assert!(before.mailboxes.contains(&receipts) && before.mailboxes.contains(&inbox));

    // Another client deletes the label; this one only learns of it by syncing.
    provider.delete_folder("Label_1").await?;
    engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;

    assert!(label_named(engine, "Receipts").await?.is_none());
    assert!(label_named(engine, "Projects").await?.is_some());
    let after = engine.message(ACCOUNT, target.message_id).await?;
    assert!(!after.mailboxes.contains(&receipts));
    assert!(after.mailboxes.contains(&inbox), "the Inbox is kept");

    // A repeated pass changes nothing further.
    engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;
    assert_eq!(
        engine.message(ACCOUNT, target.message_id).await?.mailboxes,
        after.mailboxes
    );
    Ok(())
}

#[tokio::test]
async fn a_folder_provider_without_an_archive_refuses_to_delete_a_folder_that_holds_mail()
-> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Folders));
    provider.enable_folder_management();
    provider.omit_archive();
    provider.deliver("m", "Fixture", 2);
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            SyncSettings {
                poll_interval: Duration::from_secs(3600),
                ..SyncSettings::default()
            },
            Arc::new(|_, _| {}),
        )
        .await?;
    let created = test.engine.create_folder(ACCOUNT, "Receipts").await?;

    let id = test
        .engine
        .inbox(ACCOUNT, PageRequest::newest(1)?)
        .await?
        .messages[0]
        .id;
    let moved = test
        .engine
        .execute(Command {
            target: MessageTarget {
                account_id: ACCOUNT,
                message_id: id,
            },
            change: Change::MoveToMailbox(created),
        })
        .await?;
    assert!(matches!(moved, Outcome::Recorded { .. }));

    // Mail must never be deleted with a folder, so with nowhere to keep it nothing happens.
    assert_eq!(
        test.engine.delete_folder(ACCOUNT, created).await,
        Err(Error::FolderRejected)
    );
    assert!(label_named(&test.engine, "Receipts").await?.is_some());
    assert_eq!(provider.custom_labels().len(), 1);
    assert_eq!(test.engine.message(ACCOUNT, id).await?.mailboxes, [created]);
    Ok(())
}

#[tokio::test]
async fn fake_folder_deletion_reports_archive_arrival_to_saved_cursors() -> TestResult {
    let provider = FakeProvider::new(Shape::Folders);
    provider.enable_folder_management();
    let folder = provider.create_folder("Receipts").await?;
    assert!(provider.scopes().await?.contains(&folder.reference));
    provider.deliver_to("folder-fixture", "Fixture", 10, &[&folder.reference]);
    let cursor = provider.current_cursor("Archive").await?;

    provider.delete_folder(&folder.reference).await?;
    let changes = provider.changes_since("Archive", &cursor).await?;
    assert_eq!(changes.changed, ["folder-fixture"]);
    assert_eq!(
        provider
            .changes_since(&folder.reference, &cursor)
            .await?
            .removed,
        ["folder-fixture"]
    );
    assert!(!provider.scopes().await?.contains(&folder.reference));
    provider.delete_folder(&folder.reference).await?;
    assert!(
        provider
            .changes_since("Archive", &changes.cursor)
            .await?
            .changed
            .is_empty()
    );
    Ok(())
}
