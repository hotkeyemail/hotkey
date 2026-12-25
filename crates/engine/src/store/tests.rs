use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sqlx::{Connection, SqliteConnection};

use super::{AccountStore, DATABASE_FILE, MIGRATOR, StoreError};
use crate::organize::MembershipModel;
use crate::{
    Change, Error, Folder, MailboxId, MessageId, NewMailbox, NewMessage, Page, PageCursor,
    PagePosition, PageRequest, RemoteLocation, Role,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A uniquely named directory removed on drop, so failed assertions still clean up.
struct DisposableDirectory(PathBuf);

impl DisposableDirectory {
    fn new(label: &str) -> std::io::Result<Self> {
        let path =
            std::env::temp_dir().join(format!("hotkey-store-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for DisposableDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, PartialEq, Eq)]
struct DeltaRow {
    operation_id: i64,
    kind: String,
    mailbox_id: Option<i64>,
    unread: Option<i64>,
}

impl AccountStore {
    async fn pending_deltas(&self) -> Result<Vec<DeltaRow>, StoreError> {
        Ok(sqlx::query_as!(
            DeltaRow,
            "SELECT operation_id, kind, mailbox_id, unread FROM pending_deltas ORDER BY delta_id"
        )
        .fetch_all(&self.readers)
        .await?)
    }
}

fn mailbox(name: &str, role: Option<Role>, provider_ref: &str) -> NewMailbox {
    NewMailbox {
        name: name.into(),
        role,
        provider_ref: Some(provider_ref.into()),
        ..NewMailbox::default()
    }
}

fn message(received_at: i64, mailboxes: &[MailboxId]) -> NewMessage {
    NewMessage {
        received_at,
        sender: crate::mime::Address {
            name: Some(format!("Sender {received_at}")),
            address: format!("sender{received_at}@example.test"),
        },
        subject: format!("Subject {received_at}"),
        body: "Synthetic body".into(),
        unread: true,
        mailboxes: mailboxes.to_vec(),
        provider_thread: None,
        location: None,
        rfc_message_id: None,
        reply_headers: crate::ReplyHeaders::default(),
    }
}

fn located(received_at: i64, mailboxes: &[MailboxId], reference: &str) -> NewMessage {
    NewMessage {
        location: Some(RemoteLocation {
            scope: "account".into(),
            reference: reference.into(),
        }),
        ..message(received_at, mailboxes)
    }
}

const ACCOUNT: crate::AccountId = crate::AccountId(1);

fn first_page() -> Result<PageRequest, Error> {
    PageRequest::newest(10)
}

fn arrivals(page: &Page) -> Vec<i64> {
    page.messages
        .iter()
        .map(|message| message.received_at)
        .collect()
}

#[tokio::test]
async fn eviction_removes_multiple_batches_of_orphans_below_budget() -> TestResult {
    let directory = DisposableDirectory::new("eviction-orphans")?;
    let store = AccountStore::open(&directory.0).await?;
    let files = crate::file_store::FileStore::open(&directory.0.join("attachments"))?;

    for number in 0_u16..129 {
        let file = files
            .publish(&number.to_le_bytes()[..], 2)
            .map_err(|error| format!("{error:?}"))?;
        let mut writer = store.writer.lock().await;
        sqlx::query("INSERT INTO attachment_files (file_hash, size, last_access) VALUES (?, 2, 0)")
            .bind(file.hash)
            .execute(super::open_writer(&mut writer)?)
            .await?;
    }

    let report = store.evict_to_budget(1_000, None).await?;
    assert_eq!(report.files, 129);
    assert_eq!(report.bytes, 258);
    assert!(files.hashes()?.is_empty());

    let empty = store.evict_to_budget(1_000, None).await?;
    assert_eq!(empty.files, 0);
    Ok(())
}

/// Inbox, Trash and a custom label, as a Gmail account has them.
async fn labelled_store(directory: &Path) -> Result<(AccountStore, [MailboxId; 3]), StoreError> {
    let store = AccountStore::open(directory).await?;
    let ids = store
        .add_mailboxes(&[
            mailbox("Inbox", Some(Role::Inbox), "INBOX"),
            mailbox("Trash", Some(Role::Trash), "TRASH"),
            mailbox("Projects", None, "Label_1"),
        ])
        .await?;
    Ok((store, [ids[0], ids[1], ids[2]]))
}

#[tokio::test]
async fn mailboxes_are_matched_by_provider_reference_or_role() -> TestResult {
    let directory = DisposableDirectory::new("mailboxes")?;
    let (store, [inbox, _, projects]) = labelled_store(&directory.0).await?;

    let again = store
        .add_mailboxes(&[
            mailbox("Renamed project", None, "Label_1"),
            NewMailbox {
                name: "Inbox".into(),
                role: Some(Role::Inbox),
                provider_ref: None,
                ..NewMailbox::default()
            },
        ])
        .await?;

    assert_eq!(again, [projects, inbox]);
    let stored = store.mailboxes().await?;
    assert_eq!(stored.len(), 3);
    assert_eq!(stored[2].name, "Renamed project");
    assert_eq!(stored[0].role, Some(Role::Inbox));
    Ok(())
}

#[tokio::test]
async fn messages_are_stored_once_per_server_location_and_threaded_by_provider() -> TestResult {
    let directory = DisposableDirectory::new("messages")?;
    let (store, [inbox, _, projects]) = labelled_store(&directory.0).await?;
    let first = NewMessage {
        provider_thread: Some("thread-a".into()),
        ..located(1, &[inbox, projects], "m-1")
    };
    let reply = NewMessage {
        provider_thread: Some("thread-a".into()),
        ..located(2, &[inbox], "m-2")
    };

    let ids = store.add_messages(&[first.clone(), reply]).await?;
    let repeated = store.add_messages(&[first]).await?;

    assert_eq!(repeated, [ids[0]], "a known location is not stored again");
    let first_stored = store.message(ids[0]).await?.ok_or("first message")?;
    let reply_stored = store.message(ids[1]).await?.ok_or("reply")?;
    assert_eq!(first_stored.thread_id, reply_stored.thread_id);
    assert_eq!(first_stored.mailboxes, [inbox, projects]);
    assert_eq!(first_stored.state.folder, Folder::Inbox);

    let unthreaded = store.add_messages(&[message(3, &[inbox])]).await?;
    let unthreaded = store.message(unthreaded[0]).await?.ok_or("message")?;
    assert_ne!(unthreaded.thread_id, first_stored.thread_id);
    Ok(())
}

#[tokio::test]
async fn a_message_in_an_unknown_mailbox_stores_nothing() -> TestResult {
    let directory = DisposableDirectory::new("unknown-mailbox")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;

    let result = store
        .add_messages(&[message(1, &[inbox]), message(2, &[MailboxId(99)])])
        .await;

    assert!(matches!(result, Err(Error::MailboxNotFound)));
    assert_eq!(store.inbox_page(ACCOUNT, first_page()?).await?.total, 0);
    Ok(())
}

#[tokio::test]
async fn the_inbox_lists_newest_first() -> TestResult {
    let directory = DisposableDirectory::new("inbox-order")?;
    let (store, [inbox, trash, _]) = labelled_store(&directory.0).await?;
    store
        .add_messages(&[
            message(10, &[inbox]),
            message(30, &[inbox]),
            message(20, &[trash]),
        ])
        .await?;

    let page = store.inbox_page(ACCOUNT, first_page()?).await?;

    assert_eq!((arrivals(&page), page.total), (vec![30, 10], 2));
    assert_eq!(
        (page.older, page.newer),
        (None, None),
        "one page, nothing either side"
    );
    Ok(())
}

#[tokio::test]
async fn pages_walk_older_and_back_newer() -> TestResult {
    let directory = DisposableDirectory::new("keyset")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let messages: Vec<NewMessage> = (1..=7).map(|arrival| message(arrival, &[inbox])).collect();
    store.add_messages(&messages).await?;
    let page_of_three = |position| PageRequest::new(position, 3);

    let first = store
        .inbox_page(ACCOUNT, page_of_three(PagePosition::Newest)?)
        .await?;
    assert_eq!(arrivals(&first), [7, 6, 5]);
    assert_eq!(first.newer, None);
    let older = first.older.ok_or("a second page")?;
    assert_eq!(older.account_id, ACCOUNT);

    let second = store
        .inbox_page(ACCOUNT, page_of_three(PagePosition::OlderThan(older))?)
        .await?;
    assert_eq!(arrivals(&second), [4, 3, 2]);
    let third_cursor = second.older.ok_or("a third page")?;
    let third = store
        .inbox_page(
            ACCOUNT,
            page_of_three(PagePosition::OlderThan(third_cursor))?,
        )
        .await?;
    assert_eq!(arrivals(&third), [1]);
    assert_eq!(third.older, None);

    let newer = third.newer.ok_or("a newer page")?;
    let back = store
        .inbox_page(ACCOUNT, page_of_three(PagePosition::NewerThan(newer))?)
        .await?;
    assert_eq!(arrivals(&back), [4, 3, 2]);
    assert_eq!(back.total, 7);
    Ok(())
}

#[tokio::test]
async fn new_mail_does_not_shift_an_older_page() -> TestResult {
    let directory = DisposableDirectory::new("keyset-stable")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let messages: Vec<NewMessage> = (1..=6)
        .map(|arrival| message(arrival * 10, &[inbox]))
        .collect();
    store.add_messages(&messages).await?;
    let first = store.inbox_page(ACCOUNT, PageRequest::newest(3)?).await?;
    let older = first.older.ok_or("a second page")?;

    // Mail arrives while the first page is showing.
    store.add_messages(&[message(100, &[inbox])]).await?;

    let second_page = PageRequest::new(PagePosition::OlderThan(older), 3)?;
    let second = store.inbox_page(ACCOUNT, second_page).await?;
    assert_eq!(
        arrivals(&second),
        [30, 20, 10],
        "no message repeats or goes missing"
    );
    Ok(())
}

#[tokio::test]
async fn going_back_past_the_start_shows_the_full_newest_page() -> TestResult {
    let directory = DisposableDirectory::new("keyset-start")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let messages: Vec<NewMessage> = (1..=5).map(|arrival| message(arrival, &[inbox])).collect();
    let ids = store.add_messages(&messages).await?;
    let after_fourth = PageCursor {
        received_at: 4,
        account_id: ACCOUNT,
        message_id: ids[3],
    };
    let second_page = PageRequest::new(PagePosition::OlderThan(after_fourth), 3)?;
    let second = store.inbox_page(ACCOUNT, second_page).await?;
    assert_eq!(arrivals(&second), [3, 2, 1]);

    // Only two messages are newer than that page, but going back still shows a
    // full page.
    let newer = second.newer.ok_or("a newer page")?;
    let previous_page = PageRequest::new(PagePosition::NewerThan(newer), 3)?;
    let back = store.inbox_page(ACCOUNT, previous_page).await?;
    assert_eq!(arrivals(&back), [5, 4, 3]);
    assert_eq!(back.newer, None);
    Ok(())
}

#[tokio::test]
async fn recording_writes_the_change_and_its_deltas_together() -> TestResult {
    let directory = DisposableDirectory::new("record")?;
    let (store, [inbox, trash, projects]) = labelled_store(&directory.0).await?;
    let ids = store
        .add_messages(&[message(1, &[inbox, projects])])
        .await?;

    let before = store
        .record(
            ids[0],
            &Change::Move(Folder::Trash),
            MembershipModel::Labels,
        )
        .await?;
    let repeated = store
        .record(
            ids[0],
            &Change::Move(Folder::Trash),
            MembershipModel::Labels,
        )
        .await?;

    assert!(before.is_some(), "the move records an operation");
    assert!(repeated.is_none(), "a repeated move records nothing");
    let trashed = store.message(ids[0]).await?.ok_or("message")?;
    assert_eq!(trashed.mailboxes, [trash, projects]);
    assert_eq!(trashed.state.folder, Folder::Trash);

    let deltas = store.pending_deltas().await?;
    let summary: Vec<(&str, Option<i64>)> = deltas
        .iter()
        .map(|delta| (delta.kind.as_str(), delta.mailbox_id))
        .collect();
    assert_eq!(
        summary,
        [
            ("remove_mailbox", Some(i64::from(inbox.0))),
            ("add_mailbox", Some(i64::from(trash.0))),
        ]
    );
    assert_eq!(store.pending_operation_count().await?, 1);
    Ok(())
}

#[tokio::test]
async fn restoring_unknown_mailboxes_records_nothing() -> TestResult {
    let directory = DisposableDirectory::new("restore-unknown")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let ids = store.add_messages(&[message(1, &[inbox])]).await?;

    let result = store
        .record(
            ids[0],
            &Change::RestoreMailboxes(vec![MailboxId(42)]),
            MembershipModel::Labels,
        )
        .await;

    assert!(matches!(result, Err(Error::MailboxNotFound)));
    assert_eq!(store.pending_operation_count().await?, 0);
    Ok(())
}

#[tokio::test]
async fn unknown_messages_record_nothing() -> TestResult {
    let directory = DisposableDirectory::new("unknown")?;
    let (store, _) = labelled_store(&directory.0).await?;
    let result = store
        .record(
            MessageId(7),
            &Change::SetUnread(false),
            MembershipModel::Labels,
        )
        .await;
    assert!(matches!(result, Err(Error::MessageNotFound)));
    assert!(store.message(MessageId(7)).await?.is_none());
    assert_eq!(store.pending_operation_count().await?, 0);
    Ok(())
}

#[tokio::test]
async fn a_closed_store_refuses_writes() -> TestResult {
    let directory = DisposableDirectory::new("closed")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let ids = store.add_messages(&[message(1, &[inbox])]).await?;
    store.close().await;
    let result = store
        .record(ids[0], &Change::SetUnread(false), MembershipModel::Labels)
        .await;
    assert!(matches!(result, Err(Error::SourceUnavailable)));
    Ok(())
}

#[tokio::test]
async fn mail_from_the_single_folder_schema_carries_over() -> TestResult {
    let directory = DisposableDirectory::new("legacy")?;
    let legacy_path = directory.0.join(DATABASE_FILE);
    {
        // A database as the first schema left it: folders, read state and two
        // pending changes.
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&legacy_path)
            .create_if_missing(true);
        let mut connection = SqliteConnection::connect_with(&options).await?;
        let first_schema_only = Some(1);
        MIGRATOR
            .run_direct(first_schema_only, &mut connection, false)
            .await?;
        sqlx::query(
            "INSERT INTO messages (message_id, sender, subject, body, folder, unread) VALUES
                 (1, 'Ana', 'Kept in the inbox', 'Body', 'inbox', 1),
                 (2, 'Ben', 'Archived', 'Body', 'archive', 0);
             INSERT INTO pending_changes (message_id, folder, unread) VALUES (2, 'archive', NULL);",
        )
        .execute(&mut connection)
        .await?;
        connection.close().await?;
    }

    let store = AccountStore::open(&directory.0).await?;

    let roles: Vec<Option<Role>> = store.mailboxes().await?.iter().map(|m| m.role).collect();
    assert_eq!(
        roles,
        [Some(Role::Inbox), Some(Role::Archive), Some(Role::Trash)]
    );
    let inbox = store.inbox_page(ACCOUNT, first_page()?).await?;
    assert_eq!(inbox.total, 1);
    assert_eq!(inbox.messages[0].subject, "Kept in the inbox");
    assert!(inbox.messages[0].state.unread);
    let archived = store
        .message(MessageId(2))
        .await?
        .ok_or("archived message")?;
    assert_eq!(archived.state.folder, Folder::Archive);
    assert_eq!(store.pending_operation_count().await?, 1);
    Ok(())
}

#[tokio::test]
async fn an_empty_account_gets_no_invented_mailboxes() -> TestResult {
    let directory = DisposableDirectory::new("empty")?;
    let store = AccountStore::open(&directory.0).await?;
    assert!(store.mailboxes().await?.is_empty());
    assert_eq!(store.inbox_page(ACCOUNT, first_page()?).await?.total, 0);
    Ok(())
}

#[tokio::test]
async fn staged_sync_databases_keep_their_checkpoints_when_upgraded() -> TestResult {
    let directory = DisposableDirectory::new("staged-sync-upgrade")?;
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(directory.0.join(DATABASE_FILE))
        .create_if_missing(true);
    let mut connection = SqliteConnection::connect_with(&options).await?;
    MIGRATOR.run_direct(Some(4), &mut connection, false).await?;

    // This is the checksum already stored by development builds that shipped
    // the staged sync schema. Changing migration 4 prevents those DBs opening.
    let checksum: String =
        sqlx::query_scalar("SELECT lower(hex(checksum)) FROM _sqlx_migrations WHERE version = 4")
            .fetch_one(&mut connection)
            .await?;
    assert_eq!(
        checksum,
        "b0fdd67e9e1b2f4f7c2a8a91bf57f90f575ca627904be258829ade2d567008d24632f9790ef3508f821b6263984b4e0f"
    );
    sqlx::query("INSERT INTO sync_scopes (scope, cursor) VALUES ('mail', 'checkpoint')")
        .execute(&mut connection)
        .await?;
    connection.close().await?;

    let store = AccountStore::open(&directory.0).await?;
    let cursor: String = sqlx::query_scalar("SELECT cursor FROM sync_scopes WHERE scope = 'mail'")
        .fetch_one(&store.readers)
        .await?;
    assert_eq!(cursor, "checkpoint");

    sqlx::query("SELECT remote_missing FROM message_locations LIMIT 0")
        .execute(&store.readers)
        .await?;
    Ok(())
}

#[tokio::test]
async fn a_queued_folder_move_replaces_the_remote_folder_and_undo_reveals_it() -> TestResult {
    let directory = DisposableDirectory::new("outbox-folder-rebase")?;
    let (store, [inbox, trash, projects]) = labelled_store(&directory.0).await?;
    let message = store
        .add_messages(&[located(1, &[inbox], "fixture")])
        .await?[0];
    let model = MembershipModel::Folders;
    let operation = store
        .record(message, &Change::Move(Folder::Trash), model)
        .await?
        .ok_or("move receipt")?;

    store
        .apply_remote_state(
            "account",
            "fixture",
            &BTreeSet::from([projects]),
            false,
            model,
        )
        .await?;
    let moved = store.message(message).await?.ok_or("moved message")?;
    assert_eq!(moved.mailboxes, [trash]);

    store.undo_operation(message, operation, model).await?;
    let restored = store.message(message).await?.ok_or("restored message")?;
    assert_eq!(restored.mailboxes, [projects]);
    assert!(!restored.state.unread);
    Ok(())
}

#[tokio::test]
async fn existing_queued_changes_can_be_undone_after_the_outbox_migration() -> TestResult {
    let directory = DisposableDirectory::new("outbox-upgrade")?;
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(directory.0.join(DATABASE_FILE))
        .create_if_missing(true);
    let mut connection = SqliteConnection::connect_with(&options).await?;
    MIGRATOR.run_direct(Some(5), &mut connection, false).await?;
    sqlx::query(
        "INSERT INTO mailboxes (mailbox_id, name, role) VALUES (1, 'Inbox', 'inbox'), (2, 'Trash', 'trash');
         INSERT INTO threads (thread_id) VALUES (1);
         INSERT INTO messages (message_id, thread_id, received_at, sender, subject, body, unread)
             VALUES (1, 1, 100, 'Test', 'Synthetic message', '', 0);
         INSERT INTO message_mailboxes VALUES (1, 2);
         INSERT INTO pending_operations (operation_id, message_id) VALUES (1, 1), (2, 1);
         INSERT INTO pending_deltas (operation_id, kind, mailbox_id, unread)
             VALUES (1, 'remove_mailbox', 1, NULL), (1, 'add_mailbox', 2, NULL), (2, 'set_unread', NULL, 0);",
    )
    .execute(&mut connection)
    .await?;
    connection.close().await?;

    let store = AccountStore::open(&directory.0).await?;
    let id = MessageId(1);
    let entries = store.outbox(None).await?.entries;
    assert_eq!(entries.len(), 2);
    assert!(
        entries
            .iter()
            .all(|entry| entry.state == crate::OperationState::Queued)
    );
    store
        .undo_operation(id, entries[1].id, MembershipModel::Labels)
        .await?;
    let restored = store.message(id).await?.ok_or("saved message")?;
    assert_eq!(restored.mailboxes, [MailboxId(1)]);
    assert!(
        !restored.state.unread,
        "the later read receipt remains queued"
    );
    store
        .undo_operation(id, entries[0].id, MembershipModel::Labels)
        .await?;
    assert!(
        store
            .message(id)
            .await?
            .ok_or("saved message")?
            .state
            .unread
    );
    assert_eq!(store.pending_operation_count().await?, 0);
    Ok(())
}

async fn thread_count(store: &AccountStore) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM threads")
        .fetch_one(&store.readers)
        .await
}

#[tokio::test]
async fn deleting_a_message_removes_its_thread_unless_another_message_shares_it() -> TestResult {
    let directory = DisposableDirectory::new("orphan-threads")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let shared = |reference: &str, arrival| NewMessage {
        provider_thread: Some("shared-thread".into()),
        ..located(arrival, &[inbox], reference)
    };
    store
        .add_messages(&[
            shared("a", 1),
            shared("b", 2),
            located(3, &[inbox], "alone"),
        ])
        .await?;
    assert_eq!(thread_count(&store).await?, 2);

    store.remove_location("account", "a").await?;
    assert_eq!(
        thread_count(&store).await?,
        2,
        "b still uses the shared thread"
    );

    store.remove_location("account", "b").await?;
    assert_eq!(thread_count(&store).await?, 1, "the shared thread is gone");

    store.remove_location("account", "alone").await?;
    assert_eq!(thread_count(&store).await?, 0);
    Ok(())
}

/// Limits the database to its current size, as a full disk would, or lifts the
/// limit. SQLite then fails any write that needs a new page.
async fn limit_database_size(
    store: &AccountStore,
    limit_to_current_size: bool,
) -> Result<(), StoreError> {
    let mut guard = store.writer.lock().await;
    let writer = super::open_writer(&mut guard)?;
    if limit_to_current_size {
        // Free pages (a migration's table rebuild leaves some) would still take writes, and
        // the limit cannot go below the file's size, so they are returned first.
        sqlx::query("VACUUM").execute(&mut *writer).await?;
    }
    let pages: i64 = sqlx::query_scalar("PRAGMA page_count")
        .fetch_one(&mut *writer)
        .await?;
    let limit = if limit_to_current_size {
        pages
    } else {
        1_073_741_823
    };
    // PRAGMA does not take bound parameters. `limit` is an integer computed above.
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "PRAGMA max_page_count = {limit}"
    )))
    .execute(&mut *writer)
    .await?;
    Ok(())
}

