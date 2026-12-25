//! Labels as folders: nested labels list their descendants, a path can name a folder
//! that has no label of its own, and an inbox category lists only Inbox mail.
mod common;

use common::{FULL_ACCESS, TestEngine, TestResult, label_mailboxes, profile, synthetic_message};
use hotkey_engine::{
    AccountId, Category, Change, Command, ConversationPage, ConversationScope, Engine, Error,
    MailboxId, MailboxKind, MessageTarget, NewMailbox, NewMessage, Outcome, PagePosition,
    PageRequest, StarColor,
};

const ACCOUNT: AccountId = AccountId(1);
const OTHER_ACCOUNT: AccountId = AccountId(2);

fn label(name: &str, reference: &str) -> NewMailbox {
    NewMailbox {
        name: name.into(),
        provider_ref: Some(reference.into()),
        ..NewMailbox::default()
    }
}

fn category(category: Category, reference: &str) -> NewMailbox {
    NewMailbox {
        name: reference.into(),
        provider_ref: Some(reference.into()),
        kind: MailboxKind::Category(category),
        ..NewMailbox::default()
    }
}

fn message(received_at: i64, mailboxes: &[MailboxId]) -> NewMessage {
    NewMessage {
        received_at,
        subject: format!("Subject {received_at}"),
        ..synthetic_message(1, "Test", mailboxes)
    }
}

fn arrivals(page: &ConversationPage) -> Vec<i64> {
    page.conversations
        .iter()
        .map(|conversation| conversation.latest.received_at)
        .collect()
}

async fn list(engine: &Engine, scope: ConversationScope<'_>) -> Result<ConversationPage, Error> {
    engine
        .conversation_page(scope, PageRequest::newest(20)?)
        .await
}

fn mailbox_scope(account: AccountId, mailbox: MailboxId) -> ConversationScope<'static> {
    ConversationScope::Mailbox {
        account,
        mailbox: Some(mailbox),
    }
}

/// The Inbox and Trash, then the given mailboxes; returns every ID in that order.
async fn open_with(
    test: &TestEngine,
    account: AccountId,
    extra: &[NewMailbox],
) -> Result<Vec<MailboxId>, Error> {
    test.engine
        .open_account(account, profile("Test", FULL_ACCESS))
        .await?;
    let mut mailboxes = label_mailboxes();
    mailboxes.extend_from_slice(extra);
    test.engine.add_mailboxes(account, &mailboxes).await
}

#[tokio::test]
async fn a_label_lists_the_labels_nested_under_it() -> TestResult {
    let test = TestEngine::new();
    let ids = open_with(
        &test,
        ACCOUNT,
        &[
            label("Clients", "Label_1"),
            label("Clients/Acme", "Label_2"),
            label("clients/acme/Invoices", "Label_3"),
            label("Clients Archive", "Label_4"),
            label("Personal", "Label_5"),
        ],
    )
    .await?;
    let [_, _, clients, acme, invoices, lookalike, personal] = ids[..] else {
        return Err("seven mailboxes".into());
    };
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, &[clients]),
                message(20, &[acme]),
                message(30, &[invoices]),
                message(40, &[lookalike]),
                message(50, &[personal]),
            ],
        )
        .await?;

    let top = list(&test.engine, mailbox_scope(ACCOUNT, clients)).await?;
    // A name that merely starts with the same letters is not below it.
    assert_eq!(arrivals(&top), [30, 20, 10]);
    assert_eq!(top.total, 3);
    let middle = list(&test.engine, mailbox_scope(ACCOUNT, acme)).await?;
    assert_eq!(arrivals(&middle), [30, 20]);
    let leaf = list(&test.engine, mailbox_scope(ACCOUNT, invoices)).await?;
    assert_eq!(arrivals(&leaf), [30]);
    Ok(())
}

#[tokio::test]
async fn a_thread_in_two_nested_labels_is_one_row() -> TestResult {
    let test = TestEngine::new();
    let ids = open_with(
        &test,
        ACCOUNT,
        &[
            label("Clients", "Label_1"),
            label("Clients/Acme", "Label_2"),
        ],
    )
    .await?;
    let [_, _, clients, acme] = ids[..] else {
        return Err("four mailboxes".into());
    };
    test.engine
        .add_messages(ACCOUNT, &[message(10, &[clients, acme])])
        .await?;

    let page = list(&test.engine, mailbox_scope(ACCOUNT, clients)).await?;
    assert_eq!(arrivals(&page), [10]);
    assert_eq!(page.total, 1);
    Ok(())
}

