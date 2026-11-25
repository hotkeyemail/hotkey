use std::sync::Arc;

use hotkey_engine::{AccountId, Engine, MessageId, PageRequest};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    id: u32,
    label: String,
    provider_label: String,
    can_read_inbox: bool,
    can_organize: bool,
    /// A message can carry several labels at once, and can be starred or labelled.
    /// Folder providers keep each message in exactly one folder.
    supports_stars: bool,
    /// Why the account's mail cannot be read or saved, when its database could not
    /// be opened (a failed migration above all). `null` when it works.
    storage_issue: Option<crate::storage_events::StorageIssue>,
    /// The person's name, color and icon for the account.
    appearance: crate::account_management::AccountAppearance,
}

/// Which page to read. Cursors are opaque strings that Rust returned with an
/// earlier page of the same account; the frontend never builds or parses them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum PagePosition {
    Newest,
    /// The next page: messages older than the cursor.
    OlderThan {
        cursor: String,
    },
    /// The previous page: messages newer than the cursor.
    NewerThan {
        cursor: String,
    },
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InboxRequest {
    account_id: u32,
    position: PagePosition,
    limit: u32,
    /// List only unread messages; the page's total then counts only those.
    unread_only: bool,
}

/// One mailbox of a message: who sent it, or who it went to. Personal data: no
/// `Debug`.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EmailAddress {
    /// The display name, when the sender gave one.
    name: Option<String>,
    /// Empty only for a message with no readable sender.
    address: String,
}

impl From<hotkey_engine::mime::Address> for EmailAddress {
    fn from(address: hotkey_engine::mime::Address) -> Self {
        Self {
            name: address.name,
            address: address.address,
        }
    }
}

/// A list row. It never carries the body: the reader asks for one message by ID.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub(crate) id: u32,
    /// The conversation the message belongs to, within its account.
    pub(crate) thread_id: u32,
    sender: EmailAddress,
    subject: String,
    /// A short plain-text preview of the body; empty until the body downloads.
    snippet: String,
    body_complete: bool,
    /// Unix milliseconds, carried as a string to preserve the engine's integer.
    received_at: String,
    unread: bool,
    pub(crate) starred: bool,
    /// Every mailbox the message is in, including its folder, Starred and labels.
    pub(crate) mailbox_ids: Vec<u32>,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum MailCoverage {
    NotStarted,
    RecentHeaders,
    History,
    Complete,
}

impl From<hotkey_engine::SyncCoverage> for MailCoverage {
    fn from(coverage: hotkey_engine::SyncCoverage) -> Self {
        match coverage {
            hotkey_engine::SyncCoverage::NotStarted => Self::NotStarted,
            hotkey_engine::SyncCoverage::RecentHeaders => Self::RecentHeaders,
            hotkey_engine::SyncCoverage::History => Self::History,
            hotkey_engine::SyncCoverage::Complete => Self::Complete,
        }
    }
}

#[derive(Serialize, Type)]
pub struct Page {
    pub(crate) messages: Vec<Message>,
    pub(crate) total: u32,
    coverage: MailCoverage,
    /// The cursor for the next (older) page; `null` on the last page.
    older: Option<String>,
    /// The cursor for the previous (newer) page; `null` on the first page.
    newer: Option<String>,
}

/// Encodes an engine cursor as `<arrival time>.<message id>`. The account is not
/// included: a cursor is only ever used with the account it came from.
fn encode_cursor(cursor: hotkey_engine::PageCursor) -> String {
    format!("{}.{}", cursor.received_at, cursor.message_id.0)
}

/// Parses a cursor from [`encode_cursor`] within `account`.
fn decode_cursor(
    cursor: &str,
    account: AccountId,
) -> Result<hotkey_engine::PageCursor, CommandError> {
    let (received_at, message_id) = cursor.split_once('.').ok_or(CommandError::InvalidPage)?;
    let received_at = received_at
        .parse::<i64>()
        .map_err(|_| CommandError::InvalidPage)?;
    let message_id = message_id
        .parse::<u32>()
        .map_err(|_| CommandError::InvalidPage)?;
    Ok(hotkey_engine::PageCursor {
        received_at,
        account_id: account,
        message_id: MessageId(message_id),
    })
}

impl PagePosition {
    /// The engine position. Cursors are always within the requested account.
    pub(crate) fn into_engine(
        self,
        account: AccountId,
    ) -> Result<hotkey_engine::PagePosition, CommandError> {
        Ok(match self {
            Self::Newest => hotkey_engine::PagePosition::Newest,
            Self::OlderThan { cursor } => {
                hotkey_engine::PagePosition::OlderThan(decode_cursor(&cursor, account)?)
            }
            Self::NewerThan { cursor } => {
                hotkey_engine::PagePosition::NewerThan(decode_cursor(&cursor, account)?)
            }
        })
    }
}