/// The newest matches of the FTS5 `expression` in the account's index.
async fn search(
    store: &AccountStore,
    expression: &str,
) -> Result<Vec<super::ConversationRecord>, super::StoreError> {
    let newest = crate::conversations::older_than(crate::AccountId(1), None);
    store
        .matching_conversations(Some(expression), &Default::default(), 10, false, newest)
        .await
}

#[tokio::test]
async fn a_full_disk_refuses_the_write_whole_and_everything_stored_stays_intact() -> TestResult {
    let directory = DisposableDirectory::new("disk-full")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    store
        .add_messages(&[message(1, &[inbox]), message(2, &[inbox])])
        .await?;
    limit_database_size(&store, true).await?;

    // A message that cannot fit: neither the row nor its search entry, thread or
    // mailbox membership may be half-saved.
    let large = NewMessage {
        body: "needle ".repeat(300_000),
        ..located(3, &[inbox], "too-big")
    };
    let refused = store.add_messages(&[large]).await;

    assert!(
        matches!(refused, Err(Error::SourceUnavailable)),
        "a write that cannot be saved is reported, never acknowledged"
    );
    let page = store.inbox_page(ACCOUNT, first_page()?).await?;
    assert_eq!(page.total, 2, "nothing was partly stored");
    assert_eq!(thread_count(&store).await?, 2);
    let hits = search(&store, "\"needle\"*").await?;
    assert!(hits.is_empty(), "no search entry without its message");

    // Space comes back: the same write now succeeds, and the file is sound.
    limit_database_size(&store, false).await?;
    let retried = NewMessage {
        body: "needle ".repeat(300_000),
        ..located(3, &[inbox], "too-big")
    };
    store.add_messages(&[retried]).await?;
    assert_eq!(store.inbox_page(ACCOUNT, first_page()?).await?.total, 3);
    assert_eq!(search(&store, "\"needle\"*").await?.len(), 1);
    // Raises an error if the index disagrees with the messages it covers.
    let mut guard = store.writer.lock().await;
    let writer = super::open_writer(&mut guard)?;
    sqlx::query("INSERT INTO mail_search (mail_search, rank) VALUES ('integrity-check', 1)")
        .execute(writer)
        .await?;
    Ok(())
}

