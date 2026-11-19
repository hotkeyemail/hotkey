mod common;

use common::{
    TestEngine, TestResult,
    fake_provider::{FakeProvider, Shape},
    profile,
};
use hotkey_engine::provider::{MailProvider, ProviderError, RemoteDelta};
use hotkey_engine::{
    AccountId, Change, Command, Engine, Error, Folder, MessageTarget, OperationId, OperationState,
    Outcome, PageRequest, SyncFailure, SyncSettings,
};
use std::sync::Arc;

const ACCOUNT: AccountId = AccountId(1);
const SHAPES: [Shape; 2] = [Shape::Labels, Shape::Folders];

async fn synchronize(engine: &Engine, provider: &Arc<FakeProvider>) -> Result<(), SyncFailure> {
    engine
        .synchronize_once(ACCOUNT, provider, SyncSettings::default())
        .await
}

async fn setup(
    shape: Shape,
) -> Result<(TestEngine, Arc<FakeProvider>, MessageTarget), Box<dyn std::error::Error>> {
    let provider = Arc::new(FakeProvider::new(shape));
    provider.deliver("m", "Fixture", 10);
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    synchronize(&test.engine, &provider).await?;
    let page = test.engine.inbox(ACCOUNT, PageRequest::newest(1)?).await?;
    let target = MessageTarget {
        account_id: ACCOUNT,
        message_id: page.messages[0].id,
    };
    Ok((test, provider, target))
}

async fn record(
    engine: &Engine,
    target: MessageTarget,
    change: Change,
) -> Result<(OperationId, Command), Error> {
    let Outcome::Recorded { operation_id, undo } =
        engine.execute(Command { target, change }).await?
    else {
        panic!("test command should record a change");
    };
    Ok((operation_id, undo))
}