#[tokio::test]
async fn a_path_without_a_label_of_its_own_lists_its_descendants() -> TestResult {
    let test = TestEngine::new();
    let ids = open_with(
        &test,
        ACCOUNT,
        &[
            label("Clients/Acme", "Label_1"),
            label("Clients/Globex", "Label_2"),
            label("Other", "Label_3"),
        ],
    )
    .await?;
    let [_, _, acme, globex, other] = ids[..] else {
        return Err("five mailboxes".into());
    };
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, &[acme]),
                message(20, &[globex]),
                message(30, &[other]),
            ],
        )
        .await?;

    let folder = |account, path| ConversationScope::Folder { account, path };
    let clients = folder(ACCOUNT, "Clients");
    assert_eq!(arrivals(&list(&test.engine, clients).await?), [20, 10]);
    let missing = list(&test.engine, folder(ACCOUNT, "Nowhere")).await;
    assert!(matches!(missing, Err(Error::MailboxNotFound)));

    let first = test
        .engine
        .conversation_page(clients, PageRequest::newest(1)?)
        .await?;
    let older = PagePosition::OlderThan(first.older.ok_or("an older page")?);
    let request = PageRequest::new(older, 1)?;
    let second = test.engine.conversation_page(clients, request).await?;
    assert_eq!(arrivals(&second), [10]);
    // Another account's cursor is refused, even for an account that does not exist.
    let foreign = folder(OTHER_ACCOUNT, "Clients");
    let refused = test.engine.conversation_page(foreign, request).await;
    assert!(matches!(refused, Err(Error::InvalidPage)));
    Ok(())
}

#[tokio::test]
async fn a_category_lists_only_the_inbox_mail_that_carries_it() -> TestResult {
    let test = TestEngine::new();
    let ids = open_with(
        &test,
        ACCOUNT,
        &[category(Category::Promotions, "CATEGORY_PROMOTIONS")],
    )
    .await?;
    let [inbox, _, promotions] = ids[..] else {
        return Err("three mailboxes".into());
    };
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, &[inbox, promotions]),
                message(20, &[promotions]),
                message(30, &[inbox]),
            ],
        )
        .await?;

    let page = list(&test.engine, mailbox_scope(ACCOUNT, promotions)).await?;
    // The archived message (20) keeps its label but has left the Inbox.
    assert_eq!(arrivals(&page), [10]);
    assert_eq!(page.total, 1);
    let unread = test
        .engine
        .conversation_page(
            mailbox_scope(ACCOUNT, promotions),
            PageRequest::newest(20)?.unread_only(true),
        )
        .await?;
    assert_eq!(arrivals(&unread), [10]);
    Ok(())
}

#[tokio::test]
async fn a_category_merges_across_the_accounts_that_have_it() -> TestResult {
    let test = TestEngine::new();
    let first = open_with(
        &test,
        ACCOUNT,
        &[category(Category::Social, "CATEGORY_SOCIAL")],
    )
    .await?;
    let second = open_with(&test, OTHER_ACCOUNT, &[]).await?;
    let third_account = AccountId(3);
    let third = open_with(
        &test,
        third_account,
        &[category(Category::Social, "CATEGORY_SOCIAL")],
    )
    .await?;
    test.engine
        .add_messages(third_account, &[message(40, &[third[0], third[2]])])
        .await?;
    let [inbox, _, social] = first[..] else {
        return Err("three mailboxes".into());
    };
    test.engine
        .add_messages(
            ACCOUNT,
            &[message(10, &[inbox, social]), message(20, &[inbox])],
        )
        .await?;
    test.engine
        .add_messages(OTHER_ACCOUNT, &[message(30, &[second[0]])])
        .await?;

    let page = list(
        &test.engine,
        ConversationScope::UnifiedCategory(Category::Social),
    )
    .await?;
    // The second account has no Social category, so it is left out.
    assert_eq!(arrivals(&page), [40, 10]);
    assert_eq!(
        page.conversations
            .iter()
            .map(|row| row.account_id)
            .collect::<Vec<_>>(),
        [third_account, ACCOUNT]
    );
    Ok(())
}