#[tokio::test]
async fn a_full_disk_refuses_a_download_with_its_raw_copy_and_attachments_whole() -> TestResult {
    use crate::mime::AttachmentInfo;
    use crate::raw_mime::RawCopy;

    let directory = DisposableDirectory::new("disk-full-raw")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    store.add_messages(&[message(1, &[inbox])]).await?;
    limit_database_size(&store, true).await?;
    // Bytes that do not compress, so the stored copy is as large as the message.
    let noise: Vec<u8> = (0..600_000_u32)
        .map(|n| u8::try_from(n.wrapping_mul(2_654_435_761) >> 24).unwrap_or(0))
        .collect();
    let raw = RawCopy::of(&noise);
    let attachments = [AttachmentInfo {
        part: 1,
        file_name: "scan.pdf".into(),
        content_type: "application/pdf".into(),
        size: 590_000,
        content_id: None,
        inline: false,
    }];
    let download = super::Download {
        raw: &raw,
        attachments: &attachments,
        invite: None,
    };

    let refused = store
        .add_downloaded(&located(2, &[inbox], "big"), &download)
        .await;

    assert!(matches!(refused, Err(Error::SourceUnavailable)));
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM messages),
                (SELECT COUNT(*) FROM message_raw),
                (SELECT COUNT(*) FROM message_attachments)",
    )
    .fetch_one(&store.readers)
    .await?;
    assert_eq!(
        counts,
        (1, 0, 0),
        "no message, raw copy or attachment row is half stored"
    );

    limit_database_size(&store, false).await?;
    store
        .add_downloaded(&located(2, &[inbox], "big"), &download)
        .await?;
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM messages),
                (SELECT COUNT(*) FROM message_raw),
                (SELECT COUNT(*) FROM message_attachments)",
    )
    .fetch_one(&store.readers)
    .await?;
    assert_eq!(
        counts,
        (2, 1, 1),
        "the same write succeeds once space returns"
    );
    Ok(())
}

#[tokio::test]
async fn a_body_downloaded_later_becomes_searchable_and_the_old_text_is_forgotten() -> TestResult {
    let directory = DisposableDirectory::new("search-update")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let header_only = NewMessage {
        subject: "Contract".into(),
        body: String::new(),
        ..located(1, &[inbox], "m1")
    };
    store
        .add_header(&header_only, Some("Provider preview"))
        .await?;
    assert_eq!(
        search(&store, "\"contract\"*").await?.len(),
        1,
        "the subject is indexed"
    );
    assert!(
        search(&store, "\"warranty\"*").await?.is_empty(),
        "no body yet"
    );

    let (snippet, body): (String, String) =
        sqlx::query_as("SELECT snippet, body FROM messages WHERE subject = 'Contract'")
            .fetch_one(&store.readers)
            .await?;
    assert_eq!(snippet, "Provider preview");
    assert!(body.is_empty(), "a provider preview is not body content");
    let downloaded = crate::mime::ParsedMessage {
        sender: crate::mime::Address {
            name: Some("Ana".into()),
            address: "ana@example.test".into(),
        },
        subject: "Contract renewal".into(),
        body: "The warranty clause changed.".into(),
        sent_at: None,
        message_id: None,
        reply_to: Vec::new(),
        recipients: Vec::new(),
        to: Vec::new(),
        cc: Vec::new(),
        bcc: Vec::new(),
        references: Vec::new(),
        attachments: Vec::new(),
        unsubscribe: None,
        invite: None,
    };
    store
        .complete_body(
            "account",
            "m1",
            &downloaded,
            &crate::raw_mime::RawCopy::Partial,
        )
        .await?;

    assert_eq!(
        search(&store, "\"warranty\"*").await?.len(),
        1,
        "the body is indexed"
    );
    assert_eq!(
        search(&store, "\"renewal\"*").await?.len(),
        1,
        "the new subject is indexed"
    );
    Ok(())
}

/// Rows SQLite modified on this connection so far, counting the work triggers do.
async fn total_changes(connection: &mut SqliteConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT total_changes()")
        .fetch_one(connection)
        .await
}

#[tokio::test]
async fn read_state_changes_cost_no_index_maintenance_but_text_changes_do() -> TestResult {
    let directory = DisposableDirectory::new("search-untouched")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let ids = store.add_messages(&[message(1, &[inbox])]).await?;
    let id = i64::from(ids[0].0);
    let mut guard = store.writer.lock().await;
    let writer = super::open_writer(&mut guard)?;

    let fts_before: Vec<(i64, Vec<u8>)> =
        sqlx::query_as("SELECT id, block FROM mail_search_data ORDER BY id")
            .fetch_all(&mut *writer)
            .await?;

    let before = total_changes(writer).await?;
    sqlx::query("UPDATE messages SET unread = 0 WHERE message_id = ?")
        .bind(id)
        .execute(&mut *writer)
        .await?;
    let read_state_cost = total_changes(writer).await? - before;

    let fts_after_read: Vec<(i64, Vec<u8>)> =
        sqlx::query_as("SELECT id, block FROM mail_search_data ORDER BY id")
            .fetch_all(&mut *writer)
            .await?;

    let before = total_changes(writer).await?;
    sqlx::query("UPDATE messages SET subject = 'Changed subject' WHERE message_id = ?")
        .bind(id)
        .execute(&mut *writer)
        .await?;
    let text_cost = total_changes(writer).await? - before;

    let fts_after_text: Vec<(i64, Vec<u8>)> =
        sqlx::query_as("SELECT id, block FROM mail_search_data ORDER BY id")
            .fetch_all(&mut *writer)
            .await?;

    assert_eq!(
        read_state_cost, 2,
        "marking read changes only the message row and its single mailbox_conversations row"
    );
    assert_eq!(
        fts_before, fts_after_read,
        "marking read must not touch the full-text search index"
    );
    assert!(
        text_cost > 1 && fts_after_text != fts_after_read,
        "changing the subject must reindex it (positive control), cost {text_cost}"
    );
    Ok(())
}

/// Checks one page: its rows, the whole list's total, and a cursor at each edge that
/// has a neighbor.
fn assert_message_page(
    page: &Page,
    expected: &[MessageId],
    total: usize,
    (has_newer, has_older): (bool, bool),
) -> TestResult {
    let rows: Vec<MessageId> = page.messages.iter().map(|message| message.id).collect();
    assert_eq!(rows, expected);
    assert_eq!(usize::try_from(page.total)?, total);
    let newer = page.newer.map(|cursor| cursor.message_id);
    let older = page.older.map(|cursor| cursor.message_id);
    assert_eq!(newer, expected.first().copied().filter(|_| has_newer));
    assert_eq!(older, expected.last().copied().filter(|_| has_older));
    Ok(())
}

/// Reads every Inbox page towards the oldest message, then back to the newest.
/// `expected` holds the whole Inbox, newest first.
async fn assert_inbox_walks_both_ways(
    store: &AccountStore,
    page_size: u32,
    expected: &[MessageId],
) -> TestResult {
    let pages: Vec<&[MessageId]> = expected.chunks(usize::try_from(page_size)?).collect();
    let last = pages.len() - 1;

    let mut page = store
        .inbox_page(ACCOUNT, PageRequest::newest(page_size)?)
        .await?;
    assert_message_page(&page, pages[0], expected.len(), (false, last > 0))?;
    for (index, rows) in pages.iter().enumerate().skip(1) {
        let position = PagePosition::OlderThan(page.older.ok_or("an older page")?);
        page = store
            .inbox_page(ACCOUNT, PageRequest::new(position, page_size)?)
            .await?;
        assert_message_page(&page, rows, expected.len(), (true, index < last))?;
    }
    for (index, rows) in pages.iter().enumerate().rev().skip(1) {
        let position = PagePosition::NewerThan(page.newer.ok_or("a newer page")?);
        page = store
            .inbox_page(ACCOUNT, PageRequest::new(position, page_size)?)
            .await?;
        assert_message_page(&page, rows, expected.len(), (index > 0, true))?;
    }
    Ok(())
}

/// Stores `count` Inbox messages, up to seven arriving at once and each followed by one
/// in Trash. Returns the Inbox messages, newest first.
async fn fill_inbox_with_ties(
    store: &AccountStore,
    [inbox, trash, _]: [MailboxId; 3],
    count: i64,
) -> Result<Vec<MessageId>, Error> {
    let messages: Vec<NewMessage> = (1..=count)
        .flat_map(|index| [message(index / 7, &[inbox]), message(index / 7, &[trash])])
        .collect();
    let ids = store.add_messages(&messages).await?;
    Ok(ids.into_iter().step_by(2).rev().collect())
}

#[tokio::test]
async fn a_small_inbox_walks_both_ways_without_gaps_or_repeats() -> TestResult {
    let directory = DisposableDirectory::new("inbox-walk-small")?;
    let (store, mailboxes) = labelled_store(&directory.0).await?;
    let expected = fill_inbox_with_ties(&store, mailboxes, 12).await?;

    assert_inbox_walks_both_ways(&store, 4, &expected).await?;
    assert_inbox_walks_both_ways(&store, 5, &expected).await
}

