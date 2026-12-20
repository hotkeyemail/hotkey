//! Transport for conversations: lists with one row per thread (for one mailbox or a
//! role merged across accounts), a thread's messages, thread-wide organizing and unread counts.
//!
//! Message content crosses here only in the shapes the list and the reader already
//! use. The thread changes are the engine's ordinary per-message operations; the
//! outcome returns one undo request per recorded operation.
use std::collections::HashSet;
use std::sync::Arc;

use hotkey_engine::{
    AccountId, Engine, MailboxId, MessageId, PageRequest, Role, SyncCoverage, ThreadId,
};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::{CommandError, MailCoverage, Message, PagePosition};
use crate::mailboxes::{MailboxCategory, MailboxRole};
use crate::message::MessageDetail;
use crate::organize::{Change, OrganizeRequest};

/// Which conversations a list shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ConversationScope {
    /// One account's mailbox; its Inbox when `mailbox_id` is absent.
    #[serde(rename_all = "camelCase")]
    Mailbox {
        account_id: u32,
        mailbox_id: Option<u32>,
    },
    /// One account's label by path, with the labels nested under it: a folder that may
    /// exist only because a label below it does.
    #[serde(rename_all = "camelCase")]
    Folder { account_id: u32, path: String },
    /// The Inbox of every account, merged.
    UnifiedInbox,
    /// One inbox category of every account that has it, merged.
    #[serde(rename_all = "camelCase")]
    UnifiedCategory { category: MailboxCategory },
    /// One role of every account that has it, merged: the grouped sidebar's folders.
    #[serde(rename_all = "camelCase")]
    UnifiedRole { role: MailboxRole },
    /// Every reminded conversation of every account, soonest due first.
    Reminders,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConversationPageRequest {
    scope: ConversationScope,
    position: PagePosition,
    limit: u32,
    /// List only conversations with unread messages; the total counts only those.
    unread_only: bool,
}

