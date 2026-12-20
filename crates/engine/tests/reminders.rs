mod common;

use common::{FULL_ACCESS, TestEngine, TestResult, label_mailboxes, profile, synthetic_message};
use hotkey_engine::{
    AccountId, Change, Command, ConversationScope, Engine, Error, Folder, MailboxId, MessageTarget,
    NewMessage, PageRequest, ReminderChange, ThreadId,
};

const ACCOUNT: AccountId = AccountId(1);
const NOW: i64 = 1_000;

struct Fixture {
    test: TestEngine,
    inbox: MailboxId,
    threads: Vec<ThreadId>,
}

fn message(received_at: i64, thread: &str, inbox: MailboxId) -> NewMessage {
    NewMessage {
        received_at,
        provider_thread: Some(thread.to_owned()),
        subject: format!("Subject {thread}"),
        ..synthetic_message(1, "Test", &[inbox])
    }
}

async fn fixture() -> Result<Fixture, Box<dyn std::error::Error>> {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", FULL_ACCESS))
        .await?;
    let mailboxes = test
        .engine
        .add_mailboxes(ACCOUNT, &label_mailboxes())
        .await?;
    let inbox = mailboxes[0];
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, "first", inbox),
                message(20, "second", inbox),
                message(30, "third", inbox),
            ],
        )
        .await?;
    let mut threads = Vec::new();
    for id in ids {
        threads.push(test.engine.message(ACCOUNT, id).await?.thread_id);
    }
    Ok(Fixture {
        test,
        inbox,
        threads,
    })
}

async fn inbox_subjects(engine: &Engine) -> Result<Vec<String>, Error> {
    let page = engine
        .conversation_page(
            ConversationScope::Mailbox {
                account: ACCOUNT,
                mailbox: None,
            },
            PageRequest::newest(10)?,
        )
        .await?;
    Ok(page
        .conversations
        .iter()
        .map(|conversation| conversation.latest.subject.clone())
        .collect())
}

#[tokio::test]
async fn a_reminded_conversation_leaves_the_inbox_and_returns_when_cleared() -> TestResult {
    let Fixture { test, threads, .. } = fixture().await?;
    let engine = &test.engine;
    assert_eq!(inbox_subjects(engine).await?.len(), 3);

    engine.set_reminder(ACCOUNT, threads[1], 5_000, NOW).await?;
    assert_eq!(
        inbox_subjects(engine).await?,
        ["Subject third", "Subject first"]
    );
    let page = engine
        .conversation_page(
            ConversationScope::Mailbox {
                account: ACCOUNT,
                mailbox: None,
            },
            PageRequest::newest(10)?,
        )
        .await?;
    assert_eq!(page.total, 2);

    engine.clear_reminder(ACCOUNT, threads[1]).await?;
    assert_eq!(inbox_subjects(engine).await?.len(), 3);
    Ok(())
}

#[tokio::test]
async fn setting_a_reminder_reports_the_previous_time_and_undoes_to_it() -> TestResult {
    let Fixture { test, threads, .. } = fixture().await?;
    let engine = &test.engine;
    let first = engine.set_reminder(ACCOUNT, threads[0], 2_000, NOW).await?;
    assert_eq!(first.previous_due_at, None);
    let moved = engine.set_reminder(ACCOUNT, threads[0], 9_000, NOW).await?;
    assert_eq!(moved.previous_due_at, Some(2_000));
    assert_eq!(engine.reminders(None, false).await?[0].due_at, 9_000);

    engine
        .restore_reminder(ACCOUNT, threads[0], moved, NOW)
        .await?;
    assert_eq!(engine.reminders(None, false).await?[0].due_at, 2_000);

    engine
        .restore_reminder(ACCOUNT, threads[0], first, NOW)
        .await?;
    assert!(engine.reminders(None, false).await?.is_empty());
    assert_eq!(
        engine.clear_reminder(ACCOUNT, threads[0]).await?,
        ReminderChange {
            previous_due_at: None
        }
    );
    Ok(())
}