#[tokio::test]
async fn a_large_inbox_walks_both_ways_without_gaps_or_repeats() -> TestResult {
    let directory = DisposableDirectory::new("inbox-walk-large")?;
    let (store, mailboxes) = labelled_store(&directory.0).await?;
    // Past SMALL_MAILBOX, so pages walk arrival order instead of membership.
    let expected = fill_inbox_with_ties(&store, mailboxes, 2_500).await?;

    assert_inbox_walks_both_ways(&store, 100, &expected).await?;
    assert_inbox_walks_both_ways(&store, 99, &expected).await
}

#[tokio::test]
async fn a_push_that_finishes_after_the_draft_is_gone_leaves_its_copy_to_be_deleted() -> TestResult
{
    use super::{DraftThreading, StoredDraft};
    let directory = DisposableDirectory::new("orphan-draft")?;
    let store = AccountStore::open(&directory.0).await?;
    let draft = StoredDraft {
        to: String::new(),
        cc: String::new(),
        bcc: String::new(),
        subject: "Plans".into(),
        body: "x".into(),
        body_html_v1: None,
        reply_to_message: None,
    };
    let id = store
        .create_draft("m@example.test", &draft, &DraftThreading::default(), 1)
        .await?;

    // The push is in flight when the person discards the draft.
    assert!(store.discard_draft(id).await?);
    store
        .record_draft_push(id, 1, "provider-copy", "r1")
        .await?;

    assert_eq!(
        store.pending_draft_deletions().await?,
        ["provider-copy".to_owned()]
    );
    assert!(store.draft_record(id).await?.is_none());
    Ok(())
}

/// `count` messages arriving at times 1..=count; every `step`th one is unread.
fn mailbox_with_some_unread(inbox: MailboxId, count: i64, step: i64) -> Vec<NewMessage> {
    (1..=count)
        .map(|arrival| NewMessage {
            unread: arrival % step == 0,
            ..message(arrival, &[inbox])
        })
        .collect()
}

async fn assert_unread_pages_are_filtered_and_counted(
    store: &AccountStore,
    expected: &[i64],
    unread_total: usize,
) -> TestResult {
    let page_of_two = |position| PageRequest::new(position, 2).map(|page| page.unread_only(true));

    let first = store
        .inbox_page(ACCOUNT, page_of_two(PagePosition::Newest)?)
        .await?;
    assert_eq!(arrivals(&first), expected[..2]);
    assert_eq!(usize::try_from(first.total)?, unread_total, "unread total");
    assert_eq!(first.newer, None);
    let older = first.older.ok_or("a second unread page")?;
    let second = store
        .inbox_page(ACCOUNT, page_of_two(PagePosition::OlderThan(older))?)
        .await?;
    assert_eq!(arrivals(&second), expected[2..4]);
    let newer = second.newer.ok_or("a way back to the first page")?;
    let back = store
        .inbox_page(ACCOUNT, page_of_two(PagePosition::NewerThan(newer))?)
        .await?;
    assert_eq!(arrivals(&back), expected[..2]);
    assert!(
        first
            .messages
            .iter()
            .chain(&second.messages)
            .all(|message| message.state.unread)
    );
    Ok(())
}

#[tokio::test]
async fn an_unread_page_holds_and_counts_only_unread_messages_in_a_small_mailbox() -> TestResult {
    let directory = DisposableDirectory::new("unread-small")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    store
        .add_messages(&mailbox_with_some_unread(inbox, 30, 3))
        .await?;

    // 10 unread messages: 30, 27, ... 3.
    assert_unread_pages_are_filtered_and_counted(&store, &[30, 27, 24, 21], 10).await?;

    let everything = store.inbox_page(ACCOUNT, first_page()?).await?;
    assert_eq!(everything.total, 30, "the unfiltered list is unchanged");
    Ok(())
}

#[tokio::test]
async fn an_unread_page_holds_and_counts_only_unread_messages_in_a_large_mailbox() -> TestResult {
    let directory = DisposableDirectory::new("unread-large")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    // Past SMALL_MAILBOX, so pages walk arrival order instead of membership.
    store
        .add_messages(&mailbox_with_some_unread(inbox, 2_100, 50))
        .await?;

    assert_unread_pages_are_filtered_and_counted(&store, &[2_100, 2_050, 2_000, 1_950], 42).await?;
    Ok(())
}

/// How many conversations the list of `mailbox` says it holds.
async fn list_total(
    store: &AccountStore,
    mailbox: MailboxId,
    unread_only: bool,
) -> Result<u32, Box<dyn std::error::Error>> {
    use super::{ConversationWalk, ListedMailbox};
    let newest = ConversationWalk::OlderThan {
        received_at: i64::MAX,
        message_id: i64::MAX,
    };
    let slice = store
        .conversations(&ListedMailbox::Specific(mailbox), newest, unread_only, 1)
        .await?
        .ok_or("mailbox")?;
    Ok(slice.total)
}

#[tokio::test]
async fn provider_only_count_refresh_and_fallback_notify_mail_observers() -> TestResult {
    use std::sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    };
    let directory = DisposableDirectory::new("provider-count-notification")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let changes = Arc::new(AtomicU32::new(0));
    let observed = Arc::clone(&changes);
    store.set_change_notifier(Arc::new(move || {
        observed.fetch_add(1, Ordering::Relaxed);
    }));
    store.clear_provider_counts();
    assert_eq!(changes.load(Ordering::Relaxed), 0);
    store.set_provider_counts(
        inbox,
        crate::provider::RemoteMailboxCounts {
            messages: 100,
            messages_unread: 30,
            conversations: Some(40),
            conversations_unread: Some(20),
        },
    );
    assert_eq!(changes.load(Ordering::Relaxed), 1);
    assert_eq!(list_total(&store, inbox, false).await?, 40);
    store.clear_provider_counts();
    assert_eq!(changes.load(Ordering::Relaxed), 2);
    assert_eq!(list_total(&store, inbox, false).await?, 0);
    Ok(())
}

#[tokio::test]
async fn a_failed_thread_edit_leaves_no_receipts_or_projection() -> TestResult {
    let directory = DisposableDirectory::new("atomic-thread-edit")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let mut first = located(1, &[inbox], "first");
    first.provider_thread = Some("shared-thread".into());
    let mut second = located(2, &[inbox], "second");
    second.provider_thread = first.provider_thread.clone();
    let messages = store.add_messages(&[first, second]).await?;
    let thread = store
        .message(messages[0])
        .await?
        .expect("first message")
        .thread_id;
    {
        let mut writer = store.writer.lock().await;
        sqlx::query("UPDATE message_locations SET remote_missing = 1 WHERE reference = 'second'")
            .execute(super::open_writer(&mut writer)?)
            .await?;
    }
    let receipt = store
        .record_thread(thread, &Change::SetUnread(false), MembershipModel::Labels)
        .await;
    assert_eq!(receipt, Err(Error::OperationUnavailable));
    assert_eq!(store.pending_operation_count().await?, 0);
    assert!(store.pending_deltas().await?.is_empty());
    assert!(
        store
            .thread_messages(thread)
            .await?
            .iter()
            .all(|message| message.state.unread)
    );
    Ok(())
}

#[tokio::test]
async fn unstarring_removes_color_membership_locally_and_from_the_provider_batch() -> TestResult {
    use crate::{MailboxKind, StarColor, provider::RemoteDelta};
    let directory = DisposableDirectory::new("unstar-color")?;
    let (store, [inbox, _, projects]) = labelled_store(&directory.0).await?;
    let ids = store
        .add_mailboxes(&[
            mailbox("Starred", Some(Role::Starred), "STARRED"),
            NewMailbox {
                kind: MailboxKind::Star(StarColor::Red),
                ..mailbox("Red", None, "RED_STAR")
            },
        ])
        .await?;
    let (starred, red) = (ids[0], ids[1]);
    for (reference, membership) in [
        ("abc", vec![inbox, projects, starred, red]),
        ("def", vec![inbox, projects, red]),
    ] {
        let id = store
            .add_messages(&[located(1, &membership, reference)])
            .await?[0];
        assert!(store.message(id).await?.ok_or("message")?.state.starred);
        store
            .record(id, &Change::SetStarred(false), MembershipModel::Labels)
            .await?;
        let after = store.message(id).await?.ok_or("message")?;
        assert!(!after.state.starred);
        assert_eq!(after.mailboxes, [inbox, projects]);
        let batch = store
            .prepare_push(MembershipModel::Labels)
            .await?
            .ok_or("batch")?;
        let remote = batch.remote.as_ref().ok_or("remote batch")?;
        assert!(
            remote
                .deltas
                .contains(&RemoteDelta::RemoveMailbox("RED_STAR".into()))
        );
        if membership.contains(&starred) {
            assert!(
                remote
                    .deltas
                    .contains(&RemoteDelta::RemoveMailbox("STARRED".into()))
            );
        }
        store
            .finish_push(
                batch,
                crate::provider::ApplyResult::Applied,
                MembershipModel::Labels,
            )
            .await?;
    }
    Ok(())
}

#[tokio::test]
async fn unknown_stored_kinds_still_list_as_labels_with_descendants() -> TestResult {
    use super::{ConversationWalk, ListedMailbox};
    let directory = DisposableDirectory::new("unknown-folder-kind")?;
    let (store, [inbox, _, projects]) = labelled_store(&directory.0).await?;
    let child = store
        .add_mailboxes(&[mailbox("Projects/Acme", None, "Label_2")])
        .await?[0];
    store.add_messages(&[message(1, &[inbox, child])]).await?;
    {
        let mut writer = store.writer.lock().await;
        sqlx::query("UPDATE mailboxes SET kind = 'future-kind' WHERE mailbox_id IN (?, ?)")
            .bind(i64::from(projects.0))
            .bind(i64::from(child.0))
            .execute(super::open_writer(&mut writer)?)
            .await?;
    }
    for listed in [
        ListedMailbox::Specific(projects),
        ListedMailbox::Folder("Projects".into()),
    ] {
        let page = store
            .conversations(
                &listed,
                ConversationWalk::OlderThan {
                    received_at: i64::MAX,
                    message_id: i64::MAX,
                },
                false,
                20,
            )
            .await?
            .ok_or("folder")?;
        assert_eq!(page.total, 1);
        assert_eq!(page.records.len(), 1);
    }
    Ok(())
}

