mod common;

use common::{FULL_ACCESS, TestEngine, TestResult, label_mailboxes, profile, synthetic_message};
use hotkey_engine::{
    AccountId, Category, Change, Command, ConversationScope, Engine, Error, Folder, MailboxId,
    MailboxKind, MessageTarget, NewMailbox, NewMessage, PageRequest, ReminderChange, Role,
    StarColor, ThreadId,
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

/// The badge of `mailbox`: how many of its conversations have unread mail.
async fn badge(engine: &Engine, mailbox: MailboxId) -> Result<u32, Error> {
    Ok(engine
        .unread_counts(ACCOUNT)
        .await?
        .into_iter()
        .find(|count| count.mailbox == mailbox)
        .map_or(0, |count| count.conversations))
}

async fn unread_total(engine: &Engine, scope: ConversationScope<'_>) -> Result<u32, Error> {
    let newest = PageRequest::newest(10)?.unread_only(true);
    Ok(engine.conversation_page(scope, newest).await?.total)
}

/// Checks the one-account badge, the All Accounts badge and the unread list of the Inbox.
async fn assert_inbox_unread(engine: &Engine, inbox: MailboxId, expected: u32) -> TestResult {
    let own_list = ConversationScope::Mailbox {
        account: ACCOUNT,
        mailbox: None,
    };
    assert_eq!(badge(engine, inbox).await?, expected, "one-account badge");
    assert_eq!(
        unread_total(engine, ConversationScope::UnifiedInbox).await?,
        expected,
        "All Accounts badge"
    );
    assert_eq!(unread_total(engine, own_list).await?, expected, "list");
    Ok(())
}

#[tokio::test]
async fn the_inbox_badge_and_list_change_together_as_a_reminder_comes_and_goes() -> TestResult {
    let Fixture {
        test,
        inbox,
        threads,
    } = fixture().await?;
    let engine = &test.engine;
    assert_inbox_unread(engine, inbox, 3).await?;

    let change = engine.set_reminder(ACCOUNT, threads[1], 5_000, NOW).await?;
    assert_inbox_unread(engine, inbox, 2).await?;

    // Undoing the reminder and setting it again.
    engine
        .restore_reminder(ACCOUNT, threads[1], change, NOW)
        .await?;
    assert_inbox_unread(engine, inbox, 3).await?;
    engine.set_reminder(ACCOUNT, threads[1], 5_000, NOW).await?;

    // A due reminder is announced, and the conversation stays aside until it is opened.
    assert_eq!(engine.claim_due_reminder_alerts(ACCOUNT, 6_000).await?, 1);
    assert_inbox_unread(engine, inbox, 2).await?;
    engine.clear_reminder(ACCOUNT, threads[1]).await?;
    assert_inbox_unread(engine, inbox, 3).await?;

    // A reply ends the reminder.
    engine.set_reminder(ACCOUNT, threads[1], 5_000, NOW).await?;
    engine
        .add_messages(ACCOUNT, &[message(NOW + 1, "second", inbox)])
        .await?;
    assert_inbox_unread(engine, inbox, 3).await?;

    // A reminded conversation without unread mail was never in the badge.
    let _ = engine
        .execute_thread(ACCOUNT, threads[0], Change::SetUnread(false))
        .await?;
    engine.set_reminder(ACCOUNT, threads[0], 5_000, NOW).await?;
    assert_inbox_unread(engine, inbox, 2).await?;
    Ok(())
}

#[tokio::test]
async fn every_badge_equals_its_unread_list_with_and_without_reminders() -> TestResult {
    let test = TestEngine::new();
    let engine = &test.engine;
    engine
        .open_account(ACCOUNT, profile("Test", FULL_ACCESS))
        .await?;
    let extra = |name: &str, role, kind| NewMailbox {
        name: name.into(),
        role,
        kind,
        provider_ref: Some(name.into()),
        ..NewMailbox::default()
    };
    let mut mailboxes = label_mailboxes();
    mailboxes.extend([
        extra("Starred", Some(Role::Starred), MailboxKind::Label),
        extra("Red", None, MailboxKind::Star(StarColor::Red)),
        extra(
            "Promotions",
            None,
            MailboxKind::Category(Category::Promotions),
        ),
        extra("Social", None, MailboxKind::Category(Category::Social)),
        extra("Projects", None, MailboxKind::Label),
    ]);
    let ids = engine.add_mailboxes(ACCOUNT, &mailboxes).await?;
    let [inbox, trash, starred, red, promotions, social, projects] = ids[..] else {
        return Err("seven mailboxes".into());
    };
    let unread = |received_at, thread: &str, mailboxes: &[MailboxId]| NewMessage {
        mailboxes: mailboxes.to_vec(),
        ..message(received_at, thread, inbox)
    };
    let stored = engine
        .add_messages(
            ACCOUNT,
            &[
                unread(10, "everywhere", &[inbox, starred, promotions, projects]),
                unread(20, "red", &[inbox, red, promotions]),
                unread(30, "both-stars", &[inbox, starred, red]),
                unread(40, "plain", &[inbox]),
                // Archived mail keeps its category at the provider, but no category lists it.
                unread(50, "archived", &[promotions, social, projects]),
                // The Inbox message and the category message are different ones.
                unread(60, "split", &[inbox]),
                unread(61, "split", &[promotions]),
                unread(70, "trashed", &[trash]),
            ],
        )
        .await?;

    let list = |mailbox| ConversationScope::Mailbox {
        account: ACCOUNT,
        mailbox: Some(mailbox),
    };
    let expectations = [
        // (Inbox, Starred, Promotions, Projects) before any reminder, then with one on each
        // of the first two conversations.
        (None, (5, 3, 2, 2)),
        (Some(stored[0]), (4, 3, 1, 2)),
        (Some(stored[1]), (3, 3, 0, 2)),
    ];
    for (reminded, (in_inbox, in_starred, in_promotions, in_projects)) in expectations {
        if let Some(message) = reminded {
            let thread = engine.message(ACCOUNT, message).await?.thread_id;
            engine.set_reminder(ACCOUNT, thread, 5_000, NOW).await?;
        }
        for (mailbox, expected) in [
            (inbox, in_inbox),
            (trash, 1),
            (starred, in_starred),
            (red, 2),
            (promotions, in_promotions),
            (social, 0),
            (projects, in_projects),
        ] {
            assert_eq!(
                (
                    badge(engine, mailbox).await?,
                    unread_total(engine, list(mailbox)).await?
                ),
                (expected, expected),
                "badge and list of {mailbox:?} with a reminder on {reminded:?}"
            );
        }
        // A mailbox whose list is empty has no count at all.
        assert!(
            engine
                .unread_counts(ACCOUNT)
                .await?
                .iter()
                .all(|count| count.conversations > 0)
        );
    }
    Ok(())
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