#[tokio::test]
async fn kinds_and_colors_are_stored_and_updated_by_provider_reference() -> TestResult {
    let test = TestEngine::new();
    open_with(
        &test,
        ACCOUNT,
        &[
            NewMailbox {
                name: "Clients".into(),
                provider_ref: Some("Label_1".into()),
                color: Some("#16a765".into()),
                ..NewMailbox::default()
            },
            NewMailbox {
                name: "RED_STAR".into(),
                provider_ref: Some("RED_STAR".into()),
                kind: MailboxKind::Star(StarColor::Red),
                ..NewMailbox::default()
            },
        ],
    )
    .await?;
    let before = test.engine.mailboxes(ACCOUNT).await?;
    let original_id = before
        .iter()
        .find(|mailbox| mailbox.name == "Clients")
        .ok_or("label")?
        .id;
    assert_eq!(
        before
            .iter()
            .find(|mailbox| mailbox.id == original_id)
            .ok_or("label")?
            .kind,
        MailboxKind::Label
    );
    // The next sync classifies an existing provider reference without changing its ID.
    test.engine
        .add_mailboxes(
            ACCOUNT,
            &[NewMailbox {
                name: "Clients".into(),
                provider_ref: Some("Label_1".into()),
                color: Some("#4986e7".into()),
                kind: MailboxKind::Category(Category::Social),
                ..NewMailbox::default()
            }],
        )
        .await?;

    let mailboxes = test.engine.mailboxes(ACCOUNT).await?;
    let clients = mailboxes
        .iter()
        .find(|mailbox| mailbox.name == "Clients")
        .ok_or("the label")?;
    assert_eq!(clients.id, original_id);
    assert_eq!(clients.kind, MailboxKind::Category(Category::Social));
    assert_eq!(clients.color.as_deref(), Some("#4986e7"));
    let star = mailboxes
        .iter()
        .find(|mailbox| mailbox.name == "RED_STAR")
        .ok_or("the star")?;
    assert_eq!(star.kind, MailboxKind::Star(StarColor::Red));
    assert_eq!(star.color, None);
    Ok(())
}

#[tokio::test]
async fn categories_and_colored_stars_are_not_labels_a_person_applies() -> TestResult {
    let test = TestEngine::new();
    let ids = open_with(
        &test,
        ACCOUNT,
        &[
            category(Category::Promotions, "CATEGORY_PROMOTIONS"),
            NewMailbox {
                name: "RED_STAR".into(),
                provider_ref: Some("RED_STAR".into()),
                kind: MailboxKind::Star(StarColor::Red),
                ..NewMailbox::default()
            },
            label("Receipts", "Label_1"),
        ],
    )
    .await?;
    let [inbox, _, promotions, red_star, receipts] = ids[..] else {
        return Err("five mailboxes".into());
    };
    let message_id = test
        .engine
        .add_messages(ACCOUNT, &[message(10, &[inbox])])
        .await?[0];
    let target = MessageTarget {
        account_id: ACCOUNT,
        message_id,
    };

    for refused in [promotions, red_star] {
        for change in [Change::AddLabel(refused), Change::MoveToMailbox(refused)] {
            let result = test.engine.execute(Command { target, change }).await;
            assert!(matches!(result, Err(Error::OrganizeUnavailable)));
        }
    }
    // An ordinary label still works, and moving to it leaves the Inbox.
    let outcome = test
        .engine
        .execute(Command {
            target,
            change: Change::MoveToMailbox(receipts),
        })
        .await?;
    assert!(matches!(outcome, Outcome::Recorded { .. }));
    let moved = test.engine.message(ACCOUNT, message_id).await?;
    assert_eq!(moved.mailboxes, [receipts]);
    Ok(())
}