#[tokio::test]
async fn upgraded_unclassified_targets_are_refused_until_mailbox_sync() -> TestResult {
    let directory = DisposableDirectory::new("unclassified-labels")?;
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(directory.0.join(DATABASE_FILE))
        .create_if_missing(true);
    let mut legacy = SqliteConnection::connect_with(&options).await?;
    MIGRATOR.run_direct(Some(19), &mut legacy, false).await?;
    // Both are NULL-kind in an older database; only the adapter can classify them.
    sqlx::query("INSERT INTO mailboxes (name, provider_ref) VALUES ('Social', 'CATEGORY_SOCIAL'), ('Clients', 'Label_1')")
        .execute(&mut legacy).await?;
    legacy.close().await?;
    let store = AccountStore::open(&directory.0).await?;
    let mailboxes = store.mailboxes().await?;
    let social = mailboxes
        .iter()
        .find(|mailbox| mailbox.name == "Social")
        .ok_or("category")?
        .id;
    let clients = mailboxes
        .iter()
        .find(|mailbox| mailbox.name == "Clients")
        .ok_or("label")?
        .id;
    let message = store.add_messages(&[message(1, &[social])]).await?[0];
    for target in [social, clients] {
        for change in [Change::AddLabel(target), Change::MoveToMailbox(target)] {
            assert!(matches!(
                store
                    .record(message, &change, MembershipModel::Labels)
                    .await,
                Err(Error::OrganizeUnavailable)
            ));
        }
    }
    store
        .add_mailboxes(&[
            NewMailbox {
                kind: crate::MailboxKind::Category(crate::Category::Social),
                ..mailbox("Social", None, "CATEGORY_SOCIAL")
            },
            mailbox("Clients", None, "Label_1"),
        ])
        .await?;
    assert!(
        store
            .record(message, &Change::AddLabel(clients), MembershipModel::Labels)
            .await?
            .is_some()
    );
    assert!(matches!(
        store
            .record(message, &Change::AddLabel(social), MembershipModel::Labels)
            .await,
        Err(Error::OrganizeUnavailable)
    ));
    Ok(())
}

#[tokio::test]
async fn provider_counts_apply_only_to_lists_of_one_whole_mailbox() -> TestResult {
    let directory = DisposableDirectory::new("one-mailbox-provider-count")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let ids = store
        .add_mailboxes(&[
            mailbox("Starred", Some(Role::Starred), "STARRED"),
            NewMailbox {
                kind: crate::MailboxKind::Category(crate::Category::Promotions),
                ..mailbox("Promotions", None, "CATEGORY_PROMOTIONS")
            },
        ])
        .await?;
    let (star, promotions) = (ids[0], ids[1]);
    // The provider counts archived promotions too, and the category lists only the Inbox's.
    store
        .add_messages(&[
            located(100, &[inbox, star, promotions], "m1"),
            located(90, &[promotions], "m2"),
        ])
        .await?;
    for mailbox in [inbox, star, promotions] {
        store.set_provider_counts(
            mailbox,
            crate::provider::RemoteMailboxCounts {
                messages: 100,
                messages_unread: 30,
                conversations: Some(40),
                conversations_unread: Some(20),
            },
        );
    }
    assert_unread_figures(&store, &[(inbox, 20), (star, 20), (promotions, 1)]).await?;

    // Starred now lists colored stars as well, which the provider's own count leaves out.
    store
        .add_mailboxes(&[NewMailbox {
            kind: crate::MailboxKind::Star(crate::StarColor::Red),
            ..mailbox("Red", None, "RED_STAR")
        }])
        .await?;
    assert_unread_figures(&store, &[(inbox, 20), (star, 1), (promotions, 1)]).await?;
    Ok(())
}

/// Checks every unread badge, and that the unread list of its mailbox has the same total.
async fn assert_unread_figures(store: &AccountStore, expected: &[(MailboxId, u32)]) -> TestResult {
    let badges: Vec<_> = store
        .unread_conversations()
        .await?
        .into_iter()
        .map(|entry| (entry.mailbox, entry.conversations))
        .collect();
    assert_eq!(badges, expected);
    for &(mailbox, conversations) in expected {
        assert_eq!(
            list_total(store, mailbox, true).await?,
            conversations,
            "unread list of {mailbox:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn deleting_a_folder_preserves_the_destination_after_a_pending_push() -> TestResult {
    let directory = DisposableDirectory::new("delete-folder-pending")?;
    let (store, [_, _, projects]) = labelled_store(&directory.0).await?;
    let archive = store
        .add_mailboxes(&[mailbox("Archive", Some(Role::Archive), "ARCHIVE")])
        .await?[0];
    let id = store
        .add_messages(&[located(1, &[projects], "pending")])
        .await?[0];
    store
        .record(id, &Change::SetUnread(false), MembershipModel::Folders)
        .await?;
    let batch = store
        .prepare_push(MembershipModel::Folders)
        .await?
        .ok_or("batch")?;

    store.delete_folder(projects, Some(archive)).await?;
    store
        .finish_push(
            batch,
            crate::provider::ApplyResult::Applied,
            MembershipModel::Folders,
        )
        .await?;

    assert_eq!(
        store.message(id).await?.ok_or("message")?.mailboxes,
        [archive]
    );
    Ok(())
}

#[tokio::test]
async fn deleting_a_destination_during_an_in_flight_move_keeps_archive() -> TestResult {
    let directory = DisposableDirectory::new("delete-moving-destination")?;
    let (store, [inbox, _, projects]) = labelled_store(&directory.0).await?;
    let archive = store
        .add_mailboxes(&[mailbox("Archive", Some(Role::Archive), "ARCHIVE")])
        .await?[0];
    let id = store
        .add_messages(&[located(1, &[inbox], "moving")])
        .await?[0];
    store
        .record(
            id,
            &Change::MoveToMailbox(projects),
            MembershipModel::Folders,
        )
        .await?;
    let batch = store
        .prepare_push(MembershipModel::Folders)
        .await?
        .ok_or("batch")?;
    store.delete_folder(projects, Some(archive)).await?;
    store
        .finish_push(
            batch,
            crate::provider::ApplyResult::Applied,
            MembershipModel::Folders,
        )
        .await?;
    assert_eq!(
        store.message(id).await?.ok_or("message")?.mailboxes,
        [archive]
    );
    Ok(())
}

#[tokio::test]
async fn deleting_a_folder_replaces_its_old_server_location_atomically() -> TestResult {
    let directory = DisposableDirectory::new("delete-folder-relocation")?;
    let (store, [_, _, projects]) = labelled_store(&directory.0).await?;
    let archive = store
        .add_mailboxes(&[mailbox("Archive", Some(Role::Archive), "ARCHIVE")])
        .await?[0];
    let id = store
        .add_messages(&[located(1, &[projects], "old-copy")])
        .await?[0];
    let old: (String, String) =
        sqlx::query_as("SELECT scope, reference FROM message_locations WHERE message_id = ?")
            .bind(i64::from(id.0))
            .fetch_one(&store.readers)
            .await?;
    let moved = crate::provider::FolderRelocation {
        previous: RemoteLocation {
            scope: old.0,
            reference: old.1,
        },
        locations: vec![RemoteLocation {
            scope: "ARCHIVE".into(),
            reference: "new-copy".into(),
        }],
    };
    store
        .delete_folder_relocated(projects, Some(archive), &[moved])
        .await?;
    let locations: Vec<(String, String)> =
        sqlx::query_as("SELECT scope, reference FROM message_locations WHERE message_id = ?")
            .bind(i64::from(id.0))
            .fetch_all(&store.readers)
            .await?;
    assert_eq!(locations, [("ARCHIVE".into(), "new-copy".into())]);
    assert_eq!(
        store.message(id).await?.ok_or("message")?.mailboxes,
        [archive]
    );
    Ok(())
}

fn location(scope: &str, reference: &str) -> RemoteLocation {
    RemoteLocation {
        scope: scope.into(),
        reference: reference.into(),
    }
}

impl AccountStore {
    async fn locations_of(&self, message: MessageId) -> Result<Vec<RemoteLocation>, StoreError> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT scope, reference FROM message_locations
             WHERE message_id = ? ORDER BY scope, reference",
        )
        .bind(i64::from(message.0))
        .fetch_all(&self.readers)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(scope, reference)| RemoteLocation { scope, reference })
            .collect())
    }

    async fn add_location(&self, message: MessageId, copy: &RemoteLocation) -> TestResult {
        let mut guard = self.writer.lock().await;
        sqlx::query(
            "INSERT INTO message_locations (message_id, scope, reference) VALUES (?, ?, ?)",
        )
        .bind(i64::from(message.0))
        .bind(&copy.scope)
        .bind(&copy.reference)
        .execute(super::open_writer(&mut guard)?)
        .await?;
        Ok(())
    }

    async fn folder_relocation_count(&self) -> Result<i64, StoreError> {
        Ok(
            sqlx::query_scalar("SELECT COUNT(*) FROM folder_relocations")
                .fetch_one(&self.readers)
                .await?,
        )
    }

    async fn execute_raw(&self, statement: &'static str) -> TestResult {
        let mut guard = self.writer.lock().await;
        sqlx::query(statement)
            .execute(super::open_writer(&mut guard)?)
            .await?;
        Ok(())
    }
}

#[tokio::test]
async fn deleting_a_folder_relocates_every_copy_of_one_message() -> TestResult {
    let directory = DisposableDirectory::new("delete-folder-copies")?;
    let (store, [_, _, projects]) = labelled_store(&directory.0).await?;
    let archive = store
        .add_mailboxes(&[mailbox("Archive", Some(Role::Archive), "ARCHIVE")])
        .await?[0];
    let id = store
        .add_messages(&[located(1, &[projects], "first-copy")])
        .await?[0];
    store
        .add_location(id, &location("account", "second-copy"))
        .await?;
    store
        .add_location(id, &location("ELSEWHERE", "kept-copy"))
        .await?;
    let relocations = [
        crate::provider::FolderRelocation {
            previous: location("account", "first-copy"),
            locations: vec![location("ARCHIVE", "first-archived")],
        },
        crate::provider::FolderRelocation {
            previous: location("account", "second-copy"),
            locations: vec![location("ARCHIVE", "second-archived")],
        },
    ];

    store
        .delete_folder_relocated(projects, Some(archive), &relocations)
        .await?;

    assert_eq!(
        store.locations_of(id).await?,
        [
            location("ARCHIVE", "first-archived"),
            location("ARCHIVE", "second-archived"),
            location("ELSEWHERE", "kept-copy"),
        ],
        "each moved copy is replaced and the copy outside the folder stays"
    );
    assert_eq!(store.folder_relocation_count().await?, 0);
    Ok(())
}

#[tokio::test]
async fn a_relocation_without_a_destination_is_refused_before_anything_changes() -> TestResult {
    let directory = DisposableDirectory::new("delete-folder-empty-relocation")?;
    let (store, [_, _, projects]) = labelled_store(&directory.0).await?;
    let archive = store
        .add_mailboxes(&[mailbox("Archive", Some(Role::Archive), "ARCHIVE")])
        .await?[0];
    let id = store
        .add_messages(&[located(1, &[projects], "old-copy")])
        .await?[0];
    let nowhere = crate::provider::FolderRelocation {
        previous: location("account", "old-copy"),
        locations: Vec::new(),
    };

    let result = store
        .delete_folder_relocated(projects, Some(archive), &[nowhere])
        .await;

    assert!(matches!(result, Err(StoreError::Corrupt)));
    assert_eq!(
        store.locations_of(id).await?,
        [location("account", "old-copy")]
    );
    assert_eq!(
        store.message(id).await?.ok_or("message")?.mailboxes,
        [projects]
    );
    assert_eq!(store.folder_relocation_count().await?, 0);
    Ok(())
}