#[tokio::test]
async fn reminders_list_soonest_first_and_count_the_due_ones() -> TestResult {
    let Fixture { test, threads, .. } = fixture().await?;
    let engine = &test.engine;
    engine.set_reminder(ACCOUNT, threads[0], 3_000, NOW).await?;
    engine.set_reminder(ACCOUNT, threads[1], 500, NOW).await?;
    engine.set_reminder(ACCOUNT, threads[2], 900, NOW).await?;

    let all = engine.reminders(None, false).await?;
    assert_eq!(
        all.iter()
            .map(|reminder| reminder.due_at)
            .collect::<Vec<_>>(),
        [500, 900, 3_000]
    );
    let due = engine.reminders(Some(NOW), false).await?;
    assert_eq!(due.len(), 2);
    assert_eq!(due[0].conversation.latest.subject, "Subject second");

    let counts = engine.reminder_counts(NOW).await?;
    assert_eq!((counts.total, counts.due), (3, 2));
    Ok(())
}

#[tokio::test]
async fn the_reminder_page_counts_and_filters_beyond_the_listed_rows() -> TestResult {
    let Fixture { test, inbox, .. } = fixture().await?;
    let engine = &test.engine;
    let mail: Vec<NewMessage> = (0..201)
        .map(|index| NewMessage {
            unread: index == 200,
            ..message(100 + index, &format!("bulk-{index}"), inbox)
        })
        .collect();
    let ids = engine.add_messages(ACCOUNT, &mail).await?;
    for (due_at, id) in (2_000..).zip(ids) {
        let thread = engine.message(ACCOUNT, id).await?.thread_id;
        engine.set_reminder(ACCOUNT, thread, due_at, NOW).await?;
    }

    // The list is one page, whatever size is asked for.
    let newest = PageRequest::newest(10)?;
    let every = engine
        .conversation_page(ConversationScope::Reminders, newest)
        .await?;
    assert_eq!((every.conversations.len(), every.total), (200, 201));

    // The only unread conversation is the last one due, so it is not among the rows above.
    let unread = engine
        .conversation_page(ConversationScope::Reminders, newest.unread_only(true))
        .await?;
    assert_eq!((unread.conversations.len(), unread.total), (1, 1));
    assert_eq!(engine.reminders(None, true).await?[0].due_at, 2_200);
    assert_eq!(unread.conversations[0].latest.subject, "Subject bulk-200");
    Ok(())
}

#[tokio::test]
async fn reminders_of_every_account_share_one_order_and_one_count() -> TestResult {
    const OTHER_ACCOUNT: AccountId = AccountId(2);
    let Fixture { test, threads, .. } = fixture().await?;
    let engine = &test.engine;
    engine
        .open_account(OTHER_ACCOUNT, profile("Other", FULL_ACCESS))
        .await?;
    let inbox = engine
        .add_mailboxes(OTHER_ACCOUNT, &label_mailboxes())
        .await?[0];
    let ids = engine
        .add_messages(OTHER_ACCOUNT, &[message(40, "other", inbox)])
        .await?;
    let other = engine.message(OTHER_ACCOUNT, ids[0]).await?.thread_id;
    engine.set_reminder(ACCOUNT, threads[0], 2_000, NOW).await?;
    engine
        .set_reminder(OTHER_ACCOUNT, other, 3_000, NOW)
        .await?;
    engine.set_reminder(ACCOUNT, threads[1], 4_000, NOW).await?;

    let page = engine
        .conversation_page(ConversationScope::Reminders, PageRequest::newest(10)?)
        .await?;
    let listed: Vec<_> = page
        .conversations
        .iter()
        .map(|conversation| (conversation.account_id, conversation.thread_id))
        .collect();
    assert_eq!(
        listed,
        [
            (ACCOUNT, threads[0]),
            (OTHER_ACCOUNT, other),
            (ACCOUNT, threads[1])
        ]
    );
    assert_eq!(page.total, 3);
    Ok(())
}

#[tokio::test]
async fn a_reminder_for_a_missing_thread_is_refused() -> TestResult {
    let Fixture { test, .. } = fixture().await?;
    assert!(matches!(
        test.engine
            .set_reminder(ACCOUNT, ThreadId(9_999), 5_000, NOW)
            .await,
        Err(Error::MessageNotFound)
    ));
    Ok(())
}

