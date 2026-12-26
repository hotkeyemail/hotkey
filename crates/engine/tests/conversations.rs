//! Conversation lists, thread reading, thread organizing and unread counts.
mod common;

use std::sync::Arc;

use common::fake_provider::{FakeProvider, Shape};
use common::{FULL_ACCESS, TestEngine, TestResult, label_mailboxes, profile, synthetic_message};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Category, Change, ConversationPage, ConversationScope, Engine, Error, Folder,
    MailboxId, MailboxKind, MessageId, NewMailbox, NewMessage, PageCursor, PagePosition,
    PageRequest, Role, SyncCoverage, SyncSettings, ThreadId,
};

const ACCOUNT: AccountId = AccountId(1);
const OTHER_ACCOUNT: AccountId = AccountId(2);
const BROKEN_ACCOUNT: AccountId = AccountId(3);

/// An account with an Inbox (mailbox 1) and Trash (mailbox 2), and no mail yet.
async fn open_account(test: &TestEngine, account: AccountId) -> Result<[MailboxId; 2], Error> {
    test.engine
        .open_account(account, profile("Test", FULL_ACCESS))
        .await?;
    let mailboxes = test
        .engine
        .add_mailboxes(account, &label_mailboxes())
        .await?;
    Ok([mailboxes[0], mailboxes[1]])
}

fn message(received_at: i64, thread: Option<&str>, mailboxes: &[MailboxId]) -> NewMessage {
    NewMessage {
        received_at,
        provider_thread: thread.map(str::to_owned),
        subject: format!("Subject {received_at}"),
        ..synthetic_message(1, "Test", mailboxes)
    }
}

fn newest(limit: u32) -> Result<PageRequest, Error> {
    PageRequest::newest(limit)
}

fn inbox_of(account: AccountId) -> ConversationScope<'static> {
    ConversationScope::Mailbox {
        account,
        mailbox: None,
    }
}

fn arrivals(page: &ConversationPage) -> Vec<i64> {
    page.conversations
        .iter()
        .map(|conversation| conversation.latest.received_at)
        .collect()
}

/// The position of the page after this one.
fn next_position(page: &ConversationPage) -> Result<PagePosition, &'static str> {
    let cursor = page.older.ok_or("the page has an older one")?;
    Ok(PagePosition::OlderThan(cursor))
}

#[tokio::test]
async fn a_thread_is_one_row_showing_its_newest_message_in_the_mailbox() -> TestResult {
    let test = TestEngine::new();
    let [inbox, trash] = open_account(&test, ACCOUNT).await?;
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, Some("thread-a"), &[inbox]),
                message(20, Some("thread-a"), &[inbox]),
                message(30, Some("thread-a"), &[inbox]),
                message(25, Some("thread-b"), &[inbox]),
                // Newer than anything in the Inbox, but not in the Inbox itself.
                message(40, Some("thread-c"), &[inbox]),
                message(50, Some("thread-c"), &[trash]),
                message(5, None, &[inbox]),
            ],
        )
        .await?;

    let page = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(10)?)
        .await?;

    assert_eq!(arrivals(&page), [40, 30, 25, 5]);
    assert_eq!(page.total, 4);
    let counts: Vec<(u32, u32)> = page
        .conversations
        .iter()
        .map(|conversation| (conversation.message_count, conversation.unread_count))
        .collect();
    // Thread C counts its Trash message too: the reader shows the whole thread.
    assert_eq!(counts, [(2, 2), (3, 3), (1, 1), (1, 1)]);
    assert!(page.conversations.iter().all(|c| c.account_id == ACCOUNT));
    Ok(())
}