#[tokio::test]
async fn queued_undo_after_restart_restores_latest_confirmed_state() -> TestResult {
    for shape in SHAPES {
        let (test, provider, target) = setup(shape).await?;
        let (id, undo) = record(&test.engine, target, Change::Move(Folder::Archive)).await?;
        provider.mark_read("m");
        synchronize(&test.engine, &provider).await?;
        let reopened = Engine::new(test.accounts_directory.clone());
        reopened
            .open_account(ACCOUNT, profile("Test", provider.capabilities()))
            .await?;
        assert_eq!(reopened.outbox(ACCOUNT, None).await?.entries[0].id, id);
        assert_eq!(reopened.execute(undo.clone()).await?, Outcome::Undone);
        assert_eq!(
            reopened.execute(undo).await,
            Err(Error::OperationUnavailable)
        );
        let message = reopened.message(ACCOUNT, target.message_id).await?;
        assert_eq!(message.state.folder, Folder::Inbox);
        assert!(!message.state.unread);
        assert!(reopened.outbox(ACCOUNT, None).await?.entries.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn opposite_edits_coalesce_and_synced_undo_pushes_compensation() -> TestResult {
    for shape in SHAPES {
        let (test, provider, target) = setup(shape).await?;
        record(&test.engine, target, Change::Move(Folder::Archive)).await?;
        record(&test.engine, target, Change::Move(Folder::Inbox)).await?;
        let (_, undo_read) = record(&test.engine, target, Change::SetUnread(false)).await?;
        provider.enable_push();
        synchronize(&test.engine, &provider).await?;
        assert_eq!(
            provider.applied(),
            [("m".to_owned(), vec![RemoteDelta::SetUnread(false)])]
        );
        assert!(
            test.engine
                .outbox(ACCOUNT, None)
                .await?
                .entries
                .iter()
                .all(|entry| entry.state == OperationState::Synced)
        );
        assert_eq!(test.engine.execute(undo_read).await?, Outcome::Undone);
        synchronize(&test.engine, &provider).await?;
        assert_eq!(provider.applied()[1].1, [RemoteDelta::SetUnread(true)]);
        assert!(
            test.engine
                .message(ACCOUNT, target.message_id)
                .await?
                .state
                .unread
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_failure_rolls_back_its_effect_and_blocks_only_its_own_target() -> TestResult {
    for shape in SHAPES {
        let (test, provider, target) = setup(shape).await?;
        provider.deliver("other", "Other message", 20);
        synchronize(&test.engine, &provider).await?;
        let page = test.engine.inbox(ACCOUNT, PageRequest::newest(1)?).await?;
        let other = MessageTarget {
            account_id: ACCOUNT,
            message_id: page.messages[0].id,
        };
        let (failed, _) = record(&test.engine, target, Change::Move(Folder::Archive)).await?;
        // Record this later edit only after the first action has been attempted.
        provider.enable_push();
        provider.reject_next_apply();
        synchronize(&test.engine, &provider).await?;
        assert_eq!(
            test.engine
                .message(ACCOUNT, target.message_id)
                .await?
                .state
                .folder,
            Folder::Inbox
        );
        record(&test.engine, target, Change::SetUnread(false)).await?;
        record(&test.engine, other, Change::SetUnread(false)).await?;
        synchronize(&test.engine, &provider).await?;
        assert_eq!(
            provider
                .applied()
                .iter()
                .map(|call| call.0.as_str())
                .collect::<Vec<_>>(),
            ["m", "other"]
        );
        assert_eq!(
            test.engine
                .outbox(ACCOUNT, None)
                .await?
                .entries
                .iter()
                .find(|entry| entry.id == failed)
                .map(|entry| entry.state),
            Some(OperationState::Failed)
        );
        assert_eq!(
            test.engine
                .needs_attention(ACCOUNT)
                .await?
                .failed_operations,
            1
        );
        test.engine.retry_operation(ACCOUNT, failed).await?;
        synchronize(&test.engine, &provider).await?;
        assert_eq!(test.engine.needs_attention(ACCOUNT).await?.total(), 0);
        let message = test.engine.message(ACCOUNT, target.message_id).await?;
        assert_eq!(message.state.folder, Folder::Archive);
        assert!(!message.state.unread);
        assert_eq!(
            test.engine.unsent_work(ACCOUNT).await?.pending_operations,
            0
        );
    }
    Ok(())
}

#[tokio::test]
async fn replay_after_lost_reply_keeps_followups_ordered_and_preserves_message_identity()
-> TestResult {
    for shape in SHAPES {
        let (test, provider, target) = setup(shape).await?;
        let (_, undo_move) = record(&test.engine, target, Change::Move(Folder::Trash)).await?;
        provider.enable_push();
        provider.lose_next_apply_reply();
        assert_eq!(
            synchronize(&test.engine, &provider).await,
            Err(SyncFailure::Provider(ProviderError::Temporary))
        );
        assert_eq!(
            test.engine.execute(undo_move.clone()).await,
            Err(Error::OperationInProgress)
        );
        let reopened = Engine::new(test.accounts_directory.clone());
        reopened
            .open_account(ACCOUNT, profile("Test", provider.capabilities()))
            .await?;
        record(&reopened, target, Change::SetUnread(false)).await?;
        synchronize(&reopened, &provider).await?;
        let calls = provider.applied();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0], calls[1], "replay sends only the original batch");
        assert_eq!(calls[2].1, [RemoteDelta::SetUnread(false)]);

        assert_eq!(reopened.execute(undo_move).await?, Outcome::Undone);
        synchronize(&reopened, &provider).await?;
        let page = reopened.inbox(ACCOUNT, PageRequest::newest(5)?).await?;
        assert_eq!(page.total, 1);
        assert_eq!(page.messages[0].id, target.message_id);
        assert!(!page.messages[0].state.unread);
    }
    Ok(())
}

#[tokio::test]
async fn discarding_failed_work_unblocks_later_changes_on_the_same_message() -> TestResult {
    for shape in SHAPES {
        let (test, provider, target) = setup(shape).await?;
        let (failed, _) = record(&test.engine, target, Change::Move(Folder::Trash)).await?;
        provider.enable_push();
        provider.reject_next_apply();
        synchronize(&test.engine, &provider).await?;
        record(&test.engine, target, Change::SetUnread(false)).await?;
        test.engine.discard_operation(ACCOUNT, failed).await?;
        synchronize(&test.engine, &provider).await?;
        let current = test.engine.message(ACCOUNT, target.message_id).await?;
        assert_eq!(current.state.folder, Folder::Inbox);
        assert!(!current.state.unread);
        assert_eq!(provider.applied()[1].1, [RemoteDelta::SetUnread(false)]);
        assert_eq!(test.engine.outbox(ACCOUNT, None).await?.entries.len(), 1);
    }
    Ok(())
}

#[tokio::test]
async fn recording_an_edit_wakes_the_worker_and_pulls_the_result() -> TestResult {
    use hotkey_engine::SyncEvent;
    use std::{sync::Arc, time::Duration};
    use tokio::sync::mpsc;

    let (test, provider, target) = setup(Shape::Labels).await?;
    provider.enable_push();
    let (events, mut received) = mpsc::unbounded_channel();
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            SyncSettings {
                poll_interval: Duration::from_secs(3600),
                ..SyncSettings::default()
            },
            Arc::new(move |_, event| {
                if event == SyncEvent::Synchronized {
                    let _ = events.send(());
                }
            }),
        )
        .await?;
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(5), received.recv()).await?,
        Some(())
    );
    record(&test.engine, target, Change::SetUnread(false)).await?;
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(5), received.recv()).await?,
        Some(())
    );
    assert_eq!(provider.applied()[0].1, [RemoteDelta::SetUnread(false)]);
    assert_eq!(
        test.engine.outbox(ACCOUNT, None).await?.entries[0].state,
        OperationState::Synced
    );
    test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn outstanding_operations_are_pageable_and_finished_undo_history_is_bounded() -> TestResult {
    let (test, provider, target) = setup(Shape::Labels).await?;
    let (_, oldest) = record(&test.engine, target, Change::SetUnread(false)).await?;
    for index in 1..52 {
        record(&test.engine, target, Change::SetUnread(index % 2 != 0)).await?;
    }
    let latest = test.engine.outbox(ACCOUNT, None).await?;
    assert_eq!(latest.entries.len(), 50);
    let older = test
        .engine
        .outbox(ACCOUNT, Some(latest.older.ok_or("older cursor")?))
        .await?;
    assert_eq!(older.entries.len(), 2);
    assert!(older.older.is_none());
    provider.enable_push();
    synchronize(&test.engine, &provider).await?;
    let finished = test.engine.outbox(ACCOUNT, None).await?;
    assert_eq!(finished.entries.len(), 50);
    assert!(finished.older.is_none());
    assert!(
        finished
            .entries
            .iter()
            .all(|entry| entry.state == OperationState::Synced)
    );
    assert!(
        provider.applied().is_empty(),
        "opposite changes need no write"
    );
    assert_eq!(
        test.engine.execute(oldest).await,
        Err(Error::OperationUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn a_star_and_a_label_reach_the_provider_and_survive_the_next_sync() -> TestResult {
    let (test, provider, target) = setup(Shape::Labels).await?;
    provider.enable_push();
    let engine = &test.engine;
    let projects = engine
        .mailboxes(ACCOUNT)
        .await?
        .into_iter()
        .find(|mailbox| mailbox.name == "Projects")
        .ok_or("the fake has a Projects label")?
        .id;

    record(engine, target, Change::SetStarred(true)).await?;
    record(engine, target, Change::AddLabel(projects)).await?;
    let local = engine.message(ACCOUNT, target.message_id).await?;
    assert!(local.state.starred, "starring shows at once");
    assert!(local.mailboxes.contains(&projects));

    synchronize(engine, &provider).await?;

    let pushed: Vec<RemoteDelta> = provider
        .applied()
        .into_iter()
        .flat_map(|(_, deltas)| deltas)
        .collect();
    assert!(pushed.contains(&RemoteDelta::AddMailbox("STARRED".into())));
    assert!(pushed.contains(&RemoteDelta::AddMailbox("Projects".into())));
    let synced = engine.message(ACCOUNT, target.message_id).await?;
    assert!(
        synced.state.starred,
        "the provider's own state now says starred"
    );
    assert!(synced.mailboxes.contains(&projects));
    Ok(())
}

#[tokio::test]
async fn stars_and_labels_are_refused_where_the_provider_has_folders() -> TestResult {
    let (test, _provider, target) = setup(Shape::Folders).await?;
    let result = test
        .engine
        .execute(Command {
            target,
            change: Change::SetStarred(true),
        })
        .await;
    assert_eq!(result, Err(Error::OrganizeUnavailable));
    Ok(())
}