#[tokio::test]
async fn starred_lists_plain_and_color_only_memberships_without_duplicates() -> TestResult {
    let test = TestEngine::new();
    let ids = open_with(
        &test,
        ACCOUNT,
        &[
            NewMailbox {
                role: Some(hotkey_engine::Role::Starred),
                ..label("Starred", "STARRED")
            },
            NewMailbox {
                kind: MailboxKind::Star(StarColor::Red),
                ..label("Red", "RED_STAR")
            },
        ],
    )
    .await?;
    let (inbox, starred, red) = (ids[0], ids[2], ids[3]);
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, &[inbox, starred]),
                message(20, &[inbox, red]),
                message(30, &[inbox, starred, red]),
                message(40, &[inbox]),
            ],
        )
        .await?;
    for scope in [
        mailbox_scope(ACCOUNT, starred),
        ConversationScope::UnifiedRole(hotkey_engine::Role::Starred),
    ] {
        let page = list(&test.engine, scope).await?;
        assert_eq!(page.total, 3);
        assert_eq!(arrivals(&page), [30, 20, 10]);
    }
    let inbox_page = list(&test.engine, mailbox_scope(ACCOUNT, inbox)).await?;
    assert_eq!(arrivals(&inbox_page), [40, 30, 20, 10]);
    Ok(())
}

#[tokio::test]
async fn starred_unread_counts_deduplicate_threads_across_all_star_memberships() -> TestResult {
    let test = TestEngine::new();
    let ids = open_with(
        &test,
        ACCOUNT,
        &[
            NewMailbox {
                role: Some(hotkey_engine::Role::Starred),
                ..label("Starred", "STARRED")
            },
            NewMailbox {
                kind: MailboxKind::Star(StarColor::Red),
                ..label("Red", "RED_STAR")
            },
        ],
    )
    .await?;
    let (inbox, starred, red) = (ids[0], ids[2], ids[3]);
    let messages = test
        .engine
        .add_messages(
            ACCOUNT,
            &[
                message(10, &[inbox, starred]),
                message(20, &[inbox, red]),
                message(30, &[inbox, starred, red]),
                NewMessage {
                    provider_thread: Some("split".into()),
                    ..message(40, &[inbox, starred])
                },
                NewMessage {
                    provider_thread: Some("split".into()),
                    ..message(50, &[inbox, red])
                },
                NewMessage {
                    unread: false,
                    ..message(60, &[inbox, red])
                },
                message(70, &[inbox]),
            ],
        )
        .await?;
    for expected in [4, 3] {
        let counts = test.engine.unread_counts(ACCOUNT).await?;
        let count = counts
            .iter()
            .find(|count| count.mailbox == starred)
            .ok_or("Starred count")?;
        assert_eq!(count.conversations, expected);
        let unread = test
            .engine
            .conversation_page(
                mailbox_scope(ACCOUNT, starred),
                PageRequest::newest(20)?.unread_only(true),
            )
            .await?;
        assert_eq!(unread.total, expected);
        if expected == 4 {
            let outcome = test
                .engine
                .execute(Command {
                    target: MessageTarget {
                        account_id: ACCOUNT,
                        message_id: messages[1],
                    },
                    change: Change::SetUnread(false),
                })
                .await?;
            assert!(matches!(outcome, Outcome::Recorded { .. }));
        }
    }
    Ok(())
}

#[tokio::test]
async fn nested_folders_unread_filter_keeps_the_newest_message_across_descendants() -> TestResult {
    let test = TestEngine::new();
    let ids = open_with(
        &test,
        ACCOUNT,
        &[
            label("Clients", "Label_1"),
            label("Clients/Acme", "Label_2"),
            label("Clients/Globex", "Label_3"),
        ],
    )
    .await?;
    let [_, _, clients, acme, globex] = ids[..] else {
        return Err("five mailboxes".into());
    };
    // Thread A has an older unread message in Acme and a newer read message in Globex.
    // Thread B is fully read in Acme. Thread C is unread in Clients.
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                NewMessage {
                    provider_thread: Some("thread-a".into()),
                    unread: true,
                    ..message(10, &[acme])
                },
                NewMessage {
                    provider_thread: Some("thread-a".into()),
                    unread: false,
                    ..message(30, &[globex])
                },
                NewMessage {
                    provider_thread: Some("thread-b".into()),
                    unread: false,
                    ..message(25, &[acme])
                },
                NewMessage {
                    provider_thread: Some("thread-c".into()),
                    unread: true,
                    ..message(20, &[clients])
                },
            ],
        )
        .await?;

    let scope = mailbox_scope(ACCOUNT, clients);
    let first = test
        .engine
        .conversation_page(scope, PageRequest::newest(1)?.unread_only(true))
        .await?;
    assert_eq!(first.total, 2);
    assert_eq!(arrivals(&first), [30]);

    let older = first.older.ok_or("older page")?;
    let second = test
        .engine
        .conversation_page(
            scope,
            PageRequest::new(PagePosition::OlderThan(older), 1)?.unread_only(true),
        )
        .await?;
    assert_eq!(arrivals(&second), [20]);

    let newer = second.newer.ok_or("newer page")?;
    let back = test
        .engine
        .conversation_page(
            scope,
            PageRequest::new(PagePosition::NewerThan(newer), 1)?.unread_only(true),
        )
        .await?;
    assert_eq!(arrivals(&back), [30]);
    Ok(())
}