#[tokio::test]
async fn conversation_pages_walk_older_without_gaps() -> TestResult {
    let test = TestEngine::new();
    let [inbox, _] = open_account(&test, ACCOUNT).await?;
    let messages: Vec<NewMessage> = (1..=5)
        .map(|index| message(index * 10, Some(&format!("thread-{index}")), &[inbox]))
        .collect();
    test.engine.add_messages(ACCOUNT, &messages).await?;

    let first = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(2)?)
        .await?;
    assert_eq!(arrivals(&first), [50, 40]);
    let second = test
        .engine
        .conversation_page(
            inbox_of(ACCOUNT),
            PageRequest::new(next_position(&first)?, 2)?,
        )
        .await?;
    assert_eq!(arrivals(&second), [30, 20]);
    let third = test
        .engine
        .conversation_page(
            inbox_of(ACCOUNT),
            PageRequest::new(next_position(&second)?, 2)?,
        )
        .await?;
    assert_eq!(arrivals(&third), [10]);
    assert!(third.older.is_none());
    Ok(())
}

#[tokio::test]
async fn the_inbox_lists_its_own_conversations_newest_first() -> TestResult {
    let test = TestEngine::new();
    let [inbox, trash] = open_account(&test, ACCOUNT).await?;
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, None, &[inbox]),
                message(30, None, &[inbox]),
                message(20, None, &[trash]),
            ],
        )
        .await?;

    let page = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(10)?)
        .await?;

    assert_eq!((arrivals(&page), page.total), (vec![30, 10], 2));
    assert!(page.older.is_none(), "everything is on the one page");
    Ok(())
}

#[tokio::test]
async fn new_mail_does_not_shift_an_older_page() -> TestResult {
    let test = TestEngine::new();
    let [inbox, _] = open_account(&test, ACCOUNT).await?;
    let messages: Vec<NewMessage> = (1..=6)
        .map(|index| message(index * 10, None, &[inbox]))
        .collect();
    test.engine.add_messages(ACCOUNT, &messages).await?;
    let first = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(3)?)
        .await?;

    // Mail arrives while the first page is showing.
    test.engine
        .add_messages(ACCOUNT, &[message(100, None, &[inbox])])
        .await?;

    let second = test
        .engine
        .conversation_page(
            inbox_of(ACCOUNT),
            PageRequest::new(next_position(&first)?, 3)?,
        )
        .await?;
    assert_eq!(
        arrivals(&second),
        [30, 20, 10],
        "no conversation repeats or goes missing"
    );
    Ok(())
}

