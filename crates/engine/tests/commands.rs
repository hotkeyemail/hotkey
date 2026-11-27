//! The core mail actions the specification lists, each as a typed command with a
//! receipt (or an explicit result) and an engine-side check of what the account
//! can do. See the audit table in `docs/archive/engine-remaining-plan.md`.
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{
    TestEngine, TestResult,
    fake_provider::{FakeProvider, Shape},
    profile,
};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Change, Command, Draft, Error, Folder, MessageTarget, Outcome, PageRequest,
    SyncSettings,
};

const ACCOUNT: AccountId = AccountId(1);

fn settings() -> SyncSettings {
    SyncSettings {
        poll_interval: Duration::from_secs(3600),
        ..SyncSettings::default()
    }
}

async fn connected(
    provider: &Arc<FakeProvider>,
) -> Result<(TestEngine, MessageTarget), Box<dyn std::error::Error>> {
    provider.deliver("m", "Fixture", 10);
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, provider, settings())
        .await?;
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(provider) as Arc<dyn MailProvider>,
            settings(),
            Arc::new(|_, _| {}),
        )
        .await?;
    let page = test.engine.inbox(ACCOUNT, PageRequest::newest(1)?).await?;
    let target = MessageTarget {
        account_id: ACCOUNT,
        message_id: page.messages[0].id,
    };
    Ok((test, target))
}

fn draft() -> Draft {
    Draft {
        to: "ana@example.test".into(),
        subject: "Plans".into(),
        body: "Noon.".into(),
        ..Draft::default()
    }
}

#[tokio::test]
async fn moving_into_a_label_leaves_the_inbox_and_its_receipt_undoes_it() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.enable_folder_management();
    let (test, target) = connected(&provider).await?;
    let engine = &test.engine;
    let receipts = engine.create_folder(ACCOUNT, "Receipts").await?;

    let outcome = engine
        .execute(Command {
            target,
            change: Change::MoveToMailbox(receipts),
        })
        .await?;
    let Outcome::Recorded { undo, .. } = outcome else {
        panic!("expected a receipt");
    };
    let moved = engine.message(ACCOUNT, target.message_id).await?;
    assert_eq!(moved.mailboxes, [receipts]);
    assert_eq!(moved.state.folder, Folder::Archive);

    assert_eq!(engine.execute(undo).await?, Outcome::Undone);
    let restored = engine.message(ACCOUNT, target.message_id).await?;
    assert_eq!(restored.state.folder, Folder::Inbox);
    assert!(!restored.mailboxes.contains(&receipts));
    Ok(())
}

#[tokio::test]
async fn moving_into_a_role_mailbox_or_an_unknown_one_is_refused() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let (test, target) = connected(&provider).await?;
    let engine = &test.engine;
    let inbox = engine.mailboxes(ACCOUNT).await?[0].id;
    for mailbox in [inbox, hotkey_engine::MailboxId(9_999)] {
        let result = engine
            .execute(Command {
                target,
                change: Change::MoveToMailbox(mailbox),
            })
            .await;
        assert!(
            matches!(
                result,
                Err(Error::OrganizeUnavailable | Error::MailboxNotFound)
            ),
            "{mailbox:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_connected_provider_that_cannot_send_refuses_to_queue_mail() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let (test, _) = connected(&provider).await?;
    assert_eq!(
        test.engine
            .send(ACCOUNT, &draft(), Duration::from_secs(60))
            .await
            .err(),
        Some(Error::SendUnavailable)
    );
    assert!(test.engine.outgoing(ACCOUNT).await?.is_empty());

    provider.enable_sending();
    test.engine
        .send(ACCOUNT, &draft(), Duration::from_secs(60))
        .await?;
    assert_eq!(test.engine.outgoing(ACCOUNT).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn an_account_without_organizing_refuses_every_organizing_command() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let test = TestEngine::new();
    let read_only = hotkey_engine::Capabilities {
        organize: false,
        ..provider.capabilities()
    };
    test.engine
        .open_account(ACCOUNT, profile("Read only", read_only))
        .await?;
    provider.deliver("m", "Fixture", 10);
    test.engine
        .synchronize_once(ACCOUNT, &provider, settings())
        .await?;
    let page = test.engine.inbox(ACCOUNT, PageRequest::newest(1)?).await?;
    let target = MessageTarget {
        account_id: ACCOUNT,
        message_id: page.messages[0].id,
    };
    let changes = [
        Change::Move(Folder::Archive),
        Change::Move(Folder::Trash),
        Change::Move(Folder::Spam),
        Change::SetUnread(false),
        Change::SetStarred(true),
    ];
    for change in changes {
        let result = test
            .engine
            .execute(Command {
                target,
                change: change.clone(),
            })
            .await;
        assert_eq!(result, Err(Error::OrganizeUnavailable), "{change:?}");
        let result = test
            .engine
            .execute_thread(ACCOUNT, page.messages[0].thread_id, change.clone())
            .await;
        assert_eq!(result.err(), Some(Error::OrganizeUnavailable), "{change:?}");
    }
    Ok(())
}