#[tokio::test]
async fn retrying_a_failed_folder_removal_still_relocates_the_moved_copies() -> TestResult {
    let directory = DisposableDirectory::new("delete-folder-retry")?;
    let (store, [_, _, projects]) = labelled_store(&directory.0).await?;
    let archive = store
        .add_mailboxes(&[mailbox("Archive", Some(Role::Archive), "ARCHIVE")])
        .await?[0];
    let id = store
        .add_messages(&[located(1, &[projects], "old-copy")])
        .await?[0];
    let moved = crate::provider::FolderRelocation {
        previous: location("account", "old-copy"),
        locations: vec![location("ARCHIVE", "new-copy")],
    };
    // The provider has moved the mail and deleted the folder, but the local removal fails.
    store
        .execute_raw(
            "CREATE TRIGGER refuse_mailbox_removal BEFORE DELETE ON mailboxes
             BEGIN SELECT RAISE(ABORT, 'disk full'); END",
        )
        .await?;
    assert!(
        store
            .delete_folder_relocated(projects, Some(archive), &[moved])
            .await
            .is_err()
    );
    assert_eq!(
        store.locations_of(id).await?,
        [location("account", "old-copy")]
    );
    store
        .execute_raw("DROP TRIGGER refuse_mailbox_removal")
        .await?;

    // The provider reports a folder that is already gone without any moves.
    store
        .delete_folder_relocated(projects, Some(archive), &[])
        .await?;

    assert_eq!(
        store.locations_of(id).await?,
        [location("ARCHIVE", "new-copy")]
    );
    assert_eq!(
        store.message(id).await?.ok_or("message")?.mailboxes,
        [archive]
    );
    assert_eq!(store.folder_relocation_count().await?, 0);
    Ok(())
}

#[tokio::test]
async fn a_push_answered_after_its_destination_was_deleted_keeps_the_archived_copy() -> TestResult {
    let directory = DisposableDirectory::new("delete-folder-during-push")?;
    let (store, [inbox, _, projects]) = labelled_store(&directory.0).await?;
    let archive = store
        .add_mailboxes(&[mailbox("Archive", Some(Role::Archive), "ARCHIVE")])
        .await?[0];
    let id = store
        .add_messages(&[located(1, &[inbox], "inbox-copy")])
        .await?[0];
    store
        .record(
            id,
            &Change::MoveToMailbox(projects),
            MembershipModel::Folders,
        )
        .await?;
    let batch = store
        .prepare_push(MembershipModel::Folders)
        .await?
        .ok_or("batch")?;
    // The provider moved the message into the folder, then the folder's deletion moved it on
    // to the Archive, all before the push's answer reached the store.
    let moved_copy = location("PROJECTS", "moved-copy");
    let archived_copy = location("ARCHIVE", "archived-copy");
    store
        .delete_folder_relocated(
            projects,
            Some(archive),
            &[crate::provider::FolderRelocation {
                previous: moved_copy.clone(),
                locations: vec![archived_copy.clone()],
            }],
        )
        .await?;
    assert_eq!(
        store.folder_relocation_count().await?,
        1,
        "kept for the push in flight"
    );

    store
        .finish_push(
            batch,
            crate::provider::ApplyResult::Relocated(vec![moved_copy]),
            MembershipModel::Folders,
        )
        .await?;

    assert_eq!(store.locations_of(id).await?, [archived_copy]);
    assert_eq!(
        store.message(id).await?.ok_or("message")?.mailboxes,
        [archive]
    );
    assert_eq!(store.folder_relocation_count().await?, 0);
    Ok(())
}

#[tokio::test]
async fn a_folder_created_before_an_in_flight_push_finishes_never_takes_the_deleted_folders_place()
-> TestResult {
    let directory = DisposableDirectory::new("delete-folder-reused-id")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let archive = store
        .add_mailboxes(&[mailbox("Archive", Some(Role::Archive), "ARCHIVE")])
        .await?[0];
    // The newest mailbox has the highest ID, the one SQLite would hand out again.
    let receipts = store.add_label("Receipts", "RECEIPTS").await?;
    let id = store
        .add_messages(&[located(1, &[inbox], "inbox-copy")])
        .await?[0];
    store
        .record(
            id,
            &Change::MoveToMailbox(receipts),
            MembershipModel::Folders,
        )
        .await?;
    let batch = store
        .prepare_push(MembershipModel::Folders)
        .await?
        .ok_or("batch")?;
    let moved_copy = location("RECEIPTS", "moved-copy");
    let archived_copy = location("ARCHIVE", "archived-copy");
    store
        .delete_folder_relocated(
            receipts,
            Some(archive),
            &[crate::provider::FolderRelocation {
                previous: moved_copy.clone(),
                locations: vec![archived_copy.clone()],
            }],
        )
        .await?;

    let created = store.add_label("Invoices", "INVOICES").await?;
    store
        .finish_push(
            batch,
            crate::provider::ApplyResult::Relocated(vec![moved_copy]),
            MembershipModel::Folders,
        )
        .await?;

    assert_ne!(created, receipts, "a deleted folder's ID is never reused");
    assert_eq!(store.locations_of(id).await?, [archived_copy]);
    assert_eq!(
        store.message(id).await?.ok_or("message")?.mailboxes,
        [archive],
        "the push's move into the deleted folder does not land in the new one"
    );
    assert_eq!(store.folder_relocation_count().await?, 0);
    Ok(())
}

type ProjectionRow = (i64, i64, i64, i64, Option<i64>, Option<i64>, i64, i64);

/// Verifies `mailbox_conversations` matches a fresh aggregation of `messages` and
/// `message_mailboxes` row for row.
async fn assert_projection_matches_source(store: &AccountStore) -> TestResult {
    let actual: Vec<ProjectionRow> = sqlx::query_as(
        "SELECT mailbox_id, thread_id, latest_received_at, latest_message_id,
                latest_unread_received_at, latest_unread_message_id,
                message_count, unread_count
         FROM mailbox_conversations
         ORDER BY mailbox_id, thread_id",
    )
    .fetch_all(&store.readers)
    .await?;
    let expected: Vec<ProjectionRow> = sqlx::query_as(
        "SELECT mailbox_id, thread_id, received_at, message_id,
                CASE WHEN unread_count > 0 THEN latest_unread_received_at ELSE NULL END,
                CASE WHEN unread_count > 0 THEN latest_unread_message_id ELSE NULL END,
                message_count, unread_count
         FROM (
             SELECT mm.mailbox_id,
                    m.thread_id,
                    m.received_at,
                    m.message_id,
                    FIRST_VALUE(m.received_at) OVER (
                        PARTITION BY mm.mailbox_id, m.thread_id
                        ORDER BY m.unread DESC, m.received_at DESC, m.message_id DESC
                    ) AS latest_unread_received_at,
                    FIRST_VALUE(m.message_id) OVER (
                        PARTITION BY mm.mailbox_id, m.thread_id
                        ORDER BY m.unread DESC, m.received_at DESC, m.message_id DESC
                    ) AS latest_unread_message_id,
                    COUNT(*) OVER (PARTITION BY mm.mailbox_id, m.thread_id) AS message_count,
                    SUM(m.unread) OVER (PARTITION BY mm.mailbox_id, m.thread_id) AS unread_count,
                    ROW_NUMBER() OVER (
                        PARTITION BY mm.mailbox_id, m.thread_id
                        ORDER BY m.received_at DESC, m.message_id DESC
                    ) AS rn
             FROM message_mailboxes AS mm
             JOIN messages AS m ON m.message_id = mm.message_id
         )
         WHERE rn = 1
         ORDER BY mailbox_id, thread_id",
    )
    .fetch_all(&store.readers)
    .await?;
    assert_eq!(
        actual, expected,
        "mailbox_conversations drifted from source"
    );
    Ok(())
}

#[tokio::test]
async fn migration_0031_backfills_mailbox_conversations_from_pre_0031_database() -> TestResult {
    use super::{ConversationWalk, ListedMailbox};
    let directory = DisposableDirectory::new("backfill-0031")?;
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(directory.0.join(DATABASE_FILE))
        .create_if_missing(true);
    let mut legacy = SqliteConnection::connect_with(&options).await?;
    MIGRATOR.run_direct(Some(30), &mut legacy, false).await?;

    // Seed mailboxes (Inbox, Trash, sparse label, category, Starred, colored star),
    // threads with ties and mixed unread states, and one Inbox reminder.
    sqlx::query(
        "INSERT INTO mailboxes (mailbox_id, name, role, provider_ref, kind) VALUES
            (1, 'Inbox', 'inbox', 'INBOX', NULL),
            (2, 'Trash', 'trash', 'TRASH', NULL),
            (3, 'Projects', NULL, 'Label_1', NULL),
            (4, 'Promotions', NULL, 'CATEGORY_PROMOTIONS', 'category:promotions'),
            (5, 'Starred', 'starred', 'STARRED', NULL),
            (6, 'Red Star', NULL, 'RED_STAR', 'star:red');
         INSERT INTO threads (thread_id, provider_ref) VALUES
            (1, 't1'), (2, 't2'), (3, 't3'), (4, 't4');
         INSERT INTO messages (message_id, thread_id, received_at, sender, sender_name,
                               sender_address, subject, body, snippet, unread) VALUES
            (1, 1, 100, 'a@test', '', 'a@test', 't1 old unread', 'b', 'b', 1),
            (2, 1, 100, 'a@test', '', 'a@test', 't1 tie read', 'b', 'b', 0),
            (3, 2, 200, 'b@test', '', 'b@test', 't2 inbox promo', 'b', 'b', 1),
            (4, 2, 250, 'b@test', '', 'b@test', 't2 trash only', 'b', 'b', 0),
            (5, 3, 150, 'c@test', '', 'c@test', 't3 reminded', 'b', 'b', 1),
            (6, 4, 300, 'd@test', '', 'd@test', 't4 red star', 'b', 'b', 1);
         INSERT INTO message_mailboxes (message_id, mailbox_id) VALUES
            (1, 1), (1, 3),
            (2, 1),
            (3, 1), (3, 4), (3, 5),
            (4, 2),
            (5, 1), (5, 4),
            (6, 3), (6, 6);
         INSERT INTO reminders (thread_id, due_at, created_at) VALUES (3, 9999, 500);",
    )
    .execute(&mut legacy)
    .await?;
    legacy.close().await?;

    let store = AccountStore::open(&directory.0).await?;
    assert_projection_matches_source(&store).await?;

    assert!(
        directory
            .0
            .join(format!("{DATABASE_FILE}.backup-v30"))
            .is_file()
    );

    let all_older = ConversationWalk::OlderThan {
        received_at: i64::MAX,
        message_id: i64::MAX,
    };

    let inbox_page = store
        .conversations(&ListedMailbox::Inbox, all_older, false, 10)
        .await?
        .ok_or("inbox")?;
    let inbox_ids: Vec<MessageId> = inbox_page.records.iter().map(|r| r.latest.id).collect();
    assert_eq!(inbox_ids, [MessageId(3), MessageId(2)]);
    assert_eq!(inbox_page.total, 2);

    let inbox_unread = store
        .conversations(&ListedMailbox::Inbox, all_older, true, 10)
        .await?
        .ok_or("inbox unread")?;
    let inbox_unread_ids: Vec<MessageId> =
        inbox_unread.records.iter().map(|r| r.latest.id).collect();
    assert_eq!(inbox_unread_ids, [MessageId(3), MessageId(2)]);
    assert_eq!(inbox_unread.total, 2);

    let sparse_page = store
        .conversations(&ListedMailbox::Specific(MailboxId(3)), all_older, false, 10)
        .await?
        .ok_or("projects")?;
    let sparse_ids: Vec<MessageId> = sparse_page.records.iter().map(|r| r.latest.id).collect();
    assert_eq!(sparse_ids, [MessageId(6), MessageId(1)]);
    assert_eq!(sparse_page.total, 2);

    let promo_page = store
        .conversations(&ListedMailbox::Specific(MailboxId(4)), all_older, false, 10)
        .await?
        .ok_or("promotions")?;
    let promo_ids: Vec<MessageId> = promo_page.records.iter().map(|r| r.latest.id).collect();
    assert_eq!(promo_ids, [MessageId(3)]);
    assert_eq!(promo_page.total, 1);

    let starred_page = store
        .conversations(&ListedMailbox::Specific(MailboxId(5)), all_older, false, 10)
        .await?
        .ok_or("starred")?;
    let starred_ids: Vec<MessageId> = starred_page.records.iter().map(|r| r.latest.id).collect();
    assert_eq!(starred_ids, [MessageId(6), MessageId(3)]);
    assert_eq!(starred_page.total, 2);

    let unread: Vec<(MailboxId, u32)> = store
        .unread_conversations()
        .await?
        .into_iter()
        .map(|entry| (entry.mailbox, entry.conversations))
        .collect();
    assert_eq!(
        unread,
        [
            (MailboxId(1), 2),
            (MailboxId(3), 2),
            (MailboxId(4), 1),
            (MailboxId(5), 2),
            (MailboxId(6), 1),
        ]
    );
    Ok(())
}