/// Reads every page of the mailbox, the newest first. `expected` holds the message each
/// conversation shows, newest first.
async fn assert_pages_hold(
    engine: &Engine,
    mailbox: MailboxId,
    page_size: u32,
    expected: &[MessageId],
) -> TestResult {
    let scope = ConversationScope::Mailbox {
        account: ACCOUNT,
        mailbox: Some(mailbox),
    };
    let mut pages = expected.chunks(usize::try_from(page_size)?).peekable();
    let mut position = PagePosition::Newest;
    while let Some(expected_rows) = pages.next() {
        let page = engine
            .conversation_page(scope, PageRequest::new(position, page_size)?)
            .await?;
        let rows: Vec<MessageId> = page.conversations.iter().map(|row| row.latest.id).collect();
        assert_eq!(rows, expected_rows);
        assert_eq!(usize::try_from(page.total)?, expected.len());
        // The cursor is the page's last row, and the last page has none.
        let older = page.older.map(|cursor| cursor.message_id);
        let has_older = pages.peek().is_some();
        assert_eq!(older, expected_rows.last().copied().filter(|_| has_older));
        if has_older {
            position = next_position(&page)?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn dense_and_sparse_folders_page_across_ties_and_grouped_messages() -> TestResult {
    let test = TestEngine::new();
    let [inbox, _] = open_account(&test, ACCOUNT).await?;
    let label = NewMailbox {
        name: "Projects".into(),
        provider_ref: Some("Label_1".into()),
        ..NewMailbox::default()
    };
    let projects = test.engine.add_mailboxes(ACCOUNT, &[label]).await?[0];

    // 240 Inbox conversations, up to seven arriving at once. Every 40th began with two
    // much older Projects messages that share an arrival time, also across threads.
    let mut messages = Vec::new();
    let mut inbox_rows = Vec::new();
    let mut project_rows = Vec::new();
    for index in 1..=240 {
        let thread = format!("thread-{index}");
        if index % 40 == 0 {
            messages.push(message(index / 100, Some(&thread), &[projects]));
            project_rows.push(messages.len());
            messages.push(message(index / 100, Some(&thread), &[inbox, projects]));
        }
        inbox_rows.push(messages.len());
        messages.push(message(1_000 + index / 7, Some(&thread), &[inbox]));
    }
    let ids = test.engine.add_messages(ACCOUNT, &messages).await?;
    let newest_first =
        |rows: &[usize]| -> Vec<MessageId> { rows.iter().rev().map(|&row| ids[row]).collect() };
    let dense = newest_first(&inbox_rows);
    let sparse = newest_first(&project_rows);
    assert_eq!((dense.len(), sparse.len()), (240, 6));

    // The first size of each folder fills its last page; the second leaves it partial.
    for (mailbox, page_size, expected) in [
        (inbox, 60, &dense),
        (inbox, 50, &dense),
        (projects, 3, &sparse),
        (projects, 5, &sparse),
    ] {
        assert_pages_hold(&test.engine, mailbox, page_size, expected).await?;
    }
    Ok(())
}

#[tokio::test]
async fn a_large_inbox_pages_without_gaps_or_repeats() -> TestResult {
    let test = TestEngine::new();
    let [inbox, trash] = open_account(&test, ACCOUNT).await?;
    // Seven Inbox messages arrive at once, each beside one in Trash.
    let messages: Vec<NewMessage> = (1..=2_500)
        .flat_map(|index| [inbox, trash].map(|mailbox| message(index / 7, None, &[mailbox])))
        .collect();
    let ids = test.engine.add_messages(ACCOUNT, &messages).await?;
    let expected: Vec<MessageId> = ids.into_iter().step_by(2).rev().collect();

    // The first size fills the last page; the second leaves it partial.
    assert_pages_hold(&test.engine, inbox, 100, &expected).await?;
    assert_pages_hold(&test.engine, inbox, 99, &expected).await
}

#[tokio::test]
async fn the_unread_filter_keeps_conversations_with_unread_mail() -> TestResult {
    let test = TestEngine::new();
    let [inbox, _] = open_account(&test, ACCOUNT).await?;
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, Some("thread-a"), &[inbox]),
                message(20, Some("thread-a"), &[inbox]),
                message(30, Some("thread-b"), &[inbox]),
            ],
        )
        .await?;
    // Thread A keeps one unread message, so it stays; thread B is fully read.
    mark_read(&test.engine, ids[0]).await?;
    mark_read(&test.engine, ids[2]).await?;

    let unread = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(10)?.unread_only(true))
        .await?;

    assert_eq!(arrivals(&unread), [20]);
    assert_eq!(unread.total, 1);
    assert_eq!(unread.conversations[0].unread_count, 1);
    Ok(())
}

#[tokio::test]
async fn unread_pages_hold_and_count_only_unread_conversations() -> TestResult {
    assert_unread_pages(30, 3, [30, 27, 24, 21], 10).await
}

#[tokio::test]
async fn sparse_unread_mail_pages_across_a_large_inbox() -> TestResult {
    assert_unread_pages(2_100, 50, [2_100, 2_050, 2_000, 1_950], 42).await
}

async fn assert_unread_pages(count: i64, step: i64, expected: [i64; 4], total: u32) -> TestResult {
    let test = TestEngine::new();
    let [inbox, _] = open_account(&test, ACCOUNT).await?;
    let messages: Vec<NewMessage> = (1..=count)
        .map(|index| NewMessage {
            unread: index % step == 0,
            ..message(index, None, &[inbox])
        })
        .collect();
    test.engine.add_messages(ACCOUNT, &messages).await?;

    let first = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(2)?.unread_only(true))
        .await?;
    assert_eq!(
        (arrivals(&first), first.total),
        (expected[..2].to_vec(), total)
    );
    let second = test
        .engine
        .conversation_page(
            inbox_of(ACCOUNT),
            PageRequest::new(next_position(&first)?, 2)?.unread_only(true),
        )
        .await?;
    assert_eq!(
        (arrivals(&second), second.total),
        (expected[2..].to_vec(), total)
    );
    let mut listed = first.conversations.iter().chain(&second.conversations);
    assert!(listed.all(|row| row.latest.state.unread && row.unread_count == 1));
    let everything = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(2)?)
        .await?;
    assert_eq!(
        i64::from(everything.total),
        count,
        "the unfiltered list is unchanged"
    );
    Ok(())
}