/// A list row for a thread: its newest message in the listed mailbox and the thread's
/// size. Message content: no `Debug`.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    /// The account the thread belongs to, which a unified list needs on every row.
    account_id: u32,
    /// Every message of the thread, in any mailbox.
    message_count: u32,
    /// How many of those are unread.
    unread_count: u32,
    latest: Message,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConversationPage {
    conversations: Vec<Conversation>,
    total: u32,
    /// How much of the listed accounts' mail is downloaded; the least complete one
    /// for a unified list.
    coverage: MailCoverage,
    older: Option<String>,
    newer: Option<String>,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadRequest {
    account_id: u32,
    thread_id: u32,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrganizeThreadRequest {
    account_id: u32,
    thread_id: u32,
    change: Change,
}

const MAX_BATCH_THREADS: usize = 500;

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrganizeThreadsRequest {
    threads: Vec<ThreadRequest>,
    change: Change,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ThreadFailure {
    account_id: u32,
    thread_id: u32,
    error: CommandError,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeThreadsOutcome {
    undo: Vec<OrganizeRequest>,
    failed: Vec<ThreadFailure>,
}

#[derive(Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OrganizeThreadOutcome {
    /// Every message was already in the requested state.
    Unchanged,
    /// Sending each of `undo` back to the engine undoes the whole change.
    Recorded { undo: Vec<OrganizeRequest> },
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MailboxUnreadCount {
    mailbox_id: u32,
    /// Conversations with at least one unread message.
    conversations: u32,
}

/// A bounded page read from the local databases; it never touches the network.
#[tauri::command]
#[specta::specta]
pub async fn conversation_page(
    request: ConversationPageRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<ConversationPage, CommandError> {
    let engine = mail.engine();
    query_conversation_page(engine, request).await
}

/// Every message of a thread with its text, oldest first.
#[tauri::command]
#[specta::specta]
pub async fn thread_messages(
    request: ThreadRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Vec<MessageDetail>, CommandError> {
    read_thread(mail.engine(), request).await
}

async fn read_thread(
    engine: &Engine,
    request: ThreadRequest,
) -> Result<Vec<MessageDetail>, CommandError> {
    let messages = engine
        .thread(AccountId(request.account_id), ThreadId(request.thread_id))
        .await?;
    let mut details = Vec::with_capacity(messages.len());
    for message in messages {
        let html = engine
            .message_html(AccountId(request.account_id), message.id)
            .await?;
        details.push(MessageDetail::new(message, html));
    }
    Ok(details)
}

/// Applies a change to a whole thread. Each message gets its own recorded operation.
#[tauri::command]
#[specta::specta]
pub async fn organize_thread(
    request: OrganizeThreadRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<OrganizeThreadOutcome, CommandError> {
    let engine = mail.engine();
    organize_whole_thread(engine, request).await
}

#[tauri::command]
#[specta::specta]
pub async fn organize_threads(
    request: OrganizeThreadsRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<OrganizeThreadsOutcome, CommandError> {
    let engine = mail.engine();
    organize_many_threads(engine, request).await
}

/// For each mailbox of an account with unread mail, the conversations that have some.
#[tauri::command]
#[specta::specta]
pub async fn unread_counts(
    account_id: u32,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Vec<MailboxUnreadCount>, CommandError> {
    let engine = mail.engine();
    let counts = engine.unread_counts(AccountId(account_id)).await?;
    Ok(counts
        .into_iter()
        .map(|count| MailboxUnreadCount {
            mailbox_id: count.mailbox.0,
            conversations: count.conversations,
        })
        .collect())
}

async fn organize_whole_thread(
    engine: &Engine,
    request: OrganizeThreadRequest,
) -> Result<OrganizeThreadOutcome, CommandError> {
    let outcome = engine
        .execute_thread(
            AccountId(request.account_id),
            ThreadId(request.thread_id),
            request.change.try_into()?,
        )
        .await?;
    if outcome.recorded.is_empty() {
        return Ok(OrganizeThreadOutcome::Unchanged);
    }
    let undo = outcome
        .recorded
        .into_iter()
        .map(|recorded| {
            OrganizeRequest::undoing(
                request.account_id,
                recorded.message_id.0,
                recorded.operation_id,
            )
        })
        .collect();
    Ok(OrganizeThreadOutcome::Recorded { undo })
}

async fn organize_many_threads(
    engine: &Engine,
    request: OrganizeThreadsRequest,
) -> Result<OrganizeThreadsOutcome, CommandError> {
    if request.threads.is_empty()
        || request.threads.len() > MAX_BATCH_THREADS
        || matches!(request.change, Change::Undo { .. })
    {
        return Err(CommandError::InvalidBatch);
    }
    let mut seen = HashSet::with_capacity(request.threads.len());
    let mut undo = Vec::new();
    let mut failed = Vec::new();
    for thread in request.threads {
        if !seen.insert((thread.account_id, thread.thread_id)) {
            continue;
        }
        let single = OrganizeThreadRequest {
            account_id: thread.account_id,
            thread_id: thread.thread_id,
            change: request.change.clone(),
        };
        match organize_whole_thread(engine, single).await {
            Ok(OrganizeThreadOutcome::Recorded { undo: recorded }) => undo.extend(recorded),
            Ok(OrganizeThreadOutcome::Unchanged) => {}
            Err(error) => failed.push(ThreadFailure {
                account_id: thread.account_id,
                thread_id: thread.thread_id,
                error,
            }),
        }
    }
    Ok(OrganizeThreadsOutcome { undo, failed })
}

async fn query_conversation_page(
    engine: &Engine,
    request: ConversationPageRequest,
) -> Result<ConversationPage, CommandError> {
    let position = decode_position(request.position)?;
    let page_request = PageRequest::new(position, request.limit)?.unread_only(request.unread_only);
    let page = match &request.scope {
        ConversationScope::Folder { account_id, path } => {
            engine
                .folder_conversation_page(AccountId(*account_id), path, page_request)
                .await?
        }
        ConversationScope::Mailbox {
            account_id,
            mailbox_id,
        } => {
            let scope = hotkey_engine::ConversationScope::Mailbox {
                account: AccountId(*account_id),
                mailbox: mailbox_id.map(MailboxId),
            };
            engine.conversation_page(scope, page_request).await?
        }
        ConversationScope::UnifiedInbox => {
            engine
                .conversation_page(hotkey_engine::ConversationScope::UnifiedInbox, page_request)
                .await?
        }
        ConversationScope::UnifiedRole { role } => {
            let scope = hotkey_engine::ConversationScope::UnifiedRole((*role).into());
            engine.conversation_page(scope, page_request).await?
        }
        ConversationScope::UnifiedCategory { category } => {
            let scope = hotkey_engine::ConversationScope::UnifiedCategory((*category).into());
            engine.conversation_page(scope, page_request).await?
        }
        ConversationScope::Reminders => engine.reminder_page(request.unread_only).await?,
    };
    let coverage = scope_coverage(engine, &request.scope).await?;
    Ok(ConversationPage {
        total: page.total,
        coverage: coverage.into(),
        older: page.older.map(encode_cursor),
        newer: page.newer.map(encode_cursor),
        conversations: page
            .conversations
            .into_iter()
            .map(Conversation::from)
            .collect(),
    })
}

impl From<hotkey_engine::Conversation> for Conversation {
    fn from(conversation: hotkey_engine::Conversation) -> Self {
        Self {
            account_id: conversation.account_id.0,
            message_count: conversation.message_count,
            unread_count: conversation.unread_count,
            latest: conversation.latest.into(),
        }
    }
}

/// The least complete download among the accounts a list covers.
async fn scope_coverage(
    engine: &Engine,
    scope: &ConversationScope,
) -> Result<SyncCoverage, CommandError> {
    let readable = || {
        engine
            .accounts()
            .into_iter()
            .filter(|account| account.capabilities.read_inbox)
            .map(|account| account.id)
    };
    let accounts = match scope {
        ConversationScope::Mailbox { account_id, .. }
        | ConversationScope::Folder { account_id, .. } => vec![AccountId(*account_id)],
        ConversationScope::UnifiedInbox | ConversationScope::Reminders => readable().collect(),
        ConversationScope::UnifiedRole { role } => {
            // The engine leaves out accounts without the role, so they do not hold the
            // list's coverage back either.
            let role = Role::from(*role);
            let mut participating = Vec::new();
            for account in readable() {
                let has_role = engine.mailboxes(account).await.is_ok_and(|mailboxes| {
                    mailboxes.iter().any(|mailbox| mailbox.role == Some(role))
                });
                if has_role {
                    participating.push(account);
                }
            }
            participating
        }
        ConversationScope::UnifiedCategory { category } => {
            let kind = hotkey_engine::MailboxKind::Category((*category).into());
            let mut participating = Vec::new();
            for account in readable() {
                let has_category = engine
                    .mailboxes(account)
                    .await
                    .is_ok_and(|mailboxes| mailboxes.iter().any(|mailbox| mailbox.kind == kind));
                if has_category {
                    participating.push(account);
                }
            }
            participating
        }
    };
    let mut lowest = SyncCoverage::Complete;
    for account in accounts {
        // An account whose storage failed to open is skipped by a unified list, so it
        // does not hold the others' coverage back.
        let Ok(coverage) = engine.sync_coverage(account).await else {
            if matches!(
                scope,
                ConversationScope::Mailbox { .. } | ConversationScope::Folder { .. }
            ) {
                return Err(CommandError::SourceUnavailable);
            }
            continue;
        };
        if completeness(coverage) < completeness(lowest) {
            lowest = coverage;
        }
    }
    Ok(lowest)
}

fn completeness(coverage: SyncCoverage) -> u8 {
    match coverage {
        SyncCoverage::NotStarted => 0,
        SyncCoverage::RecentHeaders => 1,
        SyncCoverage::History => 2,
        SyncCoverage::Complete => 3,
    }
}

/// Encodes an engine cursor as `<arrival time>.<account id>.<message id>`. Unlike a
/// message page's cursor it names the account, because a unified list mixes them.
fn encode_cursor(cursor: hotkey_engine::PageCursor) -> String {
    format!(
        "{}.{}.{}",
        cursor.received_at, cursor.account_id.0, cursor.message_id.0
    )
}

fn decode_cursor(cursor: &str) -> Result<hotkey_engine::PageCursor, CommandError> {
    let mut parts = cursor.split('.');
    let (Some(received_at), Some(account_id), Some(message_id), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(CommandError::InvalidPage);
    };
    Ok(hotkey_engine::PageCursor {
        received_at: received_at.parse().map_err(|_| CommandError::InvalidPage)?,
        account_id: AccountId(account_id.parse().map_err(|_| CommandError::InvalidPage)?),
        message_id: MessageId(message_id.parse().map_err(|_| CommandError::InvalidPage)?),
    })
}

fn decode_position(position: PagePosition) -> Result<hotkey_engine::PagePosition, CommandError> {
    Ok(match position {
        PagePosition::Newest => hotkey_engine::PagePosition::Newest,
        PagePosition::OlderThan { cursor } => {
            hotkey_engine::PagePosition::OlderThan(decode_cursor(&cursor)?)
        }
        PagePosition::NewerThan { cursor } => {
            hotkey_engine::PagePosition::NewerThan(decode_cursor(&cursor)?)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mail::{INBOX, TRASH, engine_with_mail};

    fn inbox_request(account_id: u32, limit: u32) -> ConversationPageRequest {
        ConversationPageRequest {
            scope: ConversationScope::Mailbox {
                account_id,
                mailbox_id: None,
            },
            position: PagePosition::Newest,
            limit,
            unread_only: false,
        }
    }

    fn unified_request(limit: u32) -> ConversationPageRequest {
        ConversationPageRequest {
            scope: ConversationScope::UnifiedInbox,
            ..inbox_request(0, limit)
        }
    }

    #[tokio::test]
    async fn a_list_refuses_oversized_pages_and_unknown_accounts()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 1)]).await?;

        assert!(matches!(
            query_conversation_page(&mail.engine, inbox_request(1, 101)).await,
            Err(CommandError::InvalidPage)
        ));
        assert!(matches!(
            query_conversation_page(&mail.engine, inbox_request(99, 10)).await,
            Err(CommandError::UnknownAccount)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn the_unread_filter_changes_the_pages_total_not_just_its_rows()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 5)]).await?;
        let mark_read = hotkey_engine::Command {
            target: hotkey_engine::MessageTarget {
                account_id: AccountId(1),
                message_id: MessageId(1),
            },
            change: hotkey_engine::Change::SetUnread(false),
        };
        assert!(matches!(
            mail.engine.execute(mark_read).await?,
            hotkey_engine::Outcome::Recorded { .. }
        ));

        let unread = query_conversation_page(
            &mail.engine,
            ConversationPageRequest {
                unread_only: true,
                ..inbox_request(1, 3)
            },
        )
        .await
        .map_err(|_| "the unread page")?;

        assert_eq!((unread.total, unread.conversations.len()), (4, 3));
        assert!(
            unread
                .conversations
                .iter()
                .all(|conversation| conversation.unread_count > 0)
        );
        assert!(unread.older.is_some());
        Ok(())
    }

    #[tokio::test]
    async fn the_reader_reads_one_thread_and_unknown_ones_fail_safely()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2)]).await?;
        let thread_id = inbox_thread_ids(&mail.engine, 1).await?[0];
        let read = |thread_id| {
            read_thread(
                &mail.engine,
                ThreadRequest {
                    account_id: 1,
                    thread_id,
                },
            )
        };

        let found = serde_json::to_value(read(thread_id).await.map_err(|_| "the thread")?)?;
        assert_eq!(found.as_array().map(Vec::len), Some(1));
        assert_eq!(found[0]["subject"], "Subject 1");
        assert_eq!(found[0]["body"], "Synthetic body");
        assert_eq!(found[0]["bodyComplete"], true);

        assert!(matches!(
            read(999).await,
            Err(CommandError::MessageNotFound)
        ));
        Ok(())
    }

    /// Adds a nested label, a virtual-parent pair and the Social category to account 1,
    /// each holding one message, on top of the seeded Inbox mail. Returns their mailboxes.
    async fn add_folders(
        engine: &Engine,
    ) -> Result<(MailboxId, MailboxId), Box<dyn std::error::Error>> {
        let ids = engine
            .add_mailboxes(
                AccountId(1),
                &[
                    hotkey_engine::NewMailbox {
                        name: "Clients/Acme".into(),
                        provider_ref: Some("Label_acme".into()),
                        ..hotkey_engine::NewMailbox::default()
                    },
                    hotkey_engine::NewMailbox {
                        name: "CATEGORY_SOCIAL".into(),
                        provider_ref: Some("CATEGORY_SOCIAL".into()),
                        kind: hotkey_engine::MailboxKind::Category(hotkey_engine::Category::Social),
                        ..hotkey_engine::NewMailbox::default()
                    },
                ],
            )
            .await?;
        let message = |index: i64, mailboxes: Vec<MailboxId>| hotkey_engine::NewMessage {
            received_at: index,
            sender: hotkey_engine::mime::Address {
                name: None,
                address: format!("sender{index}@example.test"),
            },
            subject: format!("Folder {index}"),
            body: "Synthetic body".into(),
            unread: true,
            mailboxes,
            provider_thread: None,
            location: None,
            rfc_message_id: None,
            reply_headers: hotkey_engine::ReplyHeaders::default(),
        };
        let (acme, social) = (ids[ids.len() - 2], ids[ids.len() - 1]);
        engine
            .add_messages(
                AccountId(1),
                &[
                    message(10, vec![acme]),
                    message(20, vec![INBOX, social]),
                    // Archived: it keeps the category but has left the Inbox.
                    message(30, vec![social]),
                ],
            )
            .await?;
        Ok((acme, social))
    }

    #[tokio::test]
    async fn folders_and_categories_list_through_their_own_scopes()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 1), (2, 1)]).await?;
        let engine = &mail.engine;
        let (acme, social) = add_folders(engine).await?;
        let page_of = |scope| ConversationPageRequest {
            scope,
            ..inbox_request(1, 10)
        };

        // `Clients` has no label of its own; its path still lists what is below it.
        let folder = query_conversation_page(
            engine,
            page_of(ConversationScope::Folder {
                account_id: 1,
                path: "Clients".into(),
            }),
        )
        .await
        .map_err(|_| "the virtual folder")?;
        let labelled = query_conversation_page(
            engine,
            page_of(ConversationScope::Mailbox {
                account_id: 1,
                mailbox_id: Some(acme.0),
            }),
        )
        .await
        .map_err(|_| "the label")?;
        assert_eq!(folder.total, 1);
        assert_eq!(labelled.total, 1);

        // Only the message still in the Inbox is in the category.
        let category = query_conversation_page(
            engine,
            page_of(ConversationScope::Mailbox {
                account_id: 1,
                mailbox_id: Some(social.0),
            }),
        )
        .await
        .map_err(|_| "the category")?;
        let merged = query_conversation_page(
            engine,
            page_of(ConversationScope::UnifiedCategory {
                category: MailboxCategory::Social,
            }),
        )
        .await
        .map_err(|_| "the merged category")?;
        assert_eq!(category.total, 1);
        assert_eq!(merged.total, 1);
        assert_eq!(merged.conversations[0].account_id, 1);

        let missing = query_conversation_page(
            engine,
            page_of(ConversationScope::Folder {
                account_id: 1,
                path: "Nowhere".into(),
            }),
        )
        .await;
        assert!(matches!(missing, Err(CommandError::MailboxNotFound)));
        Ok(())
    }

    #[tokio::test]
    async fn a_unified_role_merges_that_role_across_accounts()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 3), (2, 2)]).await?;
        let engine = &mail.engine;
        let by_role = |role| ConversationPageRequest {
            scope: ConversationScope::UnifiedRole { role },
            ..unified_request(10)
        };

        let inbox = query_conversation_page(engine, by_role(MailboxRole::Inbox))
            .await
            .map_err(|_| "the unified Inbox by role")?;
        let unified = query_conversation_page(engine, unified_request(10))
            .await
            .map_err(|_| "the unified Inbox")?;
        let trash = query_conversation_page(engine, by_role(MailboxRole::Trash))
            .await
            .map_err(|_| "the unified Trash")?;

        assert_eq!(inbox.total, 5);
        assert_eq!(inbox.total, unified.total);
        assert_eq!(trash.total, 0);
        assert!(trash.conversations.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn the_reminders_scope_lists_reminded_conversations_soonest_first()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 3), (2, 2)]).await?;
        let engine = &mail.engine;
        let reminders = |unread_only| ConversationPageRequest {
            scope: ConversationScope::Reminders,
            unread_only,
            ..unified_request(10)
        };
        let listed = query_conversation_page(engine, unified_request(10))
            .await
            .map_err(|_| "the unified Inbox")?;
        let later = &listed.conversations[0];
        let sooner = &listed.conversations[1];
        engine
            .set_reminder(
                AccountId(later.account_id),
                hotkey_engine::ThreadId(later.latest.thread_id),
                9_000,
                0,
            )
            .await?;
        engine
            .set_reminder(
                AccountId(sooner.account_id),
                hotkey_engine::ThreadId(sooner.latest.thread_id),
                2_000,
                0,
            )
            .await?;

        let page = query_conversation_page(engine, reminders(false))
            .await
            .map_err(|_| "the reminders")?;

        assert_eq!(page.total, 2);
        let row = |listed: &Conversation| (listed.account_id, listed.latest.thread_id);
        assert_eq!(row(&page.conversations[0]), row(sooner));
        assert_eq!(row(&page.conversations[1]), row(later));
        assert!(page.older.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn a_unified_role_covers_only_the_accounts_that_have_it()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 1), (2, 1)]).await?;
        let engine = &mail.engine;
        let by_role = |role| ConversationPageRequest {
            scope: ConversationScope::UnifiedRole { role },
            ..unified_request(10)
        };

        // The seeded accounts have an Inbox but no Sent mailbox and nothing synchronized, so
        // the Inbox list is incomplete while a list of a role nobody has covers nothing.
        let inbox = query_conversation_page(engine, by_role(MailboxRole::Inbox))
            .await
            .map_err(|_| "the unified Inbox by role")?;
        let sent = query_conversation_page(engine, by_role(MailboxRole::Sent))
            .await
            .map_err(|_| "the unified Sent")?;

        assert!(!matches!(inbox.coverage, MailCoverage::Complete));
        assert!(matches!(sent.coverage, MailCoverage::Complete));
        Ok(())
    }

    #[tokio::test]
    async fn a_unified_page_carries_each_rows_account_and_pages_by_cursor()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 3), (2, 3)]).await?;
        let engine = &mail.engine;

        let first = query_conversation_page(engine, unified_request(4))
            .await
            .map_err(|_| "the first page")?;

        assert_eq!(first.total, 6);
        assert_eq!(first.conversations.len(), 4);
        let accounts: Vec<u32> = first.conversations.iter().map(|c| c.account_id).collect();
        assert!(accounts.contains(&1) && accounts.contains(&2));
        assert!(first.conversations.iter().all(|c| c.message_count == 1));
        let cursor = first.older.ok_or("an older page")?;
        let second = query_conversation_page(
            engine,
            ConversationPageRequest {
                position: PagePosition::OlderThan { cursor },
                ..unified_request(4)
            },
        )
        .await
        .map_err(|_| "the second page")?;
        assert_eq!(second.conversations.len(), 2);
        assert_eq!(second.older, None);
        Ok(())
    }

    #[tokio::test]
    async fn a_mailbox_list_rejects_foreign_cursors_and_unknown_mailboxes()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2), (2, 2)]).await?;
        let engine = &mail.engine;
        let unified = query_conversation_page(engine, unified_request(1))
            .await
            .map_err(|_| "the unified page")?;
        let cursor = unified.older.ok_or("an older page")?;

        let foreign = query_conversation_page(
            engine,
            ConversationPageRequest {
                position: PagePosition::OlderThan {
                    cursor: cursor.replace(".2.", ".9."),
                },
                ..inbox_request(1, 10)
            },
        )
        .await;
        assert!(matches!(foreign, Err(CommandError::InvalidPage)));
        for malformed in ["", "1.2", "1.2.3.4", "x.1.1", "1.-1.1", "1.1.4294967296"] {
            let result = query_conversation_page(
                engine,
                ConversationPageRequest {
                    position: PagePosition::NewerThan {
                        cursor: malformed.into(),
                    },
                    ..unified_request(10)
                },
            )
            .await;
            assert!(
                matches!(result, Err(CommandError::InvalidPage)),
                "{malformed:?} must be rejected"
            );
        }
        let unknown = query_conversation_page(
            engine,
            ConversationPageRequest {
                scope: ConversationScope::Mailbox {
                    account_id: 1,
                    mailbox_id: Some(999),
                },
                ..inbox_request(1, 10)
            },
        )
        .await;
        assert!(matches!(unknown, Err(CommandError::MailboxNotFound)));
        let trash = query_conversation_page(
            engine,
            ConversationPageRequest {
                scope: ConversationScope::Mailbox {
                    account_id: 1,
                    mailbox_id: Some(TRASH.0),
                },
                ..inbox_request(1, 10)
            },
        )
        .await
        .map_err(|_| "the trash list")?;
        assert_eq!(trash.total, 0);
        Ok(())
    }

    #[tokio::test]
    async fn organizing_a_thread_returns_one_undo_per_recorded_operation()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2)]).await?;
        let engine = &mail.engine;
        let page = query_conversation_page(engine, inbox_request(1, 10))
            .await
            .map_err(|_| "the inbox list")?;
        let thread_id = page.conversations[0].latest.thread_id;

        let outcome = organize_whole_thread(
            engine,
            OrganizeThreadRequest {
                account_id: 1,
                thread_id,
                change: Change::Move {
                    folder: crate::organize::Folder::Archive,
                },
            },
        )
        .await
        .map_err(|_| "archiving the thread")?;

        let OrganizeThreadOutcome::Recorded { undo } = outcome else {
            panic!("archiving an Inbox thread must record a change");
        };
        assert_eq!(undo.len(), 1);
        let remaining = query_conversation_page(engine, inbox_request(1, 10))
            .await
            .map_err(|_| "the inbox list")?;
        assert_eq!(remaining.total, 1);
        assert!(matches!(
            organize_whole_thread(
                engine,
                OrganizeThreadRequest {
                    account_id: 1,
                    thread_id: 999,
                    change: Change::SetUnread { unread: false },
                },
            )
            .await,
            Err(CommandError::MessageNotFound)
        ));
        Ok(())
    }

    async fn inbox_thread_ids(
        engine: &Engine,
        account_id: u32,
    ) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
        let page = query_conversation_page(engine, inbox_request(account_id, 10))
            .await
            .map_err(|_| "the inbox list")?;
        Ok(page
            .conversations
            .iter()
            .map(|conversation| conversation.latest.thread_id)
            .collect())
    }

    fn archive_threads(account_id: u32, thread_ids: &[u32]) -> OrganizeThreadsRequest {
        OrganizeThreadsRequest {
            threads: thread_ids
                .iter()
                .map(|&thread_id| ThreadRequest {
                    account_id,
                    thread_id,
                })
                .collect(),
            change: Change::Move {
                folder: crate::organize::Folder::Archive,
            },
        }
    }

    #[tokio::test]
    async fn organizing_many_threads_records_each_and_returns_every_undo()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 3)]).await?;
        let engine = &mail.engine;
        let threads = inbox_thread_ids(engine, 1).await?;

        let outcome = organize_many_threads(engine, archive_threads(1, &threads[..2]))
            .await
            .map_err(|_| "archiving the batch")?;

        assert_eq!(outcome.undo.len(), 2);
        assert!(outcome.failed.is_empty());
        assert_eq!(inbox_thread_ids(engine, 1).await?.len(), 1);
        for undo in outcome.undo {
            let undone = engine
                .execute(undo.try_into().map_err(|_| "parsing the undo")?)
                .await?;
            assert_eq!(undone, hotkey_engine::Outcome::Undone);
        }
        assert_eq!(inbox_thread_ids(engine, 1).await?.len(), 3);
        Ok(())
    }

    #[tokio::test]
    async fn a_thread_that_fails_does_not_stop_the_rest_of_the_batch()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2)]).await?;
        let engine = &mail.engine;
        let threads = inbox_thread_ids(engine, 1).await?;
        let batch = archive_threads(1, &[999, threads[0], threads[0]]);

        let outcome = organize_many_threads(engine, batch)
            .await
            .map_err(|_| "archiving the batch")?;

        assert_eq!(outcome.undo.len(), 1);
        assert_eq!(outcome.failed.len(), 1);
        assert_eq!(outcome.failed[0].thread_id, 999);
        assert!(matches!(
            outcome.failed[0].error,
            CommandError::MessageNotFound
        ));
        assert_eq!(inbox_thread_ids(engine, 1).await?.len(), 1);
        Ok(())
    }

    #[tokio::test]
    async fn a_batch_outside_the_accepted_limits_is_refused()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 1)]).await?;
        let engine = &mail.engine;
        let oversized: Vec<u32> = (0..=MAX_BATCH_THREADS as u32).collect();

        assert!(matches!(
            organize_many_threads(engine, archive_threads(1, &[])).await,
            Err(CommandError::InvalidBatch)
        ));
        assert!(matches!(
            organize_many_threads(engine, archive_threads(1, &oversized)).await,
            Err(CommandError::InvalidBatch)
        ));
        let undo = OrganizeThreadsRequest {
            change: Change::Undo {
                operation_id: String::new(),
            },
            ..archive_threads(1, &[1])
        };
        assert!(matches!(
            organize_many_threads(engine, undo).await,
            Err(CommandError::InvalidBatch)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn unread_counts_list_mailboxes_with_unread_conversations()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 3)]).await?;

        let counts = mail.engine.unread_counts(AccountId(1)).await?;

        assert_eq!(counts.len(), 1);
        assert_eq!(counts[0].mailbox, INBOX);
        assert_eq!(counts[0].conversations, 3);
        Ok(())
    }

    #[test]
    fn scopes_use_the_documented_wire_format() -> Result<(), serde_json::Error> {
        let unified: ConversationScope = serde_json::from_str(r#"{"kind":"unifiedInbox"}"#)?;
        assert_eq!(unified, ConversationScope::UnifiedInbox);
        let by_role: ConversationScope =
            serde_json::from_str(r#"{"kind":"unifiedRole","role":"sent"}"#)?;
        assert_eq!(
            by_role,
            ConversationScope::UnifiedRole {
                role: MailboxRole::Sent
            }
        );
        let mailbox: ConversationScope =
            serde_json::from_str(r#"{"kind":"mailbox","accountId":2,"mailboxId":null}"#)?;
        assert_eq!(
            mailbox,
            ConversationScope::Mailbox {
                account_id: 2,
                mailbox_id: None
            }
        );
        Ok(())
    }

    #[test]
    fn cursors_round_trip_with_their_account() {
        let cursor = hotkey_engine::PageCursor {
            received_at: -5,
            account_id: AccountId(3),
            message_id: MessageId(42),
        };
        assert!(matches!(decode_cursor(&encode_cursor(cursor)), Ok(decoded) if decoded == cursor));
    }
}
