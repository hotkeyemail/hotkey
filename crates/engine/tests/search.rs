//! Local search over the real schema: what it finds, what it must not find, and
//! that hostile input can never break it.
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, profile, synthetic_message, target};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Change, Command, ConversationSearchResults, Engine, Error, Folder, MailboxId,
    MessageId, NewMailbox, NewMessage, PageCursor, SearchScope, SyncCoverage, SyncSettings,
};
use sqlx::Connection;

const ACCOUNT: AccountId = AccountId(1);
const INBOX: MailboxId = MailboxId(1);

fn message(arrival: u32, sender: &str, subject: &str, body: &str) -> NewMessage {
    // `sender` is written as `Name · address`, or just a name.
    let sender = match sender.split_once(" · ") {
        Some((name, address)) => hotkey_engine::mime::Address {
            name: Some(name.to_owned()),
            address: address.to_owned(),
        },
        None => hotkey_engine::mime::Address {
            name: Some(sender.to_owned()),
            address: String::new(),
        },
    };
    NewMessage {
        sender,
        subject: subject.into(),
        body: body.into(),
        ..synthetic_message(arrival, "Search", &[INBOX])
    }
}

/// An account with a few distinct messages, IDs 1..=4 (newest first by number).
async fn searchable() -> Result<TestEngine, Box<dyn std::error::Error>> {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Search", common::FULL_ACCESS))
        .await?;
    test.engine
        .add_mailboxes(ACCOUNT, &common::label_mailboxes())
        .await?;
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                message(
                    1,
                    "Ana Silva · ana@example.test",
                    "Quarterly report",
                    "Numbers for Q3.",
                ),
                message(
                    2,
                    "Ben Okafor · ben@example.test",
                    "Café on Thursday",
                    "See you at ten.",
                ),
                message(
                    3,
                    "Dev Bot · bot@ci.example.test",
                    "Build failed",
                    "Check account_id in the log.",
                ),
                message(4, "Eve · eve@example.test", "Unrelated", "Nothing to see."),
            ],
        )
        .await?;
    Ok(test)
}

/// The newest page of a search of the one account.
async fn search(
    engine: &Engine,
    text: &str,
    limit: u32,
) -> Result<ConversationSearchResults, Error> {
    engine
        .search_conversations(SearchScope::Account(ACCOUNT), text, limit, false, None)
        .await
}

async fn subjects(engine: &Engine, text: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let results = search(engine, text, 50).await?;
    Ok(results
        .conversations
        .into_iter()
        .map(|row| row.latest.subject)
        .collect())
}