#[tokio::test]
async fn category_intersection_handles_split_threads_unread_filtering_and_reminders() -> TestResult
{
    let test = TestEngine::new();
    let ids = open_with(
        &test,
        ACCOUNT,
        &[category(Category::Promotions, "CATEGORY_PROMOTIONS")],
    )
    .await?;
    let [inbox, _, promotions] = ids[..] else {
        return Err("three mailboxes".into());
    };
    let stored = test
        .engine
        .add_messages(
            ACCOUNT,
            &[
                // Thread split: separate messages in Inbox and Promotions, none in both -> excluded.
                NewMessage {
                    provider_thread: Some("split".into()),
                    unread: true,
                    ..message(10, &[inbox])
                },
                NewMessage {
                    provider_thread: Some("split".into()),
                    unread: true,
                    ..message(60, &[promotions])
                },
                // Thread archived-newer: older message in Inbox+Promotions (unread),
                // newer archived message in Promotions only -> listed at t=15, below t=30.
                NewMessage {
                    provider_thread: Some("archived-newer".into()),
                    unread: true,
                    ..message(15, &[inbox, promotions])
                },
                NewMessage {
                    provider_thread: Some("archived-newer".into()),
                    unread: false,
                    ..message(50, &[promotions])
                },
                // Thread read-in-both: read message in Inbox+Promotions, unread messages
                // outside the intersection -> listed in all, excluded from unread_only.
                NewMessage {
                    provider_thread: Some("read-in-both".into()),
                    unread: false,
                    ..message(25, &[inbox, promotions])
                },
                NewMessage {
                    provider_thread: Some("read-in-both".into()),
                    unread: true,
                    ..message(26, &[promotions])
                },
                NewMessage {
                    provider_thread: Some("read-in-both".into()),
                    unread: true,
                    ..message(27, &[inbox])
                },
                // Ordinary matching conversation at t=30.
                NewMessage {
                    provider_thread: Some("ordinary".into()),
                    unread: true,
                    ..message(30, &[inbox, promotions])
                },
                // Reminded conversation in Inbox+Promotions -> hidden from category.
                NewMessage {
                    provider_thread: Some("reminded".into()),
                    unread: true,
                    ..message(40, &[inbox, promotions])
                },
            ],
        )
        .await?;
    let reminded_thread = test.engine.message(ACCOUNT, stored[8]).await?.thread_id;
    test.engine
        .set_reminder(ACCOUNT, reminded_thread, 9_000, 1_000)
        .await?;

    let scope = mailbox_scope(ACCOUNT, promotions);
    let all = test
        .engine
        .conversation_page(scope, PageRequest::newest(10)?)
        .await?;
    assert_eq!(all.total, 3);
    assert_eq!(arrivals(&all), [30, 25, 15]);

    // Walk forward and backward one row at a time across the split-thread order.
    let first = test
        .engine
        .conversation_page(scope, PageRequest::newest(1)?)
        .await?;
    assert_eq!(arrivals(&first), [30]);
    let second = test
        .engine
        .conversation_page(
            scope,
            PageRequest::new(PagePosition::OlderThan(first.older.ok_or("older")?), 1)?,
        )
        .await?;
    assert_eq!(arrivals(&second), [25]);
    let third = test
        .engine
        .conversation_page(
            scope,
            PageRequest::new(PagePosition::OlderThan(second.older.ok_or("older")?), 1)?,
        )
        .await?;
    assert_eq!(arrivals(&third), [15]);
    let back = test
        .engine
        .conversation_page(
            scope,
            PageRequest::new(PagePosition::NewerThan(third.newer.ok_or("newer")?), 1)?,
        )
        .await?;
    assert_eq!(arrivals(&back), [25]);

    let unread = test
        .engine
        .conversation_page(scope, PageRequest::newest(10)?.unread_only(true))
        .await?;
    assert_eq!(unread.total, 2);
    assert_eq!(arrivals(&unread), [30, 15]);
    Ok(())
}