#[tokio::test]
async fn mailbox_conversations_projection_stays_consistent_across_all_mutations() -> TestResult {
    let directory = DisposableDirectory::new("projection-consistency")?;
    let (store, [inbox, trash, projects]) = labelled_store(&directory.0).await?;
    let archive = store
        .add_mailboxes(&[mailbox("Archive", Some(Role::Archive), "ARCHIVE")])
        .await?[0];

    let mut m1 = located(200, &[inbox, projects], "m1");
    m1.rfc_message_id = Some("m1@test".into());
    let mut m2 = located(100, &[inbox], "m2");
    m2.rfc_message_id = Some("m2@test".into());
    m2.reply_headers.references = vec!["m1@test".into()];
    let mut m3 = located(200, &[inbox], "m3");
    m3.rfc_message_id = Some("m3@test".into());
    m3.reply_headers.references = vec!["m1@test".into()];
    let mut m4 = located(150, &[inbox, projects], "m4");
    m4.rfc_message_id = Some("m4@test".into());
    m4.unread = false;
    let ids = store.add_messages(&[m1, m2, m3, m4]).await?;
    assert_projection_matches_source(&store).await?;

    let op_read = store
        .record(ids[0], &Change::SetUnread(false), MembershipModel::Labels)
        .await?
        .ok_or("read op")?;
    assert_projection_matches_source(&store).await?;
    store
        .record(ids[2], &Change::SetUnread(false), MembershipModel::Labels)
        .await?;
    assert_projection_matches_source(&store).await?;
    store
        .record(ids[3], &Change::SetUnread(true), MembershipModel::Labels)
        .await?;
    assert_projection_matches_source(&store).await?;

    store
        .undo_operation(ids[0], op_read, MembershipModel::Labels)
        .await?;
    assert_projection_matches_source(&store).await?;

    store
        .record(
            ids[2],
            &Change::Move(Folder::Trash),
            MembershipModel::Labels,
        )
        .await?;
    assert_projection_matches_source(&store).await?;

    let mut bridge = located(180, &[inbox], "bridge");
    bridge.reply_headers.references = vec!["m1@test".into(), "m4@test".into()];
    store.add_messages(&[bridge]).await?;
    assert_projection_matches_source(&store).await?;

    store
        .execute_raw("UPDATE messages SET received_at = 500 WHERE message_id = 2")
        .await?;
    assert_projection_matches_source(&store).await?;
    store
        .execute_raw("UPDATE messages SET received_at = 50, unread = 0 WHERE message_id = 2")
        .await?;
    assert_projection_matches_source(&store).await?;

    store.delete_folder(projects, Some(archive)).await?;
    assert_projection_matches_source(&store).await?;

    store.remove_location("account", "m2").await?;
    assert_projection_matches_source(&store).await?;
    store.remove_location("account", "m1").await?;
    assert_projection_matches_source(&store).await?;

    store.remove_location("account", "m3").await?;
    assert_projection_matches_source(&store).await?;
    assert!(
        store
            .unread_conversations()
            .await?
            .iter()
            .all(|entry| entry.mailbox != trash)
    );
    Ok(())
}

#[tokio::test]
async fn migration_0032_adds_search_covering_indexes_and_preserves_fts_integrity() -> TestResult {
    use sqlx::Row;

    let directory = DisposableDirectory::new("upgrade-0032")?;
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(directory.0.join(DATABASE_FILE))
        .create_if_missing(true);
    let mut legacy = SqliteConnection::connect_with(&options).await?;
    MIGRATOR.run_direct(Some(31), &mut legacy, false).await?;

    sqlx::query(
        "INSERT INTO mailboxes (mailbox_id, name, role, provider_ref, kind) VALUES
            (1, 'Inbox', 'inbox', 'INBOX', NULL),
            (2, 'Trash', 'trash', 'TRASH', NULL);
         INSERT INTO threads (thread_id, provider_ref) VALUES (1, 't1'), (2, 't2');
         INSERT INTO messages (message_id, thread_id, received_at, sender, sender_name,
                               sender_address, subject, body, snippet, unread) VALUES
            (1, 1, 100, 'a@test', '', 'a@test', 'Report old', 'Quarterly report', 'Quarterly', 1),
            (2, 2, 200, 'b@test', '', 'b@test', 'Report mid', 'Quarterly report', 'Quarterly', 0),
            (3, 1, 300, 'a@test', '', 'a@test', 'Report new', 'Quarterly report', 'Quarterly', 1),
            (4, 2, 400, 'b@test', '', 'b@test', 'Report trash', 'Quarterly report', 'Quarterly', 1);
         INSERT INTO message_mailboxes (message_id, mailbox_id) VALUES
            (1, 1), (2, 1), (3, 1), (4, 2);
         INSERT INTO message_attachments (message_id, part, file_name, content_type, size, inline) VALUES
            (2, 1, 'doc.pdf', 'application/pdf', 100, 0),
            (3, 1, 'logo.png', 'image/png', 50, 1);",
    )
    .execute(&mut legacy)
    .await?;
    legacy.close().await?;

    let store = AccountStore::open(&directory.0).await?;

    assert!(
        directory
            .0
            .join(format!("{DATABASE_FILE}.backup-v31"))
            .is_file()
    );

    {
        let mut guard = store.writer.lock().await;
        let writer = super::open_writer(&mut guard)?;
        let verdict: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(&mut *writer)
            .await?;
        assert_eq!(verdict, "ok");
        sqlx::query("INSERT INTO mail_search (mail_search, rank) VALUES ('integrity-check', 1)")
            .execute(&mut *writer)
            .await?;
    }

    let mut reader = store.readers.acquire().await?;
    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master
         WHERE type = 'index'
           AND name IN (
               'messages_search_meta',
               'messages_search_addresses',
               'messages_by_arrival',
               'messages_by_thread',
               'message_attachments_non_inline'
           )
         ORDER BY name",
    )
    .fetch_all(&mut *reader)
    .await?;
    assert_eq!(
        indexes,
        [
            "message_attachments_non_inline",
            "messages_by_arrival",
            "messages_by_thread",
            "messages_search_addresses",
            "messages_search_meta",
        ]
    );

    let fts_plan: Vec<String> = sqlx::query(
        "EXPLAIN QUERY PLAN
         SELECT m.message_id, m.thread_id, m.received_at
         FROM mail_search AS ms
         JOIN messages AS m INDEXED BY messages_search_meta ON m.message_id = ms.rowid
         WHERE ms.mail_search MATCH '\"report\"*'
           AND (m.received_at, m.message_id) < (999999, 999999)
         ORDER BY m.received_at DESC, m.message_id DESC
         LIMIT 256",
    )
    .fetch_all(&mut *reader)
    .await?
    .into_iter()
    .map(|row| row.get::<String, _>("detail"))
    .collect();
    assert!(
        fts_plan
            .iter()
            .any(|line| line.contains("COVERING INDEX messages_search_meta")),
        "expected covering index messages_search_meta in plan: {fts_plan:?}"
    );

    let fts_addr_plan: Vec<String> = sqlx::query(
        "EXPLAIN QUERY PLAN
         SELECT m.message_id, m.thread_id, m.received_at
         FROM mail_search AS ms
         JOIN messages AS m INDEXED BY messages_search_addresses ON m.message_id = ms.rowid
         WHERE ms.mail_search MATCH '\"report\"*'
           AND (m.received_at, m.message_id) < (999999, 999999)
           AND instr(lower(m.sender), lower('nobody@example.com')) > 0
         ORDER BY m.received_at DESC, m.message_id DESC
         LIMIT 256",
    )
    .fetch_all(&mut *reader)
    .await?
    .into_iter()
    .map(|row| row.get::<String, _>("detail"))
    .collect();
    assert!(
        fts_addr_plan
            .iter()
            .any(|line| line.contains("COVERING INDEX messages_search_addresses")),
        "expected covering index messages_search_addresses in plan: {fts_addr_plan:?}"
    );
    assert!(
        !fts_addr_plan
            .iter()
            .any(|line| line.contains("INTEGER PRIMARY KEY")),
        "address-filtered FTS plan must not probe the messages table: {fts_addr_plan:?}"
    );
    drop(reader);

    // Page 1 returns thread 1 (msg 3, t=300); page 2 after (300, 3) returns thread 2
    // (msg 2, t=200, skipping trashed msg 4) and does NOT repeat thread 1's older msg 1.
    let newest = crate::conversations::older_than(ACCOUNT, None);
    let page1 = store
        .matching_conversations(Some("\"report\"*"), &Default::default(), 1, false, newest)
        .await?;
    assert_eq!(page1.len(), 1);
    assert_eq!(page1[0].latest.id, MessageId(3));

    let after_page1 = PageCursor {
        received_at: page1[0].latest.received_at,
        account_id: ACCOUNT,
        message_id: page1[0].latest.id,
    };
    let page2 = store
        .matching_conversations(
            Some("\"report\"*"),
            &Default::default(),
            10,
            false,
            after_page1,
        )
        .await?;
    let page2_ids: Vec<MessageId> = page2.iter().map(|row| row.latest.id).collect();
    assert_eq!(page2_ids, [MessageId(2)]);

    // `has:attachment` finds only msg 2 (inline=0), not msg 3 (inline=1).
    let attached = store
        .matching_conversations(
            None,
            &crate::search::SearchFilters {
                has_attachment: true,
                ..Default::default()
            },
            10,
            false,
            newest,
        )
        .await?;
    let attached_ids: Vec<MessageId> = attached.iter().map(|row| row.latest.id).collect();
    assert_eq!(attached_ids, [MessageId(2)]);
    Ok(())
}

fn file_size_or_zero(path: &Path) -> std::io::Result<u64> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(metadata.len()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(error),
    }
}