#[derive(Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CommandError {
    InvalidPage,
    /// A search request outside the accepted limits.
    InvalidSearch,
    /// A batch change that is empty, too large or not a change a batch can carry.
    InvalidBatch,
    UnknownAccount,
    ReadUnavailable,
    MessageNotFound,
    MailboxNotFound,
    SourceUnavailable,
    OrganizeUnavailable,
    OperationUnavailable,
    OperationInProgress,
    InvalidRecipients,
    SendUnavailable,
    MessageTooLarge,
    /// The provider could not be reached for a change that cannot wait in the queue.
    ProviderUnreachable,
    /// A label name or label the provider or the engine will not accept.
    FolderRejected,
    /// The message has no complete raw copy to export.
    RawCopyUnavailable,
    AttachmentNotFound,
    /// The attachment is larger than the limit for one file.
    AttachmentTooLarge,
    /// The provider no longer has the message the attachment came with.
    AttachmentUnavailable,
    /// The attachment could not be stored on this device (the disk may be full).
    AttachmentStorageUnavailable,
    /// The file is a kind a system would run (an application or script), so Hotkey
    /// will not open it. It can still be downloaded.
    AttachmentNotOpenable,
}

impl From<hotkey_engine::Error> for CommandError {
    fn from(error: hotkey_engine::Error) -> Self {
        match error {
            hotkey_engine::Error::InvalidPage => Self::InvalidPage,
            hotkey_engine::Error::UnknownAccount => Self::UnknownAccount,
            hotkey_engine::Error::ReadUnavailable => Self::ReadUnavailable,
            hotkey_engine::Error::MessageNotFound => Self::MessageNotFound,
            hotkey_engine::Error::MailboxNotFound => Self::MailboxNotFound,
            hotkey_engine::Error::SourceUnavailable => Self::SourceUnavailable,
            hotkey_engine::Error::OrganizeUnavailable => Self::OrganizeUnavailable,
            hotkey_engine::Error::OperationUnavailable => Self::OperationUnavailable,
            hotkey_engine::Error::OperationInProgress => Self::OperationInProgress,
            hotkey_engine::Error::InvalidRecipients => Self::InvalidRecipients,
            hotkey_engine::Error::SendUnavailable => Self::SendUnavailable,
            hotkey_engine::Error::MessageTooLarge => Self::MessageTooLarge,
            hotkey_engine::Error::ProviderUnavailable => Self::ProviderUnreachable,
            hotkey_engine::Error::FolderRejected => Self::FolderRejected,
            hotkey_engine::Error::RawCopyUnavailable => Self::RawCopyUnavailable,
            hotkey_engine::Error::AttachmentNotFound => Self::AttachmentNotFound,
            hotkey_engine::Error::AttachmentTooLarge => Self::AttachmentTooLarge,
            hotkey_engine::Error::AttachmentUnavailable => Self::AttachmentUnavailable,
            hotkey_engine::Error::AttachmentStorageUnavailable => {
                Self::AttachmentStorageUnavailable
            }
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn accounts(
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Vec<Account>, CommandError> {
    let engine = mail.engine();
    // Accounts come in the person's order. The hub lists every connected account, and the
    // engine opens exactly those, so an account without a presentation cannot occur; it is
    // skipped rather than invented.
    let presentations = mail.accounts().status().snapshot().presentations;
    let mut by_id: std::collections::BTreeMap<_, _> = engine
        .accounts()
        .into_iter()
        .map(|account| (account.id, account))
        .collect();
    Ok(presentations
        .iter()
        .filter_map(|presentation| {
            let account = by_id.remove(&presentation.id)?;
            Some(Account {
                id: account.id.0,
                label: account.label,
                provider_label: account.provider_label,
                can_read_inbox: account.capabilities.read_inbox,
                can_organize: account.capabilities.organize,
                supports_stars: account.capabilities.multi_membership,
                storage_issue: engine
                    .storage_problem(account.id)
                    .ok()
                    .flatten()
                    .map(Into::into),
                appearance: (&presentation.appearance).into(),
            })
        })
        .collect())
}

// A bounded page read from the account's local database; it starts no background
// work and never touches the network.
#[tauri::command]
#[specta::specta]
pub async fn inbox(
    request: InboxRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Page, CommandError> {
    let engine = mail.engine();
    query_inbox(engine, request).await
}

/// Requests an early poll from each running worker.
#[tauri::command]
#[specta::specta]
pub async fn request_mail_sync(
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    engine.sync_active_accounts().await;
    Ok(())
}

async fn query_inbox(engine: &Engine, request: InboxRequest) -> Result<Page, CommandError> {
    let account = AccountId(request.account_id);
    let position = request.position.into_engine(account)?;
    let page = engine
        .inbox(
            account,
            PageRequest::new(position, request.limit)?.unread_only(request.unread_only),
        )
        .await?;
    page_response(engine, account, page).await
}

/// The transport form of a page the engine read from any of the account's mailboxes.
pub(crate) async fn page_response(
    engine: &Engine,
    account: AccountId,
    page: hotkey_engine::Page,
) -> Result<Page, CommandError> {
    Ok(Page {
        total: page.total,
        coverage: engine.sync_coverage(account).await?.into(),
        older: page.older.map(encode_cursor),
        newer: page.newer.map(encode_cursor),
        messages: page.messages.into_iter().map(Message::from).collect(),
    })
}

impl From<hotkey_engine::MessageSummary> for Message {
    fn from(message: hotkey_engine::MessageSummary) -> Self {
        Self {
            id: message.id.0,
            thread_id: message.thread_id.0,
            sender: message.sender.into(),
            subject: message.subject,
            snippet: message.snippet,
            body_complete: message.body_complete,
            received_at: message.received_at.to_string(),
            unread: message.state.unread,
            starred: message.state.starred,
            mailbox_ids: message.mailboxes.iter().map(|mailbox| mailbox.0).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(account_id: u32, position: PagePosition, limit: u32) -> InboxRequest {
        InboxRequest {
            account_id,
            position,
            limit,
            unread_only: false,
        }
    }

    #[tokio::test]
    async fn ipc_requests_preserve_validation_and_account_routing()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 3), (2, 125)]).await?;
        let engine = &mail.engine;
        assert!(matches!(
            query_inbox(engine, request(1, PagePosition::Newest, 101)).await,
            Err(CommandError::InvalidPage)
        ));
        assert!(matches!(
            query_inbox(engine, request(99, PagePosition::Newest, 10)).await,
            Err(CommandError::UnknownAccount)
        ));

        let first = query_inbox(engine, request(2, PagePosition::Newest, 100))
            .await
            .map_err(|_| "the first page")?;
        assert_eq!((first.total, first.messages.len()), (125, 100));
        assert_eq!(first.newer, None);
        let cursor = first.older.ok_or("a second page")?;
        let second = query_inbox(engine, request(2, PagePosition::OlderThan { cursor }, 100))
            .await
            .map_err(|_| "the second page")?;
        assert_eq!(second.messages.len(), 25);
        assert_eq!(second.older, None);
        Ok(())
    }

    #[tokio::test]
    async fn the_unread_filter_changes_the_pages_total_not_just_its_rows()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 5)]).await?;
        let engine = &mail.engine;
        let mark_read = hotkey_engine::Command {
            target: hotkey_engine::MessageTarget {
                account_id: AccountId(1),
                message_id: MessageId(1),
            },
            change: hotkey_engine::Change::SetUnread(false),
        };
        assert!(matches!(
            engine.execute(mark_read).await?,
            hotkey_engine::Outcome::Recorded { .. }
        ));

