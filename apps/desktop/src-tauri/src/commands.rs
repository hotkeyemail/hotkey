use std::sync::Arc;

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

/// A list row. It never carries the body: the reader asks for the whole thread.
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
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CommandError {
    InvalidPage,
    /// A search request outside the accepted limits.
    InvalidSearch,
    /// A reminder time that is not a number of milliseconds.
    InvalidReminder,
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
}