async fn mark_read(engine: &Engine, message: MessageId) -> Result<(), Error> {
    let command = hotkey_engine::Command {
        target: common::target(ACCOUNT.0, message.0),
        change: Change::SetUnread(false),
    };
    engine.execute(command).await.map(|_| ())
}

#[tokio::test]
async fn a_single_account_list_reports_unknown_mailboxes_and_foreign_cursors() -> TestResult {
    let test = TestEngine::new();
    open_account(&test, ACCOUNT).await?;
    open_account(&test, OTHER_ACCOUNT).await?;

    let unknown_mailbox = ConversationScope::Mailbox {
        account: ACCOUNT,
        mailbox: Some(MailboxId(999)),
    };
    let result = test
        .engine
        .conversation_page(unknown_mailbox, newest(10)?)
        .await;
    assert!(matches!(result, Err(Error::MailboxNotFound)));

    let foreign = PagePosition::OlderThan(PageCursor {
        received_at: 0,
        account_id: OTHER_ACCOUNT,
        message_id: MessageId(1),
    });
    let result = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), PageRequest::new(foreign, 10)?)
        .await;
    assert!(matches!(result, Err(Error::InvalidPage)));
    Ok(())
}

#[tokio::test]
async fn the_unified_inbox_merges_accounts_and_pages_across_equal_arrival_times() -> TestResult {
    let test = TestEngine::new();
    let [first_inbox, _] = open_account(&test, ACCOUNT).await?;
    let [second_inbox, _] = open_account(&test, OTHER_ACCOUNT).await?;
    // Three conversations in each account arrive at the same instant, with a newer and
    // an older one around them, so the page boundary falls inside the tie.
    for (account, inbox) in [(ACCOUNT, first_inbox), (OTHER_ACCOUNT, second_inbox)] {
        let messages: Vec<NewMessage> = [200, 100, 100, 100, 50]
            .into_iter()
            .enumerate()
            .map(|(index, received_at)| {
                message(received_at, Some(&format!("thread-{index}")), &[inbox])
            })
            .collect();
        test.engine.add_messages(account, &messages).await?;
    }

    let mut seen = Vec::new();
    let mut position = PagePosition::Newest;
    for _ in 0..10 {
        let page = test
            .engine
            .conversation_page(
                ConversationScope::UnifiedInbox,
                PageRequest::new(position, 3)?,
            )
            .await?;
        assert_eq!(page.total, 10);
        seen.extend(page.conversations.iter().map(|conversation| {
            (
                conversation.latest.received_at,
                conversation.account_id,
                conversation.latest.id,
            )
        }));
        match page.older {
            Some(cursor) => position = PagePosition::OlderThan(cursor),
            None => break,
        }
    }

    // Newest first; among equal arrival times the later account, then the later ID.
    let mut expected = seen.clone();
    expected.sort_by(|left, right| right.cmp(left));
    assert_eq!(seen, expected);
    assert_eq!(seen.len(), 10, "no conversation is skipped or repeated");
    let accounts: Vec<AccountId> = seen.iter().map(|(_, account, _)| *account).collect();
    assert!(accounts.contains(&ACCOUNT) && accounts.contains(&OTHER_ACCOUNT));
    Ok(())
}

#[tokio::test]
async fn reading_a_thread_lists_its_messages_oldest_first() -> TestResult {
    let test = TestEngine::new();
    let [inbox, trash] = open_account(&test, ACCOUNT).await?;
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                message(30, Some("thread-a"), &[inbox]),
                message(10, Some("thread-a"), &[inbox]),
                message(20, Some("thread-a"), &[trash]),
                message(15, Some("thread-b"), &[inbox]),
            ],
        )
        .await?;
    let page = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(10)?)
        .await?;
    let thread = page.conversations[0].thread_id;

    let messages = test.engine.thread(ACCOUNT, thread).await?;

    let arrivals: Vec<i64> = messages.iter().map(|message| message.received_at).collect();
    assert_eq!(arrivals, [10, 20, 30]);
    assert!(matches!(
        test.engine.thread(ACCOUNT, ThreadId(999)).await,
        Err(Error::MessageNotFound)
    ));
    assert!(matches!(
        test.engine.thread(OTHER_ACCOUNT, thread).await,
        Err(Error::UnknownAccount)
    ));
    Ok(())
}