async fn assert_durability_and_timeout_pragmas(store: &AccountStore) -> TestResult {
    let mut guard = store.writer.lock().await;
    let writer = super::open_writer(&mut guard)?;
    let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&mut *writer)
        .await?;
    let synchronous: i64 = sqlx::query_scalar("PRAGMA synchronous")
        .fetch_one(&mut *writer)
        .await?;
    let fullfsync: i64 = sqlx::query_scalar("PRAGMA fullfsync")
        .fetch_one(&mut *writer)
        .await?;
    let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&mut *writer)
        .await?;
    let busy_timeout: i64 = sqlx::query_scalar("PRAGMA busy_timeout")
        .fetch_one(&mut *writer)
        .await?;

    assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
    assert_eq!(synchronous, 2, "synchronous must stay FULL");
    assert_eq!(fullfsync, 1, "fullfsync must stay ON");
    assert_eq!(foreign_keys, 1, "foreign_keys must stay ON");
    assert_eq!(
        busy_timeout,
        i64::try_from(super::database::BUSY_TIMEOUT.as_millis())?,
        "normal writer busy_timeout must be restored"
    );
    Ok(())
}

/// Generates `count` messages each with a 64 KiB single-token body so SQLite
/// writes ~16 WAL pages per message with negligible FTS tokenization cost.
fn bulky_messages(start_arrival: i64, count: usize, mailbox: MailboxId) -> Vec<NewMessage> {
    let body = "a".repeat(65_536);
    (0..count)
        .map(|offset| NewMessage {
            body: body.clone(),
            ..message(
                start_arrival + i64::try_from(offset).unwrap_or(0),
                &[mailbox],
            )
        })
        .collect()
}

#[tokio::test]
async fn checkpoint_folds_unpinned_frames_passively_without_blocking_below_threshold() -> TestResult
{
    use std::time::{Duration, Instant};

    let directory = DisposableDirectory::new("wal-passive-no-block")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let db_path = directory.0.join(DATABASE_FILE);
    let wal_path = db_path.with_extension("sqlite-wal");

    // Batch 1 (~512 KiB = ~130 WAL frames): well below autocheckpoint and compact thresholds.
    store.add_messages(&bulky_messages(1, 8, inbox)).await?;
    let db_size_before = file_size_or_zero(&db_path)?;
    assert!(
        file_size_or_zero(&wal_path)? > 0,
        "writes should be sitting in the WAL before checkpoint"
    );

    // Pin an open read transaction at batch 1's snapshot.
    let mut reader = store.readers.acquire().await?;
    sqlx::query("BEGIN TRANSACTION")
        .execute(&mut *reader)
        .await?;
    let visible: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages")
        .fetch_one(&mut *reader)
        .await?;
    assert_eq!(visible, 8);

    // Batch 2 writes newer frames beyond the reader's snapshot, still well below threshold.
    store.add_messages(&bulky_messages(100, 2, inbox)).await?;

    // First checkpoint folds batch 1's unpinned frames into mail.sqlite without waiting.
    let started = Instant::now();
    store.checkpoint().await;
    let first_elapsed = started.elapsed();

    let db_size_after = file_size_or_zero(&db_path)?;
    assert!(
        db_size_after > db_size_before,
        "passive checkpoint must fold unpinned frames into the main database ({db_size_before} -> {db_size_after})"
    );
    assert!(
        first_elapsed < Duration::from_millis(80),
        "passive checkpoint should not stall behind the active reader (took {first_elapsed:?})"
    );

    // Repeated calls while the reader stays open must not trigger bounded TRUNCATE waits
    // (5 * TRUNCATE_BUSY_TIMEOUT = 125 ms if escalation wrongly fired).
    let repeated_start = Instant::now();
    for _ in 0..5 {
        store.checkpoint().await;
    }
    let repeated_elapsed = repeated_start.elapsed();
    assert!(
        repeated_elapsed < super::TRUNCATE_BUSY_TIMEOUT * 3,
        "below-threshold checkpoints must stay non-blocking (5 calls took {repeated_elapsed:?})"
    );
    assert!(
        file_size_or_zero(&wal_path)? > 0,
        "WAL stays non-empty while a reader pins newer frames below threshold"
    );

    sqlx::query("COMMIT").execute(&mut *reader).await?;
    drop(reader);
    assert_durability_and_timeout_pragmas(&store).await
}

#[tokio::test]
async fn checkpoint_escalates_to_bounded_truncate_above_threshold_and_restores_timeout()
-> TestResult {
    use std::time::{Duration, Instant};

    let directory = DisposableDirectory::new("wal-escalate-truncate")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let db_path = directory.0.join(DATABASE_FILE);
    let wal_path = db_path.with_extension("sqlite-wal");

    // Seed one message and pin a reader so subsequent writes accumulate in the WAL
    // past WAL_TRUNCATE_THRESHOLD_FRAMES (~16 MiB) without wrapping.
    store.add_messages(&[message(1, &[inbox])]).await?;
    let mut reader = store.readers.acquire().await?;
    sqlx::query("BEGIN TRANSACTION")
        .execute(&mut *reader)
        .await?;
    let _: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages")
        .fetch_one(&mut *reader)
        .await?;

    // 290 * 64 KiB ~= 18.1 MiB -> > 4,600 WAL frames (above 4,096-frame threshold).
    store.add_messages(&bulky_messages(10, 290, inbox)).await?;
    let wal_before = file_size_or_zero(&wal_path)?;
    assert!(
        wal_before >= 16 * 1024 * 1024,
        "expected WAL >= 16 MiB to cross starvation threshold, got {wal_before} bytes"
    );

    // While the reader remains active, escalation runs a bounded TRUNCATE (waits up to
    // TRUNCATE_BUSY_TIMEOUT, never the full 2 s writer timeout) and restores busy_timeout.
    let started = Instant::now();
    store.checkpoint().await;
    let blocked_elapsed = started.elapsed();
    assert!(
        blocked_elapsed >= super::TRUNCATE_BUSY_TIMEOUT.saturating_sub(Duration::from_millis(5)),
        "above-threshold checkpoint should escalate to bounded TRUNCATE (took {blocked_elapsed:?})"
    );
    assert!(
        blocked_elapsed < Duration::from_millis(500),
        "escalated TRUNCATE must remain bounded well below the 2 s writer timeout (took {blocked_elapsed:?})"
    );
    assert_durability_and_timeout_pragmas(&store).await?;

    // Once the reader releases, escalation folds and truncates the WAL to 0 bytes.
    sqlx::query("COMMIT").execute(&mut *reader).await?;
    drop(reader);
    store.checkpoint().await;
    assert_eq!(
        file_size_or_zero(&wal_path)?,
        0,
        "above-threshold checkpoint must truncate WAL to 0 bytes once readers release"
    );
    assert_durability_and_timeout_pragmas(&store).await
}

#[tokio::test]
async fn checkpoint_compacts_uncontended_wal_above_compact_threshold() -> TestResult {
    use std::time::Instant;

    let directory = DisposableDirectory::new("wal-compact-threshold")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let db_path = directory.0.join(DATABASE_FILE);
    let wal_path = db_path.with_extension("sqlite-wal");

    // Pin a reader so writes land between WAL_COMPACT_THRESHOLD_FRAMES (~8 MiB) and
    // WAL_TRUNCATE_THRESHOLD_FRAMES (~16 MiB).
    store.add_messages(&[message(1, &[inbox])]).await?;
    let mut reader = store.readers.acquire().await?;
    sqlx::query("BEGIN TRANSACTION")
        .execute(&mut *reader)
        .await?;
    let _: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages")
        .fetch_one(&mut *reader)
        .await?;

    // 160 * 64 KiB ~= 10 MiB -> ~2,600 WAL frames (between 2,048 and 4,096).
    store.add_messages(&bulky_messages(10, 160, inbox)).await?;
    let wal_before = file_size_or_zero(&wal_path)?;
    assert!(
        (9 * 1024 * 1024..15 * 1024 * 1024).contains(&wal_before),
        "expected WAL between 9 MiB and 15 MiB, got {wal_before} bytes"
    );

    // While the reader pins frames (busy = 1) and WAL is below the 16 MiB starvation
    // threshold, checkpoint must stay non-blocking.
    let started = Instant::now();
    for _ in 0..5 {
        store.checkpoint().await;
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed < super::TRUNCATE_BUSY_TIMEOUT * 3,
        "busy WAL below starvation threshold must stay non-blocking (5 calls took {elapsed:?})"
    );

    // Once the reader releases, PASSIVE folds every frame (busy = 0) and compacts
    // because log >= WAL_COMPACT_THRESHOLD_FRAMES.
    sqlx::query("COMMIT").execute(&mut *reader).await?;
    drop(reader);
    store.checkpoint().await;
    assert_eq!(
        file_size_or_zero(&wal_path)?,
        0,
        "uncontended WAL above compact threshold should truncate to 0 bytes"
    );
    assert_durability_and_timeout_pragmas(&store).await
}

#[tokio::test]
async fn cancelling_checkpoint_mid_truncate_still_restores_writer_busy_timeout() -> TestResult {
    use std::time::Duration;

    let directory = DisposableDirectory::new("wal-cancel-restore")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;

    store.add_messages(&[message(1, &[inbox])]).await?;
    let mut reader = store.readers.acquire().await?;
    sqlx::query("BEGIN TRANSACTION")
        .execute(&mut *reader)
        .await?;
    let _: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages")
        .fetch_one(&mut *reader)
        .await?;

    // Cross WAL_TRUNCATE_THRESHOLD_FRAMES (~16 MiB) so checkpoint escalates to TRUNCATE.
    store.add_messages(&bulky_messages(10, 290, inbox)).await?;

    // Cancel the caller future mid-truncate (5 ms < 25 ms TRUNCATE_BUSY_TIMEOUT).
    let timed_out = tokio::time::timeout(Duration::from_millis(5), store.checkpoint()).await;
    assert!(
        timed_out.is_err(),
        "caller future should cancel while TRUNCATE is waiting on the reader"
    );

    // Acquiring the writer waits for the spawned checkpoint task to finish and
    // restore the normal 2 s busy_timeout before releasing the lock.
    sqlx::query("COMMIT").execute(&mut *reader).await?;
    drop(reader);
    assert_durability_and_timeout_pragmas(&store).await
}

#[tokio::test]
async fn closing_a_store_truncates_wal_to_zero_bytes_even_below_sync_threshold() -> TestResult {
    let directory = DisposableDirectory::new("wal-close-truncate")?;
    let (store, [inbox, ..]) = labelled_store(&directory.0).await?;
    let db_path = directory.0.join(DATABASE_FILE);
    let wal_path = db_path.with_extension("sqlite-wal");

    store
        .add_messages(&[message(1, &[inbox]), message(2, &[inbox])])
        .await?;
    assert!(
        file_size_or_zero(&wal_path)? > 0,
        "small write should leave frames in the WAL before close"
    );

    store.close().await;
    assert_eq!(
        file_size_or_zero(&wal_path)?,
        0,
        "closing an account must truncate the WAL to 0 bytes"
    );

    // Reopen and verify stored mail, SQLite integrity, and FTS5 integrity.
    let reopened = AccountStore::open(&directory.0).await?;
    assert_eq!(reopened.inbox_page(ACCOUNT, first_page()?).await?.total, 2);
    {
        let mut guard = reopened.writer.lock().await;
        let writer = super::open_writer(&mut guard)?;
        let verdict: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(&mut *writer)
            .await?;
        assert_eq!(verdict, "ok");
        sqlx::query("INSERT INTO mail_search (mail_search, rank) VALUES ('integrity-check', 1)")
            .execute(&mut *writer)
            .await?;
    }
    Ok(())
}
