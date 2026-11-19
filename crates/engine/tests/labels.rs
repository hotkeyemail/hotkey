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
        provider.enable_label_management();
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

    let created = engine.create_label(ACCOUNT, "  Receipts ").await?;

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
            engine.create_label(ACCOUNT, name).await,
            Err(Error::LabelRejected),
            "{name:?}"
        );
    }
    assert_eq!(engine.mailboxes(ACCOUNT).await?, before);

    // The provider has the last word on names it dislikes.
    provider.fail_next_request(ProviderError::Failed);
    assert_eq!(
        engine.create_label(ACCOUNT, "Refused").await,
        Err(Error::LabelRejected)
    );
    assert_eq!(engine.mailboxes(ACCOUNT).await?, before);

    engine.create_label(ACCOUNT, "Taxes").await?;
    assert_eq!(
        engine.create_label(ACCOUNT, "taxes").await,
        Err(Error::LabelRejected)
    );
    assert_eq!(engine.mailboxes(ACCOUNT).await?.len(), before.len() + 1);
    Ok(())
}

#[tokio::test]
async fn renaming_changes_the_name_everywhere_but_not_the_mailbox() -> TestResult {
    let (test, provider, _) = connected(Shape::Labels, true).await?;
    let engine = &test.engine;
    let created = engine.create_label(ACCOUNT, "Bills").await?;

    engine.rename_label(ACCOUNT, created, "Invoices").await?;

    let label = label_named(engine, "Invoices").await?.expect("renamed");
    assert_eq!(label.id, created);
    assert!(label_named(engine, "Bills").await?.is_none());
    assert_eq!(provider.custom_labels()[0].1, "Invoices");

    // Renaming to a name another label has is refused; to its own name is fine.
    engine.create_label(ACCOUNT, "Other").await?;
    assert_eq!(
        engine.rename_label(ACCOUNT, created, "other").await,
        Err(Error::LabelRejected)
    );
    engine.rename_label(ACCOUNT, created, "Invoices").await?;
    Ok(())
}

#[tokio::test]
async fn deleting_a_label_keeps_its_messages() -> TestResult {
    let (test, provider, target) = connected(Shape::Labels, true).await?;
    let engine = &test.engine;
    let created = engine.create_label(ACCOUNT, "Temporary").await?;
    let applied = engine
        .execute(Command {
            target,
            change: Change::AddLabel(created),
        })
        .await?;
    assert!(matches!(applied, Outcome::Recorded { .. }));

    engine.delete_label(ACCOUNT, created).await?;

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
        engine.rename_label(ACCOUNT, inbox, "Primary").await,
        Err(Error::MailboxNotFound)
    );
    assert_eq!(
        engine.delete_label(ACCOUNT, inbox).await,
        Err(Error::MailboxNotFound)
    );
    assert_eq!(
        engine.delete_label(ACCOUNT, MailboxId(999)).await,
        Err(Error::MailboxNotFound)
    );
    Ok(())
}

#[tokio::test]
async fn providers_or_accounts_without_label_management_refuse() -> TestResult {
    let (without_support, _, _) = connected(Shape::Labels, false).await?;
    assert_eq!(
        without_support.engine.create_label(ACCOUNT, "X").await,
        Err(Error::OrganizeUnavailable)
    );

    let (folders, _, _) = connected(Shape::Folders, true).await?;
    assert_eq!(
        folders.engine.create_label(ACCOUNT, "X").await,
        Err(Error::OrganizeUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn an_account_that_is_not_syncing_cannot_reach_the_provider() -> TestResult {
    let (test, _, _) = connected(Shape::Labels, true).await?;
    test.engine.stop_sync(ACCOUNT).await;

    assert_eq!(
        test.engine.create_label(ACCOUNT, "Later").await,
        Err(Error::ProviderUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn a_failing_provider_changes_nothing_and_can_be_retried() -> TestResult {
    let (test, provider, _) = connected(Shape::Labels, true).await?;
    let engine = &test.engine;
    let before = engine.mailboxes(ACCOUNT).await?;

    provider.fail_next_request(ProviderError::Temporary);
    assert_eq!(
        engine.create_label(ACCOUNT, "Retry").await,
        Err(Error::ProviderUnavailable)
    );
    assert_eq!(engine.mailboxes(ACCOUNT).await?, before);

    engine.create_label(ACCOUNT, "Retry").await?;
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
    let receipts = engine.create_label(ACCOUNT, "Receipts").await?;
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
    provider.delete_label("Label_1").await?;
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