#[tokio::test]
async fn archiving_a_thread_moves_every_message_and_each_operation_can_be_undone() -> TestResult {
    let test = TestEngine::new();
    let [inbox, _] = open_account(&test, ACCOUNT).await?;
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, Some("thread-a"), &[inbox]),
                message(20, Some("thread-a"), &[inbox]),
                message(30, Some("thread-b"), &[inbox]),
            ],
        )
        .await?;
    let thread = thread_at_top(&test.engine, 20).await?;

    let outcome = test
        .engine
        .execute_thread(ACCOUNT, thread, Change::Move(Folder::Archive))
        .await?;

    assert_eq!(outcome.recorded.len(), 2);
    let remaining = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(10)?)
        .await?;
    assert_eq!(arrivals(&remaining), [30], "only the other thread is left");

    // Repeating changes nothing; undoing every recorded operation restores the thread.
    let repeated = test
        .engine
        .execute_thread(ACCOUNT, thread, Change::Move(Folder::Archive))
        .await?;
    assert!(repeated.recorded.is_empty());
    for recorded in &outcome.recorded {
        let undo = hotkey_engine::Command {
            target: common::target(ACCOUNT.0, recorded.message_id.0),
            change: Change::Undo(recorded.operation_id),
        };
        let _ = test.engine.execute(undo).await?;
    }
    let restored = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(10)?)
        .await?;
    assert_eq!(arrivals(&restored), [30, 20]);
    Ok(())
}

async fn thread_at_top(engine: &Engine, received_at: i64) -> Result<ThreadId, Error> {
    let page = engine
        .conversation_page(
            ConversationScope::Mailbox {
                account: ACCOUNT,
                mailbox: None,
            },
            PageRequest::newest(10)?,
        )
        .await?;
    page.conversations
        .iter()
        .find(|conversation| conversation.latest.received_at == received_at)
        .map(|conversation| conversation.thread_id)
        .ok_or(Error::MessageNotFound)
}

#[tokio::test]
async fn reading_a_thread_marks_all_of_it_and_marking_unread_touches_the_newest_only() -> TestResult
{
    let test = TestEngine::new();
    let [inbox, _] = open_account(&test, ACCOUNT).await?;
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, Some("thread-a"), &[inbox]),
                message(20, Some("thread-a"), &[inbox]),
            ],
        )
        .await?;
    let thread = thread_at_top(&test.engine, 20).await?;

    let read = test
        .engine
        .execute_thread(ACCOUNT, thread, Change::SetUnread(false))
        .await?;
    assert_eq!(read.recorded.len(), 2);
    let unread = test
        .engine
        .execute_thread(ACCOUNT, thread, Change::SetUnread(true))
        .await?;

    assert_eq!(unread.recorded.len(), 1);
    assert_eq!(unread.recorded[0].message_id, MessageId(2));
    let page = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(10)?)
        .await?;
    assert_eq!(page.conversations[0].unread_count, 1);
    Ok(())
}

#[tokio::test]
async fn thread_changes_refuse_undo_and_unknown_threads() -> TestResult {
    let test = TestEngine::new();
    open_account(&test, ACCOUNT).await?;

    let unknown = test
        .engine
        .execute_thread(ACCOUNT, ThreadId(7), Change::SetUnread(false))
        .await;
    assert!(matches!(unknown, Err(Error::MessageNotFound)));
    let undo = test
        .engine
        .execute_thread(
            ACCOUNT,
            ThreadId(7),
            Change::Undo(hotkey_engine::OperationId(1)),
        )
        .await;
    assert!(matches!(undo, Err(Error::OrganizeUnavailable)));
    Ok(())
}

