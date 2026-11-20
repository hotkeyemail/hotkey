//! Attachments: what a message lists, fetching their bytes on demand, keeping them
//! offline, and the account's file store (docs/email-engine-design.md,
//! "Attachments and raw files").
//!
//! - Metadata comes from the message's structure when its body downloads.
//! - Bytes are fetched when the person asks (a foreground request, so they do not
//!   wait behind history). A message whose raw copy is stored serves its attachments
//!   from that copy without the provider.
//! - Downloaded bytes are files named by their content. Unpinned downloads are
//!   evicted least recently used under a size budget; files kept offline, attached
//!   to a draft or part of an unsent message never are.
mod draft;
mod received;

use crate::store::AttachmentRow;
use crate::{AccountId, Engine, Error, MessageId};
pub(crate) use draft::{LoadedAttachment, load};

/// The largest attachment the engine downloads, stores or attaches. Fetching holds
/// the bytes in memory once (and the adapter's encoded form briefly), so this bounds
/// the memory one attachment can take.
pub const MAX_ATTACHMENT_BYTES: u64 = 64 * 1024 * 1024;
/// The default size budget for downloaded attachments that may be evicted.
pub const DEFAULT_ATTACHMENT_CACHE_BYTES: u64 = 1024 * 1024 * 1024;

pub use draft::{
    AttachmentSource, DraftAttachment, DraftAttachmentId, MAX_DRAFT_ATTACHMENT_BYTES,
    MAX_DRAFT_ATTACHMENT_COUNT, MAX_DRAFT_ATTACHMENTS_TOTAL_BYTES,
};

/// An attachment's identity, scoped to its account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AttachmentId(pub i64);

/// One attachment of a message. The names come from the sender: no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Attachment {
    pub id: AttachmentId,
    pub message: MessageId,
    pub file_name: String,
    /// `type/subtype`, lower case.
    pub content_type: String,
    /// The decoded size in bytes.
    pub size: u64,
    /// Shown inside the message (an embedded image) rather than offered as a file.
    pub inline: bool,
    /// The `Content-ID` without angle brackets, which the message body names an
    /// embedded image by.
    pub content_id: Option<String>,
    /// The bytes are stored as a file on this device.
    pub downloaded: bool,
    /// The person asked to keep the bytes on this device: they are never evicted.
    pub keep_offline: bool,
    /// Opening needs no network: the bytes are stored, or inside the message's raw
    /// copy.
    pub available_offline: bool,
}

impl Attachment {
    fn from_row(row: AttachmentRow) -> Result<Self, Error> {
        Ok(Self {
            id: AttachmentId(row.attachment_id),
            message: MessageId(
                u32::try_from(row.message_id).map_err(|_| Error::SourceUnavailable)?,
            ),
            file_name: row.file_name,
            content_type: row.content_type,
            size: u64::try_from(row.size).map_err(|_| Error::SourceUnavailable)?,
            inline: row.inline != 0,
            content_id: row.content_id,
            downloaded: row.downloaded,
            keep_offline: row.keep_offline,
            available_offline: row.downloaded || row.in_raw_copy,
        })
    }
}

/// What an eviction removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvictionReport {
    pub files: u32,
    pub bytes: u64,
}

/// What the startup sweep repaired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SweepSummary {
    /// Files on disk that nothing referred to, deleted: a write that was interrupted
    /// before it was recorded.
    pub orphan_files: u32,
    /// Attachments whose file was missing or damaged; they download again when
    /// wanted.
    pub forgotten_downloads: u32,
}

impl Engine {
    /// One attachment of a message.
    ///
    /// # Errors
    /// `AttachmentNotFound`; `UnknownAccount`; `ReadUnavailable`; `SourceUnavailable`.
    pub async fn attachment(
        &self,
        account: AccountId,
        attachment: AttachmentId,
    ) -> Result<Attachment, Error> {
        let store = self.readable(account)?;
        let row = store
            .attachment_row(attachment.0)
            .await?
            .ok_or(Error::AttachmentNotFound)?;
        Attachment::from_row(row)
    }

    /// The message's attachments in the order they appear in it. A message whose
    /// body has not downloaded lists none yet.
    ///
    /// # Errors
    /// `MessageNotFound`; `UnknownAccount`; `ReadUnavailable`; `SourceUnavailable`.
    pub async fn attachments(
        &self,
        account: AccountId,
        message: MessageId,
    ) -> Result<Vec<Attachment>, Error> {
        let store = self.readable(account)?;
        let rows = store.message_attachments(message).await?;
        if rows.is_empty() && !store.message_exists(message).await? {
            return Err(Error::MessageNotFound);
        }
        rows.into_iter().map(Attachment::from_row).collect()
    }
}