#[tokio::test]
async fn a_newer_message_ends_the_reminder_and_an_older_one_does_not() -> TestResult {
    let Fixture {
        test,
        inbox,
        threads,
    } = fixture().await?;
    let engine = &test.engine;
    engine.set_reminder(ACCOUNT, threads[0], 5_000, 100).await?;

    engine
        .add_messages(ACCOUNT, &[message(50, "first", inbox)])
        .await?;
    assert_eq!(engine.reminders(None, false).await?.len(), 1);

    engine
        .add_messages(ACCOUNT, &[message(150, "first", inbox)])
        .await?;
    assert!(engine.reminders(None, false).await?.is_empty());
    assert_eq!(inbox_subjects(engine).await?.len(), 3);
    Ok(())
}

#[tokio::test]
async fn leaving_the_inbox_ends_the_reminder() -> TestResult {
    let Fixture { test, threads, .. } = fixture().await?;
    let engine = &test.engine;
    engine.set_reminder(ACCOUNT, threads[0], 5_000, NOW).await?;
    engine.set_reminder(ACCOUNT, threads[1], 5_000, NOW).await?;

    let _ = engine
        .execute_thread(ACCOUNT, threads[0], Change::Move(Folder::Archive))
        .await?;
    let remaining = engine.reminders(None, false).await?;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].conversation.thread_id, threads[1]);

    let _ = engine
        .execute_thread(ACCOUNT, threads[1], Change::SetUnread(false))
        .await?;
    assert_eq!(engine.reminders(None, false).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn naming_the_inbox_by_its_mailbox_hides_reminded_conversations_too() -> TestResult {
    let Fixture {
        test,
        threads,
        inbox,
    } = fixture().await?;
    let engine = &test.engine;
    engine.set_reminder(ACCOUNT, threads[1], 5_000, NOW).await?;

    let page = engine
        .conversation_page(
            ConversationScope::Mailbox {
                account: ACCOUNT,
                mailbox: Some(inbox),
            },
            PageRequest::newest(10)?,
        )
        .await?;

    assert_eq!(page.total, 2);
    assert_eq!(page.conversations.len(), 2);
    Ok(())
}

#[tokio::test]
async fn archiving_one_inbox_message_keeps_the_reminder_while_another_remains() -> TestResult {
    let Fixture {
        test,
        threads,
        inbox,
    } = fixture().await?;
    let engine = &test.engine;
    let ids = engine
        .add_messages(ACCOUNT, &[message(40, "first", inbox)])
        .await?;
    engine.set_reminder(ACCOUNT, threads[0], 5_000, NOW).await?;

    let _ = engine
        .execute(Command {
            target: MessageTarget {
                account_id: ACCOUNT,
                message_id: ids[0],
            },
            change: Change::Move(Folder::Archive),
        })
        .await?;
    assert_eq!(engine.reminders(None, false).await?.len(), 1);

    let _ = engine
        .execute_thread(ACCOUNT, threads[0], Change::Move(Folder::Archive))
        .await?;
    assert!(engine.reminders(None, false).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_due_reminder_is_claimed_once_until_its_time_is_set_again() -> TestResult {
    let Fixture { test, threads, .. } = fixture().await?;
    let engine = &test.engine;
    engine.set_reminder(ACCOUNT, threads[0], 2_000, NOW).await?;
    engine.set_reminder(ACCOUNT, threads[1], 9_000, NOW).await?;

    assert_eq!(engine.claim_due_reminder_alerts(ACCOUNT, 1_500).await?, 0);
    assert_eq!(engine.claim_due_reminder_alerts(ACCOUNT, 3_000).await?, 1);
    assert_eq!(engine.claim_due_reminder_alerts(ACCOUNT, 3_000).await?, 0);
    assert_eq!(engine.claim_due_reminder_alerts(ACCOUNT, 10_000).await?, 1);

    engine.set_reminder(ACCOUNT, threads[0], 4_000, NOW).await?;
    assert_eq!(engine.claim_due_reminder_alerts(ACCOUNT, 10_000).await?, 1);
    Ok(())
}