#[tokio::test]
async fn unread_counts_count_conversations_per_mailbox() -> TestResult {
    let test = TestEngine::new();
    let [inbox, trash] = open_account(&test, ACCOUNT).await?;
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, Some("thread-a"), &[inbox]),
                message(20, Some("thread-a"), &[inbox]),
                message(30, Some("thread-b"), &[inbox]),
                message(40, Some("thread-c"), &[trash]),
                message(50, Some("thread-d"), &[inbox]),
            ],
        )
        .await?;
    mark_read(&test.engine, ids[4]).await?;

    let counts = test.engine.unread_counts(ACCOUNT).await?;

    // Thread A counts once however many of its messages are unread; thread D is read.
    let by_mailbox: Vec<(MailboxId, u32)> = counts
        .iter()
        .map(|count| (count.mailbox, count.conversations))
        .collect();
    assert_eq!(by_mailbox, [(inbox, 2), (trash, 1)]);
    assert!(matches!(
        test.engine.unread_counts(AccountId(99)).await,
        Err(Error::UnknownAccount)
    ));
    Ok(())
}

#[tokio::test]
async fn header_threads_join_missing_parents_and_bridge_threads_durably() -> TestResult {
    let test = TestEngine::new();
    let [inbox, _] = open_account(&test, ACCOUNT).await?;
    let mut child = message(20, None, &[inbox]);
    child.rfc_message_id = Some("child@example.test".into());
    child.reply_headers.references = vec!["parent@example.test".into()];
    let mut parent = message(10, None, &[inbox]);
    parent.rfc_message_id = Some("parent@example.test".into());
    let mut other = message(30, None, &[inbox]);
    other.rfc_message_id = Some("other@example.test".into());
    let ids = test
        .engine
        .add_messages(ACCOUNT, &[child, other, parent])
        .await?;
    let first = test.engine.message(ACCOUNT, ids[0]).await?;
    assert_eq!(
        first.thread_id,
        test.engine.message(ACCOUNT, ids[2]).await?.thread_id
    );
    let mut bridge = message(40, None, &[inbox]);
    bridge.reply_headers.references =
        vec!["parent@example.test".into(), "other@example.test".into()];
    test.engine.add_messages(ACCOUNT, &[bridge]).await?;
    let page = test
        .engine
        .conversation_page(inbox_of(ACCOUNT), newest(10)?)
        .await?;
    assert_eq!(page.conversations.len(), 1);
    assert_eq!(page.conversations[0].message_count, 4);
    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(ACCOUNT, profile("Test", FULL_ACCESS))
        .await?;
    let mut after_restart = message(45, None, &[inbox]);
    after_restart.reply_headers.references = vec!["other@example.test".into()];
    reopened.add_messages(ACCOUNT, &[after_restart]).await?;
    assert_eq!(reopened.thread(ACCOUNT, first.thread_id).await?.len(), 5);
    // A provider's explicit grouping is authoritative even if RFC headers match.
    let mut authoritative = message(50, Some("provider-thread"), &[inbox]);
    authoritative.reply_headers.references = vec!["parent@example.test".into()];
    test.engine.add_messages(ACCOUNT, &[authoritative]).await?;
    assert_eq!(
        test.engine
            .conversation_page(inbox_of(ACCOUNT), newest(10)?)
            .await?
            .conversations
            .len(),
        2
    );
    Ok(())
}

#[tokio::test]
async fn unified_roles_omit_accounts_without_the_role() -> TestResult {
    let test = TestEngine::new();
    let [_, trash] = open_account(&test, ACCOUNT).await?;
    open_account(&test, OTHER_ACCOUNT).await?;
    test.engine
        .add_messages(ACCOUNT, &[message(10, None, &[trash])])
        .await?;
    let page = test
        .engine
        .conversation_page(ConversationScope::UnifiedRole(Role::Trash), newest(10)?)
        .await?;
    assert_eq!(page.total, 1);
    assert_eq!(page.conversations[0].account_id, ACCOUNT);
    assert!(
        test.engine
            .conversation_page(ConversationScope::UnifiedRole(Role::Sent), newest(10)?)
            .await?
            .conversations
            .is_empty()
    );
    Ok(())
}