        let unread = query_inbox(
            engine,
            InboxRequest {
                unread_only: true,
                ..request(1, PagePosition::Newest, 3)
            },
        )
        .await
        .map_err(|_| "the unread page")?;

        assert_eq!(unread.total, 4);
        assert_eq!(unread.messages.len(), 3);
        assert!(unread.messages.iter().all(|message| message.unread));
        assert!(unread.older.is_some());
        Ok(())
    }

    #[test]
    fn page_positions_use_the_documented_wire_format() -> Result<(), serde_json::Error> {
        let position: PagePosition =
            serde_json::from_str(r#"{"kind":"olderThan","cursor":"1700000000000.7"}"#)?;
        assert_eq!(
            position,
            PagePosition::OlderThan {
                cursor: "1700000000000.7".into()
            }
        );
        Ok(())
    }

    #[test]
    fn cursors_round_trip_and_malformed_ones_are_rejected() {
        let cursor = hotkey_engine::PageCursor {
            received_at: -5,
            account_id: AccountId(3),
            message_id: MessageId(42),
        };
        assert!(
            matches!(decode_cursor(&encode_cursor(cursor), AccountId(3)), Ok(decoded) if decoded == cursor)
        );
        for malformed in ["", "12", "1.5.6", "x.1", "1.-2", "1.4294967296"] {
            assert!(
                matches!(
                    decode_cursor(malformed, AccountId(3)),
                    Err(CommandError::InvalidPage)
                ),
                "{malformed:?} must be rejected"
            );
        }
    }
}
