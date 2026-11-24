//! Local search over the real schema: what it finds, what it must not find, and
//! that hostile input can never break it.
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, profile, synthetic_message, target};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Change, Command, Engine, Folder, MailboxId, NewMessage, SearchCursor, SyncCoverage,
    SyncSettings,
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

async fn subjects(engine: &Engine, text: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let results = engine.search(ACCOUNT, text, 50).await?;
    Ok(results.messages.into_iter().map(|m| m.subject).collect())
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
        let results = test.engine.search(ACCOUNT, text, 10).await;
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
    assert_eq!(
        engine.search(ACCOUNT, "example", 2).await?.messages.len(),
        2
    );
    // Zero is treated as one, not as "no limit".
    assert_eq!(
        engine.search(ACCOUNT, "example", 0).await?.messages.len(),
        1
    );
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
        test.engine.search(ACCOUNT, "tracking", 10).await?.coverage,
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

    let found = test.engine.search(ACCOUNT, "tracking 4711", 10).await?;
    assert_eq!(found.messages.len(), 1);
    assert_eq!(found.coverage, SyncCoverage::Complete);

    provider.delete("m1");
    test.engine
        .synchronize_once(ACCOUNT, &provider, settings)
        .await?;
    assert!(
        test.engine
            .search(ACCOUNT, "tracking", 10)
            .await?
            .messages
            .is_empty()
    );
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
        .search_filtered(ACCOUNT, "example", 50, true)
        .await?
        .messages;
    let everything = engine.search(ACCOUNT, "example", 50).await?.messages;

    assert_eq!(everything.len(), 5);
    assert_eq!(unread.len(), 4);
    assert!(unread.iter().all(|found| found.state.unread));
    assert!(unread.iter().all(|found| found.subject != "Read receipt"));
    Ok(())
}

#[tokio::test]
async fn pages_continue_after_the_last_result_without_gaps_or_repeats() -> TestResult {
    let test = searchable().await?;
    let engine = &test.engine;
    let mut seen = Vec::new();
    let mut after = None;
    loop {
        let page = engine
            .search_page(ACCOUNT, "example", 3, false, after)
            .await?;
        let Some(last) = page.messages.last() else {
            break;
        };
        after = Some(SearchCursor::after(last));
        seen.extend(page.messages.into_iter().map(|message| message.subject));
    }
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
    let engine = &test.engine;
    engine
        .open_account(ACCOUNT, profile("Search", common::FULL_ACCESS))
        .await?;
    engine
        .add_mailboxes(ACCOUNT, &common::label_mailboxes())
        .await?;
    let same_moment: Vec<NewMessage> = (0..5)
        .map(|index| NewMessage {
            received_at: 1_000,
            subject: format!("Twin {index}"),
            ..message(1, "Twin · twin@example.test", "", "same moment")
        })
        .collect();
    engine.add_messages(ACCOUNT, &same_moment).await?;

    let mut ids = Vec::new();
    let mut after = None;
    for _ in 0..10 {
        let page = engine.search_page(ACCOUNT, "twin", 2, false, after).await?;
        let Some(last) = page.messages.last() else {
            break;
        };
        after = Some(SearchCursor::after(last));
        ids.extend(page.messages.iter().map(|message| message.id.0));
    }
    assert_eq!(ids, [5, 4, 3, 2, 1], "newest first, each exactly once");
    Ok(())
}

#[tokio::test]
async fn filters_work_without_text_and_conversation_pages_do_not_repeat() -> TestResult {
    use hotkey_engine::SearchFilters;
    let test = searchable().await?;
    let found = test
        .engine
        .search(ACCOUNT, "from:ANA@example.test", 20)
        .await?;
    assert_eq!(found.messages.len(), 1);
    assert_eq!(found.messages[0].subject, "Quarterly report");
    assert!(
        test.engine
            .search(ACCOUNT, "in:Missing", 20)
            .await?
            .messages
            .is_empty()
    );
    assert!(
        test.engine
            .search(ACCOUNT, "has:attachment", 20)
            .await?
            .messages
            .is_empty()
    );
    let mut first = message(10, "Thread", "Shared", "matching");
    first.provider_thread = Some("shared-thread".into());
    first.received_at = 10;
    first.reply_headers.to = vec![hotkey_engine::mime::Address {
        name: None,
        address: "reader@example.test".into(),
    }];
    let mut second = first.clone();
    second.received_at = 20;
    test.engine.add_messages(ACCOUNT, &[first, second]).await?;
    let filters = SearchFilters {
        recipient: Some("READER@example.test".into()),
        conversations: true,
        ..Default::default()
    };
    let page = test
        .engine
        .search_with_filters(ACCOUNT, "matching", &filters, 1, false, None)
        .await?;
    assert_eq!(page.messages.len(), 1);
    assert_eq!(page.messages[0].received_at, 20);
    let next = test
        .engine
        .search_with_filters(
            ACCOUNT,
            "matching",
            &filters,
            1,
            false,
            Some(SearchCursor::after(&page.messages[0])),
        )
        .await?;
    assert!(next.messages.is_empty());
    let bounded = SearchFilters {
        received_after: Some(10),
        received_before: Some(20),
        ..Default::default()
    };
    let page = test
        .engine
        .search_with_filters(ACCOUNT, "matching", &bounded, 20, false, None)
        .await?;
    assert_eq!(page.messages.len(), 1);
    assert_eq!(page.messages[0].received_at, 10);
    Ok(())
}

#[tokio::test]
async fn unified_search_pages_equal_timestamps_across_accounts() -> TestResult {
    use hotkey_engine::SearchFilters;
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
            .search_unified("Quarterly", &SearchFilters::default(), 1, false, after)
            .await?;
        assert_eq!(page.coverage.len(), 2);
        seen.extend(page.hits.iter().map(|hit| (hit.account_id, hit.message.id)));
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
async fn unified_search_reads_filter_words_and_groups_conversations() -> TestResult {
    use hotkey_engine::SearchFilters;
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
    let unified = |text: &'static str| {
        let engine = &test.engine;
        async move {
            let filters = SearchFilters {
                conversations: true,
                ..Default::default()
            };
            let found = engine
                .search_unified(text, &filters, 20, false, None)
                .await?;
            Ok::<_, hotkey_engine::Error>(found)
        }
    };

    let from_ana = unified("quarterly from:ANA@example.test").await?;
    let accounts: Vec<AccountId> = from_ana.hits.iter().map(|hit| hit.account_id).collect();
    assert_eq!(accounts, [other, ACCOUNT]);

    let everything = unified("quarterly").await?;
    let in_other = everything
        .hits
        .iter()
        .filter(|hit| hit.account_id == other)
        .count();
    assert_eq!(in_other, 2);

    let ungrouped = test
        .engine
        .search_unified("plan", &SearchFilters::default(), 20, false, None)
        .await?;
    assert_eq!(ungrouped.hits.len(), 2);
    assert_eq!(unified("plan").await?.hits.len(), 1);

    let in_inbox = unified("quarterly in:inbox").await?;
    assert_eq!(in_inbox.hits.len(), everything.hits.len());
    let in_missing = unified("quarterly in:Missing").await?;
    assert!(in_missing.hits.is_empty());
    assert_eq!(in_missing.coverage.len(), 2);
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
    let found = test
        .engine
        .search(ACCOUNT, "has:attachment in:Inbox", 20)
        .await?;
    assert_eq!(found.messages.len(), 1);
    assert!(
        test.engine
            .search(ACCOUNT, "has:attachment in:Trash", 20)
            .await?
            .messages
            .is_empty()
    );
    Ok(())
}