/// Opens an account and downloads all of its mail: one message.
async fn open_downloaded_account(test: &TestEngine, account: AccountId) -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Downloaded", 10);
    test.engine
        .open_account(account, profile("Downloaded", provider.capabilities()))
        .await?;
    // Recent headers, then history, until nothing is left to download.
    for _ in 0..4 {
        test.engine
            .synchronize_once(account, &provider, SyncSettings::default())
            .await?;
    }
    Ok(())
}

fn category_mailbox(name: &str, category: Category) -> NewMailbox {
    NewMailbox {
        name: name.into(),
        kind: MailboxKind::Category(category),
        provider_ref: Some(name.into()),
        ..NewMailbox::default()
    }
}

#[tokio::test]
async fn a_page_carries_the_least_complete_coverage_of_the_accounts_it_lists() -> TestResult {
    const LAST_ACCOUNT: AccountId = AccountId(4);
    let test = TestEngine::new();
    // The account that has not started is neither the first nor the last one read.
    open_downloaded_account(&test, ACCOUNT).await?;
    open_account(&test, OTHER_ACCOUNT).await?;
    open_downloaded_account(&test, LAST_ACCOUNT).await?;
    // Starred comes from the provider of the downloaded accounts.
    test.engine
        .add_mailboxes(ACCOUNT, &[category_mailbox("social", Category::Social)])
        .await?;
    let drafts = NewMailbox {
        name: "Drafts".into(),
        role: Some(Role::Drafts),
        provider_ref: Some("only-drafts".into()),
        ..NewMailbox::default()
    };
    test.engine
        .add_mailboxes(
            OTHER_ACCOUNT,
            &[drafts, category_mailbox("updates", Category::Updates)],
        )
        .await?;

    let expected = [
        (inbox_of(ACCOUNT), SyncCoverage::Complete),
        (inbox_of(OTHER_ACCOUNT), SyncCoverage::NotStarted),
        (ConversationScope::UnifiedInbox, SyncCoverage::NotStarted),
        (ConversationScope::Reminders, SyncCoverage::NotStarted),
        // Only downloaded accounts have these, so the one that has not started does not count.
        (
            ConversationScope::UnifiedRole(Role::Starred),
            SyncCoverage::Complete,
        ),
        (
            ConversationScope::UnifiedCategory(Category::Social),
            SyncCoverage::Complete,
        ),
        // Only the account that has not started has these.
        (
            ConversationScope::UnifiedRole(Role::Drafts),
            SyncCoverage::NotStarted,
        ),
        (
            ConversationScope::UnifiedCategory(Category::Updates),
            SyncCoverage::NotStarted,
        ),
        // No account has this one.
        (
            ConversationScope::UnifiedCategory(Category::Forums),
            SyncCoverage::Complete,
        ),
    ];
    for (scope, coverage) in expected {
        let page = test.engine.conversation_page(scope, newest(10)?).await?;
        assert_eq!(page.coverage, coverage, "{scope:?}");
    }
    Ok(())
}

#[tokio::test]
async fn an_account_whose_storage_cannot_open_is_reported_only_by_its_own_list() -> TestResult {
    let test = TestEngine::new();
    open_downloaded_account(&test, ACCOUNT).await?;
    std::fs::write(test.accounts_directory.join("3"), b"not a directory")?;
    let broken = test
        .engine
        .open_account(BROKEN_ACCOUNT, profile("Broken", FULL_ACCESS))
        .await;
    assert!(matches!(broken, Err(Error::SourceUnavailable)));

    let own = test
        .engine
        .conversation_page(inbox_of(BROKEN_ACCOUNT), newest(10)?)
        .await;
    assert!(matches!(own, Err(Error::SourceUnavailable)));
    let merged = test
        .engine
        .conversation_page(ConversationScope::UnifiedInbox, newest(10)?)
        .await?;
    assert_eq!(merged.total, 1);
    assert_eq!(merged.coverage, SyncCoverage::Complete);
    Ok(())
}