#[tokio::test]
async fn words_are_found_in_sender_subject_and_body_ignoring_case_and_accents() -> TestResult {
    let test = searchable().await?;
    let engine = &test.engine;
    assert_eq!(subjects(engine, "quarterly").await?, ["Quarterly report"]);
    assert_eq!(subjects(engine, "SILVA").await?, ["Quarterly report"]);
    assert_eq!(subjects(engine, "numbers q3").await?, ["Quarterly report"]);
    assert_eq!(subjects(engine, "cafe").await?, ["Café on Thursday"]);
    assert_eq!(subjects(engine, "café").await?, ["Café on Thursday"]);
    assert!(subjects(engine, "nonexistent").await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn addresses_and_code_identifiers_are_found_as_the_words_they_contain() -> TestResult {
    let test = searchable().await?;
    let engine = &test.engine;
    assert_eq!(
        subjects(engine, "ana@example.test").await?,
        ["Quarterly report"]
    );
    assert_eq!(subjects(engine, "account_id").await?, ["Build failed"]);
    // A partial identifier still matches while typing.
    assert_eq!(subjects(engine, "account_i").await?, ["Build failed"]);
    Ok(())
}

#[tokio::test]
async fn the_last_word_matches_as_a_prefix_and_all_words_are_required() -> TestResult {
    let test = searchable().await?;
    let engine = &test.engine;
    assert_eq!(subjects(engine, "quart").await?, ["Quarterly report"]);
    assert!(subjects(engine, "quarterly thursday").await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn results_are_newest_first() -> TestResult {
    let test = searchable().await?;
    // Every sender address contains "example".
    let found = subjects(&test.engine, "example").await?;
    assert_eq!(
        found,
        [
            "Quarterly report",
            "Café on Thursday",
            "Build failed",
            "Unrelated"
        ]
    );
    Ok(())
}

#[tokio::test]
async fn hostile_input_never_fails_and_finds_nothing_it_should_not() -> TestResult {
    let test = searchable().await?;
    for text in [
        "\"",
        "\"unbalanced",
        "NOT",
        "a OR b",
        "(",
        ")",
        "*",
        ":",
        "sender:ana",
        "-ana",
        "^ana",
        "ana AND",
        "NEAR(a b)",
        "'; DROP TABLE messages; --",
        "\u{0}",
        "%",
        "   ",
        "",
    ] {
        let results = search(&test.engine, text, 10).await;
        assert!(results.is_ok(), "{text:?} must not fail");
    }
    // Operators are words, not syntax: this does not mean "ana OR nothing".
    assert!(subjects(&test.engine, "ana OR nothing").await?.is_empty());
    // The table is still there.
    assert_eq!(
        subjects(&test.engine, "quarterly").await?,
        ["Quarterly report"]
    );
    Ok(())
}

#[tokio::test]
async fn trashed_mail_is_not_searchable_and_returns_when_undone() -> TestResult {
    let test = searchable().await?;
    let engine = &test.engine;
    let trash = Command {
        target: target(1, 1),
        change: Change::Move(Folder::Trash),
    };
    let outcome = engine.execute(trash).await?;

    assert!(subjects(engine, "quarterly").await?.is_empty());

    let hotkey_engine::Outcome::Recorded { undo, .. } = outcome else {
        return Err("moving to Trash must record a change".into());
    };
    assert_eq!(engine.execute(undo).await?, hotkey_engine::Outcome::Undone);
    assert_eq!(subjects(engine, "quarterly").await?, ["Quarterly report"]);
    Ok(())
}

#[tokio::test]
async fn the_limit_is_respected_and_clamped() -> TestResult {
    let test = searchable().await?;
    let engine = &test.engine;
    assert_eq!(search(engine, "example", 2).await?.conversations.len(), 2);
    // Zero is treated as one, not as "no limit".
    assert_eq!(search(engine, "example", 0).await?.conversations.len(), 1);
    Ok(())
}

#[tokio::test]
async fn deleting_mail_on_the_provider_removes_it_from_search_and_coverage_is_reported()
-> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Tracking number 4711", 10);
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Synced", provider.capabilities()))
        .await?;
    assert_eq!(
        search(&test.engine, "tracking", 10).await?.coverage,
        SyncCoverage::NotStarted
    );
    let settings = SyncSettings {
        recent_messages: 10,
        page_size: 10,
        backfill_pages_per_pass: 5,
        poll_interval: Duration::from_secs(3600),
        ..SyncSettings::default()
    };
    // Recent headers, then history, until nothing is left to download.
    for _ in 0..4 {
        test.engine
            .synchronize_once(ACCOUNT, &provider, settings)
            .await?;
    }

    let found = search(&test.engine, "tracking 4711", 10).await?;
    assert_eq!(found.conversations.len(), 1);
    assert_eq!(found.coverage, SyncCoverage::Complete);

    provider.delete("m1");
    test.engine
        .synchronize_once(ACCOUNT, &provider, settings)
        .await?;
    assert!(subjects(&test.engine, "tracking").await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_lost_index_is_rebuilt_from_the_stored_messages() -> TestResult {
    let test = searchable().await?;
    let engine = &test.engine;
    // Simulate a damaged index by emptying it behind the engine's back.
    let path = test.accounts_directory.join("1").join("mail.sqlite");
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(path);
    let mut connection = sqlx::SqliteConnection::connect_with(&options).await?;
    sqlx::query("INSERT INTO mail_search (mail_search) VALUES ('delete-all')")
        .execute(&mut connection)
        .await?;
    assert!(subjects(engine, "quarterly").await?.is_empty());

    engine.rebuild_search_index(ACCOUNT).await?;

    assert_eq!(subjects(engine, "quarterly").await?, ["Quarterly report"]);
    assert_eq!(subjects(engine, "account_id").await?, ["Build failed"]);
    Ok(())
}

#[tokio::test]
async fn an_unread_search_leaves_out_messages_already_read() -> TestResult {
    let test = searchable().await?;
    let engine = &test.engine;
    let read = NewMessage {
        unread: false,
        ..message(5, "Fay · fay@example.test", "Read receipt", "Already read.")
    };
    engine.add_messages(ACCOUNT, &[read]).await?;

    let unread = engine
        .search_conversations(SearchScope::Account(ACCOUNT), "example", 50, true, None)
        .await?
        .conversations;
    let everything = search(engine, "example", 50).await?.conversations;

    assert_eq!(everything.len(), 5);
    assert_eq!(unread.len(), 4);
    assert!(unread.iter().all(|found| found.latest.state.unread));
    assert!(
        unread
            .iter()
            .all(|found| found.latest.subject != "Read receipt")
    );
    Ok(())
}

#[tokio::test]
async fn pages_continue_after_the_last_result_without_gaps_or_repeats() -> TestResult {
    let test = searchable().await?;

    let rows = pages(
        &test.engine,
        SearchScope::Account(ACCOUNT),
        "example",
        false,
    )
    .await?;

    let seen: Vec<&str> = rows.iter().map(|row| row.1.as_str()).collect();
    assert_eq!(
        seen,
        [
            "Quarterly report",
            "Café on Thursday",
            "Build failed",
            "Unrelated"
        ]
    );
    Ok(())
}

#[tokio::test]
async fn messages_that_arrived_together_are_split_by_id_across_pages() -> TestResult {
    let test = TestEngine::new();
    let same_moment: Vec<NewMessage> = (0..5)
        .map(|index| NewMessage {
            received_at: 1_000,
            subject: format!("Twin {index}"),
            ..message(1, "Twin · twin@example.test", "", "same moment")
        })
        .collect();
    open_with(&test, ACCOUNT, &same_moment).await?;

    let rows = pages(&test.engine, SearchScope::Account(ACCOUNT), "twin", false).await?;

    let subjects: Vec<&str> = rows.iter().map(|row| row.1.as_str()).collect();
    assert_eq!(
        subjects,
        ["Twin 4", "Twin 3", "Twin 2", "Twin 1", "Twin 0"],
        "newest first, each exactly once"
    );
    Ok(())
}

#[tokio::test]
async fn filters_work_without_text_and_conversation_pages_do_not_repeat() -> TestResult {
    // Midnight UTC at the start of 1970-01-02 and of 1970-01-03, where `after:` and
    // `before:` draw their bounds.
    const SECOND_DAY: i64 = 86_400_000;
    const THIRD_DAY: i64 = 2 * SECOND_DAY;
    let test = searchable().await?;
    let found = search(&test.engine, "from:ANA@example.test", 20).await?;
    assert_eq!(found.conversations.len(), 1);
    assert_eq!(found.conversations[0].latest.subject, "Quarterly report");
    assert!(subjects(&test.engine, "in:Missing").await?.is_empty());
    assert!(subjects(&test.engine, "has:attachment").await?.is_empty());
    let mut first = message(10, "Thread", "Shared", "matching");
    first.provider_thread = Some("shared-thread".into());
    first.received_at = SECOND_DAY;
    first.reply_headers.to = vec![hotkey_engine::mime::Address {
        name: None,
        address: "reader@example.test".into(),
    }];
    let mut second = first.clone();
    second.received_at = THIRD_DAY;
    test.engine.add_messages(ACCOUNT, &[first, second]).await?;

    let to_reader = "matching to:READER@example.test";
    let page = search(&test.engine, to_reader, 1).await?;
    assert_eq!(page.conversations.len(), 1);
    let shown = &page.conversations[0].latest;
    assert_eq!(shown.received_at, THIRD_DAY);
    assert!(page.older.is_none());
    // The conversation's older match does not come back after its newest one.
    let after_shown = PageCursor {
        received_at: shown.received_at,
        account_id: ACCOUNT,
        message_id: shown.id,
    };
    let next = test
        .engine
        .search_conversations(
            SearchScope::Account(ACCOUNT),
            to_reader,
            1,
            false,
            Some(after_shown),
        )
        .await?;
    assert!(next.conversations.is_empty());

    let page = search(
        &test.engine,
        "matching after:1970-01-02 before:1970-01-03",
        20,
    )
    .await?;
    assert_eq!(page.conversations.len(), 1);
    assert_eq!(page.conversations[0].latest.received_at, SECOND_DAY);
    Ok(())
}

#[tokio::test]
async fn all_accounts_pages_equal_timestamps_across_accounts() -> TestResult {
    let test = searchable().await?;
    let other = AccountId(2);
    test.engine
        .open_account(other, profile("Other", common::FULL_ACCESS))
        .await?;
    test.engine
        .add_mailboxes(other, &common::label_mailboxes())
        .await?;
    test.engine
        .add_messages(other, &[message(1, "Other", "Quarterly report", "Numbers")])
        .await?;
    let mut after = None;
    let mut seen = Vec::new();
    loop {
        let page = test
            .engine
            .search_conversations(SearchScope::AllAccounts, "Quarterly", 1, false, after)
            .await?;
        assert_eq!(page.account_coverage.len(), 2);
        seen.extend(
            page.conversations
                .iter()
                .map(|row| (row.account_id, row.latest.id)),
        );
        after = page.older;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].0, other);
    assert_eq!(seen[1].0, ACCOUNT);
    Ok(())
}

#[tokio::test]
async fn all_accounts_search_reads_filter_words_and_groups_conversations() -> TestResult {
    let test = searchable().await?;
    let other = AccountId(2);
    test.engine
        .open_account(other, profile("Other", common::FULL_ACCESS))
        .await?;
    test.engine
        .add_mailboxes(other, &common::label_mailboxes())
        .await?;
    let mut first = message(1, "Ana Silva · ana@example.test", "Quarterly plan", "Draft");
    first.provider_thread = Some("plan-thread".into());
    let mut reply = first.clone();
    reply.received_at += 1;
    test.engine
        .add_messages(
            other,
            &[
                first,
                reply,
                message(3, "Ben · ben@example.test", "Quarterly budget", "Draft"),
            ],
        )
        .await?;
    let all = |text: &'static str| {
        test.engine
            .search_conversations(SearchScope::AllAccounts, text, 20, false, None)
    };

    let from_ana = all("quarterly from:ANA@example.test").await?;
    let accounts: Vec<AccountId> = from_ana
        .conversations
        .iter()
        .map(|row| row.account_id)
        .collect();
    assert_eq!(accounts, [other, ACCOUNT]);

    let everything = all("quarterly").await?;
    let in_other = everything
        .conversations
        .iter()
        .filter(|row| row.account_id == other)
        .count();
    assert_eq!(in_other, 2);

    let plan = all("plan").await?;
    let counts: Vec<u32> = plan
        .conversations
        .iter()
        .map(|row| row.message_count)
        .collect();
    assert_eq!(counts, [2], "both matches are one conversation");

    let in_inbox = all("quarterly in:inbox").await?;
    assert_eq!(in_inbox.conversations.len(), everything.conversations.len());
    let in_missing = all("quarterly in:Missing").await?;
    assert!(in_missing.conversations.is_empty());
    assert_eq!(in_missing.account_coverage.len(), 2);
    Ok(())
}

#[tokio::test]
async fn attachment_and_mailbox_filters_use_stored_metadata() -> TestResult {
    let test = TestEngine::new();
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("attached", "Attachment", 10);
    provider.set_raw("attached", b"From: sender@example.test\r\nSubject: Attachment\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=x\r\n\r\n--x\r\nContent-Type: text/plain\r\n\r\nBody\r\n--x\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=test.txt\r\n\r\nfixture\r\n--x--\r\n".to_vec());
    test.engine
        .open_account(ACCOUNT, profile("Search", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;
    let found = search(&test.engine, "has:attachment in:Inbox", 20).await?;
    assert_eq!(found.conversations.len(), 1);
    assert!(
        subjects(&test.engine, "has:attachment in:Trash")
            .await?
            .is_empty()
    );
    Ok(())
}

/// A message of the conversation `thread` that arrived at `received_at`.
fn threaded(thread: &str, received_at: i64, subject: &str) -> NewMessage {
    NewMessage {
        received_at,
        provider_thread: Some(thread.into()),
        ..message(1, "Ana · ana@example.test", subject, "Body.")
    }
}

#[tokio::test]
async fn a_found_conversation_counts_all_its_messages_not_only_the_matching_one() -> TestResult {
    let test = searchable().await?;
    let older_unread = threaded("plan", 10, "Plan");
    let newest_match = NewMessage {
        unread: false,
        ..threaded("plan", 20, "Zebra")
    };
    test.engine
        .add_messages(ACCOUNT, &[older_unread, newest_match])
        .await?;

    let found = test
        .engine
        .search_conversations(SearchScope::Account(ACCOUNT), "zebra", 10, false, None)
        .await?;

    let [row] = found.conversations.as_slice() else {
        return Err("one conversation matches".into());
    };
    assert_eq!(row.account_id, ACCOUNT);
    assert_eq!(row.latest.subject, "Zebra");
    assert_eq!((row.message_count, row.unread_count), (2, 1));
    Ok(())
}

/// Every page of a search, one conversation at a time, as
/// `(account, newest matching subject, messages, unread)`.
async fn pages(
    engine: &Engine,
    scope: SearchScope,
    text: &str,
    unread_only: bool,
) -> Result<Vec<(AccountId, String, u32, u32)>, Box<dyn std::error::Error>> {
    let mut rows = Vec::new();
    let mut after = None;
    loop {
        let page = engine
            .search_conversations(scope, text, 1, unread_only, after)
            .await?;
        rows.extend(page.conversations.into_iter().map(|row| {
            (
                row.account_id,
                row.latest.subject,
                row.message_count,
                row.unread_count,
            )
        }));
        after = page.older;
        if after.is_none() {
            return Ok(rows);
        }
    }
}

/// Opens `account` with Inbox and Trash and delivers `messages` to it.
async fn open_with(test: &TestEngine, account: AccountId, messages: &[NewMessage]) -> TestResult {
    test.engine
        .open_account(account, profile("Search", common::FULL_ACCESS))
        .await?;
    test.engine
        .add_mailboxes(account, &common::label_mailboxes())
        .await?;
    test.engine.add_messages(account, messages).await?;
    Ok(())
}

#[tokio::test]
async fn a_conversation_appears_once_across_pages_as_its_newest_match() -> TestResult {
    let test = TestEngine::new();
    open_with(
        &test,
        ACCOUNT,
        &[
            threaded("plan", 10, "Zebra first"),
            threaded("other", 20, "Zebra between"),
            threaded("plan", 30, "Zebra latest"),
            threaded("plan", 40, "Unmatched reply"),
        ],
    )
    .await?;

    let rows = pages(&test.engine, SearchScope::Account(ACCOUNT), "zebra", false).await?;

    assert_eq!(
        rows,
        [
            (ACCOUNT, "Zebra latest".to_owned(), 3, 3),
            (ACCOUNT, "Zebra between".to_owned(), 1, 1),
        ]
    );
    Ok(())
}

#[tokio::test]
async fn one_account_and_all_accounts_list_the_same_mail_the_same_way() -> TestResult {
    let test = TestEngine::new();
    open_with(
        &test,
        ACCOUNT,
        &[
            threaded("a", 10, "Zebra one"),
            threaded("a", 20, "Zebra two"),
            threaded("b", 20, "Zebra three"),
            threaded("c", 5, "Zebra four"),
        ],
    )
    .await?;

    let one = pages(&test.engine, SearchScope::Account(ACCOUNT), "zebra", false).await?;
    let all = pages(&test.engine, SearchScope::AllAccounts, "zebra", false).await?;

    assert_eq!(one, all);
    let subjects: Vec<&str> = one.iter().map(|row| row.1.as_str()).collect();
    assert_eq!(subjects, ["Zebra three", "Zebra two", "Zebra four"]);
    Ok(())
}

#[tokio::test]
async fn all_accounts_merge_by_arrival_then_account_then_message() -> TestResult {
    let test = TestEngine::new();
    let other = AccountId(2);
    for account in [ACCOUNT, other] {
        open_with(
            &test,
            account,
            &[
                threaded("a", 20, "Zebra first stored"),
                threaded("b", 20, "Zebra second stored"),
                threaded("c", 10 + i64::from(account.0), "Zebra older"),
            ],
        )
        .await?;
    }

    let rows = pages(&test.engine, SearchScope::AllAccounts, "zebra", false).await?;

    let order: Vec<(AccountId, &str)> = rows.iter().map(|row| (row.0, row.1.as_str())).collect();
    assert_eq!(
        order,
        [
            (other, "Zebra second stored"),
            (other, "Zebra first stored"),
            (ACCOUNT, "Zebra second stored"),
            (ACCOUNT, "Zebra first stored"),
            (other, "Zebra older"),
            (ACCOUNT, "Zebra older"),
        ]
    );
    Ok(())
}

#[tokio::test]
async fn the_next_page_stays_in_place_while_mail_arrives() -> TestResult {
    let test = TestEngine::new();
    open_with(
        &test,
        ACCOUNT,
        &[
            threaded("a", 10, "Zebra older"),
            threaded("b", 20, "Zebra newer"),
        ],
    )
    .await?;
    let scope = SearchScope::Account(ACCOUNT);
    let first = test
        .engine
        .search_conversations(scope, "zebra", 1, false, None)
        .await?;
    test.engine
        .add_messages(ACCOUNT, &[threaded("c", 30, "Zebra arriving")])
        .await?;

    let second = test
        .engine
        .search_conversations(scope, "zebra", 1, false, first.older)
        .await?;

    let subjects: Vec<&str> = second
        .conversations
        .iter()
        .map(|row| row.latest.subject.as_str())
        .collect();
    assert_eq!(subjects, ["Zebra older"]);
    assert!(second.older.is_none());
    Ok(())
}

#[tokio::test]
async fn a_one_account_search_refuses_another_accounts_position_and_unknown_accounts() -> TestResult
{
    let test = searchable().await?;
    let foreign = PageCursor {
        received_at: 0,
        account_id: AccountId(2),
        message_id: MessageId(1),
    };

    let refused = test
        .engine
        .search_conversations(
            SearchScope::Account(ACCOUNT),
            "zebra",
            10,
            false,
            Some(foreign),
        )
        .await;
    let unknown = test
        .engine
        .search_conversations(SearchScope::Account(AccountId(9)), "zebra", 10, false, None)
        .await;

    assert!(matches!(refused, Err(Error::InvalidPage)));
    assert!(matches!(unknown, Err(Error::UnknownAccount)));
    Ok(())
}

#[tokio::test]
async fn words_filters_unread_and_trash_apply_the_same_in_both_scopes() -> TestResult {
    let test = searchable().await?;
    let read = NewMessage {
        unread: false,
        ..threaded("read", 30, "Example read")
    };
    test.engine.add_messages(ACCOUNT, &[read]).await?;
    // "Unrelated" goes to Trash.
    let trashed = test
        .engine
        .execute(Command {
            target: target(1, 4),
            change: Change::Move(Folder::Trash),
        })
        .await?;
    assert!(matches!(trashed, hotkey_engine::Outcome::Recorded { .. }));

    for scope in [SearchScope::Account(ACCOUNT), SearchScope::AllAccounts] {
        let subjects = async |text, unread_only| {
            let rows = pages(&test.engine, scope, text, unread_only).await?;
            Ok::<_, Box<dyn std::error::Error>>(
                rows.into_iter().map(|row| row.1).collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            subjects("example", false).await?,
            [
                "Example read",
                "Quarterly report",
                "Café on Thursday",
                "Build failed"
            ]
        );
        assert_eq!(
            subjects("example", true).await?,
            ["Quarterly report", "Café on Thursday", "Build failed"]
        );
        assert_eq!(
            subjects("from:ben@example.test", false).await?,
            ["Café on Thursday"]
        );
        assert_eq!(
            subjects("cafe in:inbox", false).await?,
            ["Café on Thursday"]
        );
        assert!(subjects("cafe in:Missing", false).await?.is_empty());
        assert!(subjects("unrelated", false).await?.is_empty());
        assert!(subjects("\" - *", false).await?.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn the_unread_filter_needs_an_unread_matching_message() -> TestResult {
    let test = TestEngine::new();
    let read_match = NewMessage {
        unread: false,
        ..threaded("a", 20, "Zebra")
    };
    open_with(
        &test,
        ACCOUNT,
        &[threaded("a", 10, "Unmatched"), read_match],
    )
    .await?;

    let rows = pages(&test.engine, SearchScope::Account(ACCOUNT), "zebra", true).await?;

    assert!(rows.is_empty());
    Ok(())
}

#[tokio::test]
async fn coverage_is_reported_per_searched_account_and_as_the_least_complete() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Tracking number", 10);
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Synced", provider.capabilities()))
        .await?;
    for _ in 0..4 {
        test.engine
            .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
            .await?;
    }
    let other = AccountId(2);
    open_with(&test, other, &[]).await?;

    let all = test
        .engine
        .search_conversations(SearchScope::AllAccounts, "tracking", 10, false, None)
        .await?;
    let one = test
        .engine
        .search_conversations(SearchScope::Account(ACCOUNT), "tracking", 10, false, None)
        .await?;

    assert_eq!(
        all.account_coverage,
        [
            (ACCOUNT, SyncCoverage::Complete),
            (other, SyncCoverage::NotStarted)
        ]
    );
    assert_eq!(all.coverage, SyncCoverage::NotStarted);
    assert_eq!(one.account_coverage, [(ACCOUNT, SyncCoverage::Complete)]);
    assert_eq!(one.coverage, SyncCoverage::Complete);
    Ok(())
}

#[tokio::test]
async fn an_account_without_the_in_mailbox_has_no_matches_but_keeps_its_coverage() -> TestResult {
    let test = TestEngine::new();
    open_with(&test, ACCOUNT, &[threaded("a", 10, "Zebra elsewhere")]).await?;
    let other = AccountId(2);
    open_with(&test, other, &[]).await?;
    let receipts = test
        .engine
        .add_mailboxes(
            other,
            &[NewMailbox {
                name: "Receipts".into(),
                ..NewMailbox::default()
            }],
        )
        .await?;
    let filed = NewMessage {
        mailboxes: receipts,
        ..threaded("b", 20, "Zebra filed")
    };
    test.engine.add_messages(other, &[filed]).await?;
    let both = [
        (ACCOUNT, SyncCoverage::NotStarted),
        (other, SyncCoverage::NotStarted),
    ];

    let in_one = test
        .engine
        .search_conversations(
            SearchScope::AllAccounts,
            "zebra in:Receipts",
            10,
            false,
            None,
        )
        .await?;
    let in_neither = test
        .engine
        .search_conversations(
            SearchScope::AllAccounts,
            "zebra in:Missing",
            10,
            false,
            None,
        )
        .await?;

    let rows: Vec<(AccountId, &str)> = in_one
        .conversations
        .iter()
        .map(|row| (row.account_id, row.latest.subject.as_str()))
        .collect();
    assert_eq!(rows, [(other, "Zebra filed")]);
    assert_eq!(in_one.account_coverage, both);
    assert!(in_neither.conversations.is_empty());
    assert_eq!(in_neither.account_coverage, both);
    Ok(())
}

#[tokio::test]
async fn common_word_pagination_never_duplicates_threads_spanning_page_cursors() -> TestResult {
    let test = TestEngine::new();
    let mut batch = Vec::new();
    // 320 messages across 32 threads (> INITIAL_BATCH_MIN = 256) all matching "report",
    // with interleaved timestamps so threads span across multiple page boundaries.
    for thread_index in 0..32_i64 {
        let thread = format!("common-{thread_index}");
        for copy in 0..10_i64 {
            let received_at = (copy * 100 + thread_index) * 1_000;
            let mut msg = threaded(
                &thread,
                received_at,
                &format!("Report t{thread_index} c{copy}"),
            );
            // Make only older copies unread on even threads to test unread_only spanning.
            msg.unread = if thread_index % 2 == 0 {
                copy < 5
            } else {
                true
            };
            batch.push(msg);
        }
    }
    // Two matching messages in the same thread sharing an exact timestamp on a page
    // boundary, plus an even newer unmatched reply in that same thread.
    batch.push(threaded("tie-span", 950_000, "Report tie older"));
    batch.push(threaded("tie-span", 950_000, "Report tie newer"));
    batch.push(threaded("tie-span", 990_000, "Unmatched follow-up"));
    // A 280-message single-thread burst at the very newest end forces progressive
    // window expansion past the initial 256-row candidate window.
    for burst in 0..280_i64 {
        batch.push(threaded(
            "burst-thread",
            2_000_000 + burst * 10,
            &format!("Report burst {burst}"),
        ));
    }
    open_with(&test, ACCOUNT, &batch).await?;

    // Page through every conversation in small pages of 5.
    let mut after = None;
    let mut seen_threads = std::collections::BTreeSet::new();
    let mut results = Vec::new();
    loop {
        let page = test
            .engine
            .search_conversations(SearchScope::Account(ACCOUNT), "report", 5, false, after)
            .await?;
        for conv in &page.conversations {
            assert!(
                seen_threads.insert(conv.thread_id),
                "conversation {:?} ({}) was duplicated across pages",
                conv.thread_id,
                conv.latest.subject
            );
            results.push((
                conv.latest.subject.clone(),
                conv.message_count,
                conv.unread_count,
            ));
        }
        after = page.older;
        if after.is_none() {
            break;
        }
    }

    assert_eq!(results.len(), 34, "32 threads + tie-span + burst-thread");
    assert_eq!(results[0], ("Report burst 279".to_owned(), 280, 280));
    assert_eq!(results[1], ("Report tie newer".to_owned(), 3, 3));
    for (idx, thread_index) in (0..32_i64).rev().enumerate() {
        let expected_unread = if thread_index % 2 == 0 { 5 } else { 10 };
        assert_eq!(
            results[2 + idx],
            (format!("Report t{thread_index} c9"), 10, expected_unread)
        );
    }

    // With unread_only = true, even threads have read matches at copy 5..9 (newer than
    // the cursor of earlier pages) and unread matches at copy 4: those read newer
    // siblings must NOT suppress the older unread match.
    let mut unread_after = None;
    let mut unread_seen = std::collections::BTreeSet::new();
    let mut unread_subjects = Vec::new();
    loop {
        let page = test
            .engine
            .search_conversations(
                SearchScope::Account(ACCOUNT),
                "report",
                4,
                true,
                unread_after,
            )
            .await?;
        for conv in &page.conversations {
            assert!(unread_seen.insert(conv.thread_id));
            assert!(conv.latest.state.unread);
            unread_subjects.push(conv.latest.subject.clone());
        }
        unread_after = page.older;
        if unread_after.is_none() {
            break;
        }
    }
    assert_eq!(unread_subjects.len(), 34);
    for thread_index in 0..32_i64 {
        let expected = if thread_index % 2 == 0 {
            format!("Report t{thread_index} c4")
        } else {
            format!("Report t{thread_index} c9")
        };
        assert!(
            unread_subjects.contains(&expected),
            "missing expected newest unread match {expected}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn rare_word_search_finds_oldest_message_beyond_initial_window() -> TestResult {
    let test = TestEngine::new();
    let mut batch = Vec::with_capacity(401);
    // Insert 400 newer messages first (mimicking newest-first backfill) so the oldest
    // message has both the lowest timestamp AND sits outside any 256-row window.
    for index in (2..=401_i64).rev() {
        batch.push(threaded(
            &format!("noise-{index}"),
            index * 1_000,
            &format!("Common report {index}"),
        ));
    }
    let mut ancient = threaded("ancient-thread", 1_000, "Archive note");
    ancient.body = "Historical xylophone_rare_needle entry.".into();
    batch.push(ancient);
    open_with(&test, ACCOUNT, &batch).await?;

    let found = search(&test.engine, "xylophone_rare_needle", 25).await?;
    assert_eq!(found.conversations.len(), 1);
    assert_eq!(found.conversations[0].latest.subject, "Archive note");
    assert_eq!(found.conversations[0].latest.received_at, 1_000);
    assert!(found.older.is_none());
    Ok(())
}

#[tokio::test]
async fn combined_structured_filters_work_with_and_without_fts_terms() -> TestResult {
    const DAY: i64 = 86_400_000;
    let test = TestEngine::new();
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    // Message 1: matches all filters (attached non-inline file, Projects label, Cc recipient,
    // day 2, unread, contains "report").
    provider.deliver("match-all", "Quarterly report", 2 * DAY + 1_000);
    provider.set_raw(
        "match-all",
        concat!(
            "From: Alice <alice@example.test>\r\n",
            "To: team@example.test\r\n",
            "Cc: bob.cc@example.test\r\n",
            "Subject: Quarterly report\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/mixed; boundary=b1\r\n",
            "\r\n",
            "--b1\r\n",
            "Content-Type: text/plain\r\n\r\n",
            "Budget report attached.\r\n",
            "--b1\r\n",
            "Content-Type: application/pdf\r\n",
            "Content-Disposition: attachment; filename=q3.pdf\r\n\r\n",
            "pdfbytes\r\n",
            "--b1--\r\n"
        )
        .as_bytes()
        .to_vec(),
    );
    // Message 2: inline-only attachment (must NOT match has:attachment).
    provider.deliver("inline-only", "Quarterly report inline", 2 * DAY + 2_000);
    provider.set_raw(
        "inline-only",
        concat!(
            "From: Alice <alice@example.test>\r\n",
            "To: bob.cc@example.test\r\n",
            "Subject: Quarterly report inline\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/related; boundary=b2\r\n",
            "\r\n",
            "--b2\r\n",
            "Content-Type: text/plain\r\n\r\n",
            "Inline image only.\r\n",
            "--b2\r\n",
            "Content-Type: image/png\r\n",
            "Content-Disposition: inline; filename=logo.png\r\n",
            "Content-ID: <logo@example.test>\r\n\r\n",
            "pngbytes\r\n",
            "--b2--\r\n"
        )
        .as_bytes()
        .to_vec(),
    );
    test.engine
        .open_account(ACCOUNT, profile("Filters", provider.capabilities()))
        .await?;
    for _ in 0..4 {
        test.engine
            .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
            .await?;
    }

    // Add 300 newer "report" messages from another sender to exercise the FTS + text-filter
    // fallback path, plus a multi-message thread spanning filter-only pages.
    let mut extra = Vec::with_capacity(304);
    for i in 0..300_i64 {
        let mut msg = NewMessage {
            received_at: 10 * DAY + i * 1_000,
            sender: hotkey_engine::mime::Address {
                name: Some("Noise".into()),
                address: "noise@example.test".into(),
            },
            subject: format!("Report noise {i}"),
            body: "Common report body.".into(),
            ..synthetic_message(1, "Filters", &[INBOX])
        };
        msg.provider_thread = Some(format!("noise-{i}"));
        extra.push(msg);
    }
    let mut filter_thread_old = threaded("f-span", 2 * DAY + 500, "Filter span old");
    filter_thread_old.sender.address = "carol@example.test".into();
    let mut filter_thread_mid = threaded("f-mid", 2 * DAY + 700, "Filter mid");
    filter_thread_mid.sender.address = "carol@example.test".into();
    let mut filter_thread_new = threaded("f-span", 2 * DAY + 900, "Filter span new");
    filter_thread_new.sender.address = "carol@example.test".into();
    extra.extend([filter_thread_old, filter_thread_mid, filter_thread_new]);
    test.engine.add_messages(ACCOUNT, &extra).await?;

    // Combined FTS + all structured filters.
    let with_fts = test
        .engine
        .search_conversations(
            SearchScope::Account(ACCOUNT),
            "report from:ALICE@example.test to:BOB.CC@example.test has:attachment in:Inbox after:1970-01-03 before:1970-01-04",
            10,
            true,
            None,
        )
        .await?;
    assert_eq!(with_fts.conversations.len(), 1);
    assert_eq!(with_fts.conversations[0].latest.subject, "Quarterly report");

    // Multi-batch FTS + text-filter stepping: all 300 newer noise messages pass
    // FTS + `in:Inbox` + `unread_only` (filling batch 1 of 256) and are rejected
    // only by `from:ALICE`, forcing progressive keyset stepping past batch 1.
    let stepped_text_filter = test
        .engine
        .search_conversations(
            SearchScope::Account(ACCOUNT),
            "report from:ALICE@example.test in:Inbox",
            10,
            true,
            None,
        )
        .await?;
    let stepped_subjects: Vec<&str> = stepped_text_filter
        .conversations
        .iter()
        .map(|row| row.latest.subject.as_str())
        .collect();
    assert_eq!(
        stepped_subjects,
        ["Quarterly report inline", "Quarterly report"]
    );

    // Same combined filters WITHOUT FTS words.
    let without_fts = test
        .engine
        .search_conversations(
            SearchScope::Account(ACCOUNT),
            "from:ALICE@example.test to:BOB.CC@example.test has:attachment in:Inbox after:1970-01-03 before:1970-01-04",
            10,
            true,
            None,
        )
        .await?;
    assert_eq!(without_fts.conversations.len(), 1);
    assert_eq!(
        without_fts.conversations[0].latest.subject,
        "Quarterly report"
    );

    // Filter-only pagination across a thread spanning the page cursor.
    let carol_rows = pages(
        &test.engine,
        SearchScope::Account(ACCOUNT),
        "from:carol@example.test",
        false,
    )
    .await?;
    let carol_subjects: Vec<&str> = carol_rows.iter().map(|row| row.1.as_str()).collect();
    assert_eq!(carol_subjects, ["Filter span new", "Filter mid"]);

    // Impossible ranges and `in:Trash` return empty both with and without FTS.
    assert!(subjects(&test.engine, "report in:Trash").await?.is_empty());
    assert!(subjects(&test.engine, "in:Trash").await?.is_empty());
    assert!(
        subjects(&test.engine, "report after:1970-01-05 before:1970-01-02")
            .await?
            .is_empty()
    );
    Ok(())
}

#[tokio::test]
async fn trashed_or_unmapped_newer_siblings_do_not_suppress_older_inbox_matches() -> TestResult {
    let test = TestEngine::new();
    let mailboxes = common::label_mailboxes();
    let trash = MailboxId(2);
    test.engine
        .open_account(ACCOUNT, profile("TrashEdge", common::FULL_ACCESS))
        .await?;
    test.engine.add_mailboxes(ACCOUNT, &mailboxes).await?;

    // Thread A: older match in Inbox (t=10), newer match in Trash (t=40).
    let a_inbox = threaded("a", 10, "Report A inbox older");
    let a_trash = NewMessage {
        mailboxes: vec![trash],
        ..threaded("a", 40, "Report A trash newer")
    };
    // Thread B: older match in Trash (t=15), newer match in Inbox (t=35).
    let b_trash = NewMessage {
        mailboxes: vec![trash],
        ..threaded("b", 15, "Report B trash older")
    };
    let b_inbox = threaded("b", 35, "Report B inbox newer");
    // Thread C: older match in Inbox (t=20), newer match has NO mailboxes (unmapped copy).
    let c_inbox = threaded("c", 20, "Report C inbox older");
    let c_unmapped = NewMessage {
        mailboxes: Vec::new(),
        ..threaded("c", 45, "Report C unmapped newer")
    };
    // Thread D: sits between them at t=30 so paging with limit=1 puts the cursor between
    // the invalid newer siblings (40, 45) and the valid older Inbox matches (10, 20).
    let d_inbox = threaded("d", 30, "Report D middle");

    test.engine
        .add_messages(
            ACCOUNT,
            &[
                a_inbox, a_trash, b_trash, b_inbox, c_inbox, c_unmapped, d_inbox,
            ],
        )
        .await?;

    // Page 1-by-1 with FTS: cursor moves past 35 -> 30 -> 20 -> 10.
    // Neither A's trashed sibling (t=40) nor C's unmapped sibling (t=45) may match OR
    // suppress A (t=10) and C (t=20) after the cursor!
    let fts_rows = pages(&test.engine, SearchScope::Account(ACCOUNT), "report", false).await?;
    assert_eq!(
        fts_rows,
        [
            (ACCOUNT, "Report B inbox newer".to_owned(), 2, 2),
            (ACCOUNT, "Report D middle".to_owned(), 1, 1),
            (ACCOUNT, "Report C inbox older".to_owned(), 2, 2),
            (ACCOUNT, "Report A inbox older".to_owned(), 2, 2),
        ]
    );

    // Same exact behavior for a filter-only search (`from:ana@example.test`).
    let filter_rows = pages(
        &test.engine,
        SearchScope::Account(ACCOUNT),
        "from:ana@example.test",
        false,
    )
    .await?;
    assert_eq!(filter_rows, fts_rows);
    Ok(())
}

#[tokio::test]
async fn fts_giant_newest_thread_skips_past_seen_thread_across_batches() -> TestResult {
    let test = TestEngine::new();
    let mut batch = Vec::with_capacity(355);
    // 350 newest matching messages all in one thread (> INITIAL_BATCH_MIN = 256),
    // forcing progressive batching with `thread_id NOT IN (...)` to skip the rest
    // of the giant thread and discover older matching threads.
    for i in 0..350_i64 {
        batch.push(threaded(
            "giant-thread",
            100_000 + i * 10,
            &format!("Giant report #{i}"),
        ));
    }
    for i in 1..=5_i64 {
        batch.push(threaded(
            &format!("older-thread-{i}"),
            i * 1_000,
            &format!("Older report #{i}"),
        ));
    }
    open_with(&test, ACCOUNT, &batch).await?;

    let first_page = search(&test.engine, "report", 3).await?;
    let first_subjects: Vec<&str> = first_page
        .conversations
        .iter()
        .map(|row| row.latest.subject.as_str())
        .collect();
    assert_eq!(
        first_subjects,
        ["Giant report #349", "Older report #5", "Older report #4"]
    );
    let cursor = first_page.older.ok_or("expected second page cursor")?;

    let second_page = test
        .engine
        .search_conversations(
            SearchScope::Account(ACCOUNT),
            "report",
            10,
            false,
            Some(cursor),
        )
        .await?;
    let second_subjects: Vec<&str> = second_page
        .conversations
        .iter()
        .map(|row| row.latest.subject.as_str())
        .collect();
    assert_eq!(
        second_subjects,
        ["Older report #3", "Older report #2", "Older report #1"]
    );
    assert!(second_page.older.is_none());
    Ok(())
}