#[tokio::test]
async fn empty_and_all_read_mailboxes_return_empty_conversation_pages() -> TestResult {
    let test = TestEngine::new();
    let ids = open_with(&test, ACCOUNT, &[label("Empty", "Label_1")]).await?;
    let [inbox, _, empty] = ids[..] else {
        return Err("three mailboxes".into());
    };
    test.engine
        .add_messages(
            ACCOUNT,
            &[NewMessage {
                unread: false,
                ..message(10, &[inbox])
            }],
        )
        .await?;

    let empty_page = list(&test.engine, mailbox_scope(ACCOUNT, empty)).await?;
    assert!(empty_page.conversations.is_empty());
    assert_eq!(empty_page.total, 0);

    let unread_inbox = test
        .engine
        .conversation_page(
            mailbox_scope(ACCOUNT, inbox),
            PageRequest::newest(10)?.unread_only(true),
        )
        .await?;
    assert!(unread_inbox.conversations.is_empty());
    assert_eq!(unread_inbox.total, 0);
    Ok(())
}

#[tokio::test]
async fn category_unread_paging_handles_split_and_mixed_read_threads_across_cursors() -> TestResult
{
    let test = TestEngine::new();
    let ids = open_with(
        &test,
        ACCOUNT,
        &[NewMailbox {
            name: "Promotions".into(),
            kind: MailboxKind::Category(hotkey_engine::Category::Promotions),
            provider_ref: Some("CATEGORY_PROMOTIONS".into()),
            ..NewMailbox::default()
        }],
    )
    .await?;
    let [inbox, _, promotions] = ids[..] else {
        return Err("three mailboxes".into());
    };

    // Thread 1 (split, unread in intersection): newest in Promotions only (t=90, unread),
    // older in Inbox+Promotions (t=40, unread). True intersection arrival is 40.
    // Thread 2 (single, unread): Inbox+Promotions (t=70, unread) -> fast path.
    // Thread 3 (mixed read/unread, unread in intersection): newest in Inbox+Promotions (t=60, read),
    // older in Inbox+Promotions (t=20, unread). Both unread_count=1 < message_count=2.
    // Thread 4 (mixed read/unread, NO unread in intersection): newest in Inbox+Promotions (t=80, read),
    // older in Promotions only (t=15, unread), older in Inbox only (t=10, unread).
    // Thread 5 (single, unread): Inbox+Promotions (t=30, unread) -> fast path.
    test.engine
        .add_messages(
            ACCOUNT,
            &[
                NewMessage {
                    provider_thread: Some("t1".into()),
                    unread: true,
                    ..message(90, &[promotions])
                },
                NewMessage {
                    provider_thread: Some("t1".into()),
                    unread: true,
                    ..message(40, &[inbox, promotions])
                },
                NewMessage {
                    provider_thread: Some("t2".into()),
                    unread: true,
                    ..message(70, &[inbox, promotions])
                },
                NewMessage {
                    provider_thread: Some("t3".into()),
                    unread: false,
                    ..message(60, &[inbox, promotions])
                },
                NewMessage {
                    provider_thread: Some("t3".into()),
                    unread: true,
                    ..message(20, &[inbox, promotions])
                },
                NewMessage {
                    provider_thread: Some("t4".into()),
                    unread: false,
                    ..message(80, &[inbox, promotions])
                },
                NewMessage {
                    provider_thread: Some("t4".into()),
                    unread: true,
                    ..message(15, &[promotions])
                },
                NewMessage {
                    provider_thread: Some("t4".into()),
                    unread: true,
                    ..message(10, &[inbox])
                },
                NewMessage {
                    provider_thread: Some("t5".into()),
                    unread: true,
                    ..message(30, &[inbox, promotions])
                },
            ],
        )
        .await?;

    let scope = mailbox_scope(ACCOUNT, promotions);
    // Expected unread order: t2 (70), t3 (60), t1 (40), t5 (30). t4 must be excluded.
    let p1 = test
        .engine
        .conversation_page(scope, PageRequest::newest(2)?.unread_only(true))
        .await?;
    assert_eq!(p1.total, 4);
    assert_eq!(arrivals(&p1), [70, 60]);

    // Page 2 cursor is 60: t1 has cat_latest=90 >= 60 (above cursor!) but intersection=40 < 60.
    let p2 = test
        .engine
        .conversation_page(
            scope,
            PageRequest::new(PagePosition::OlderThan(p1.older.ok_or("older")?), 2)?
                .unread_only(true),
        )
        .await?;
    assert_eq!(p2.total, 4);
    assert_eq!(arrivals(&p2), [40, 30]);
    assert!(p2.older.is_none());

    // NewerThan from 40 should return [60, 70] (reversed back to [70, 60] in UI order).
    let back = test
        .engine
        .conversation_page(
            scope,
            PageRequest::new(PagePosition::NewerThan(p2.newer.ok_or("newer")?), 2)?
                .unread_only(true),
        )
        .await?;
    assert_eq!(arrivals(&back), [70, 60]);
    Ok(())
}

