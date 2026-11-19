//! The attachments a message lists, as a reader shows them.
//!
//! Metadata comes from the message's structure when it is downloaded. Fetching the
//! bytes, keeping them offline and the file store come with later changes.
use crate::store::AttachmentRow;
use crate::{AccountId, Engine, Error, MessageId};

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
        })
    }
}

impl Engine {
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
        if rows.is_empty() && store.message(message).await?.is_none() {
            return Err(Error::MessageNotFound);
        }
        rows.into_iter().map(Attachment::from_row).collect()
    }
}