#[tokio::test]
async fn category_unread_mixed_read_threads_update_across_toggles() -> TestResult {
    let test = TestEngine::new();
    let mailboxes = open_with(
        &test,
        ACCOUNT,
        &[NewMailbox {
            name: "Promotions".into(),
            kind: MailboxKind::Category(hotkey_engine::Category::Promotions),
            provider_ref: Some("CATEGORY_PROMOTIONS".into()),
            ..NewMailbox::default()
        }],
    )
    .await?;
    let [inbox, _, promotions] = mailboxes[..] else {
        return Err("three mailboxes".into());
    };

    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[
                NewMessage {
                    provider_thread: Some("mixed".into()),
                    unread: false,
                    ..message(100, &[inbox, promotions])
                },
                NewMessage {
                    provider_thread: Some("mixed".into()),
                    unread: true,
                    ..message(50, &[inbox, promotions])
                },
                NewMessage {
                    provider_thread: Some("split-disjoint".into()),
                    unread: false,
                    ..message(90, &[inbox, promotions])
                },
                NewMessage {
                    provider_thread: Some("split-disjoint".into()),
                    unread: true,
                    ..message(40, &[promotions])
                },
                NewMessage {
                    provider_thread: Some("split-disjoint".into()),
                    unread: true,
                    ..message(30, &[inbox])
                },
            ],
        )
        .await?;

    let scope = mailbox_scope(ACCOUNT, promotions);
    let page = test
        .engine
        .conversation_page(scope, PageRequest::newest(10)?.unread_only(true))
        .await?;
    assert_eq!(page.total, 1);
    assert_eq!(arrivals(&page), [100]);

    let marked_read = test
        .engine
        .execute(hotkey_engine::Command {
            target: MessageTarget {
                account_id: ACCOUNT,
                message_id: ids[1],
            },
            change: Change::SetUnread(false),
        })
        .await?;
    assert!(matches!(
        marked_read,
        hotkey_engine::Outcome::Recorded { .. }
    ));
    let after_read = test
        .engine
        .conversation_page(scope, PageRequest::newest(10)?.unread_only(true))
        .await?;
    assert_eq!(after_read.total, 0);
    assert!(after_read.conversations.is_empty());

    let marked_unread = test
        .engine
        .execute(hotkey_engine::Command {
            target: MessageTarget {
                account_id: ACCOUNT,
                message_id: ids[0],
            },
            change: Change::SetUnread(true),
        })
        .await?;
    assert!(matches!(
        marked_unread,
        hotkey_engine::Outcome::Recorded { .. }
    ));
    let after_unread = test
        .engine
        .conversation_page(scope, PageRequest::newest(10)?.unread_only(true))
        .await?;
    assert_eq!(after_unread.total, 1);
    assert_eq!(arrivals(&after_unread), [100]);
    Ok(())
}
