//! The raw copy of downloaded messages and the attachments each lists.
use sqlx::Connection;

use super::{AccountStore, StoreError, WriteTransaction, id_from_column, open_writer};
use crate::mime::AttachmentInfo;
use crate::raw_mime::{self, CompressedRaw, RawCopy};
use crate::{Error, MessageId, NewMessage};

/// What a download adds to a message besides its text: the raw copy and the
/// attachments the message lists.
pub(crate) struct Download<'a> {
    pub raw: &'a RawCopy,
    pub attachments: &'a [AttachmentInfo],
    pub invite: Option<&'a crate::mime::CalendarInvite>,
}

/// A stored attachment's row.
pub(crate) struct AttachmentRow {
    pub attachment_id: i64,
    pub message_id: i64,
    pub file_name: String,
    pub content_type: String,
    pub size: i64,
    pub content_id: Option<String>,
    pub inline: i64,
    /// The bytes are stored as a file on this device.
    pub downloaded: bool,
    pub keep_offline: bool,
    /// The message's raw copy holds the bytes, so they are available without the
    /// provider.
    pub in_raw_copy: bool,
}

/// What reading a message's raw copy found.
pub(crate) enum RawRead {
    /// No such message.
    NoMessage,
    /// The message has no complete raw copy (too large, headers only, or stored
    /// before raw copies were kept).
    Partial,
    /// The stored copy cannot be expanded: it is damaged.
    Damaged,
    Bytes(Vec<u8>),
}

/// Records a download's raw copy and attachments for `message_id`.
pub(super) async fn save_download(
    transaction: &mut WriteTransaction<'_>,
    message_id: i64,
    download: &Download<'_>,
) -> Result<(), StoreError> {
    save_raw(transaction, message_id, download.raw).await?;
    super::invites::record(transaction, message_id, download.invite).await?;
    for attachment in download.attachments {
        let part = i64::from(attachment.part);
        let size = i64::try_from(attachment.size).map_err(|_| StoreError::Corrupt)?;
        let inline = i64::from(attachment.inline);
        sqlx::query!(
            "INSERT INTO message_attachments
                 (message_id, part, file_name, content_type, size, content_id, inline)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (message_id, part) DO UPDATE SET
                 file_name = excluded.file_name, content_type = excluded.content_type,
                 size = excluded.size, content_id = excluded.content_id,
                 inline = excluded.inline",
            message_id,
            part,
            attachment.file_name,
            attachment.content_type,
            size,
            attachment.content_id,
            inline
        )
        .execute(&mut **transaction)
        .await?;
    }
    Ok(())
}

async fn save_raw(
    transaction: &mut WriteTransaction<'_>,
    message_id: i64,
    raw: &RawCopy,
) -> Result<(), StoreError> {
    match raw {
        RawCopy::Stored(CompressedRaw { bytes, raw_size }) => {
            let raw_size = i64::try_from(*raw_size).map_err(|_| StoreError::Corrupt)?;
            sqlx::query!(
                "INSERT INTO message_raw (message_id, encoding, raw_size, data)
                 VALUES (?, ?, ?, ?)
                 ON CONFLICT (message_id) DO UPDATE SET
                     encoding = excluded.encoding, raw_size = excluded.raw_size,
                     data = excluded.data",
                message_id,
                raw_mime::ENCODING,
                raw_size,
                bytes
            )
            .execute(&mut **transaction)
            .await?;
            sqlx::query!(
                "UPDATE messages SET raw_partial = 0 WHERE message_id = ?",
                message_id
            )
            .execute(&mut **transaction)
            .await?;
        }
        RawCopy::Partial => {
            sqlx::query!("DELETE FROM message_raw WHERE message_id = ?", message_id)
                .execute(&mut **transaction)
                .await?;
            sqlx::query!(
                "UPDATE messages SET raw_partial = 1 WHERE message_id = ?",
                message_id
            )
            .execute(&mut **transaction)
            .await?;
        }
    }
    Ok(())
}

/// Removes what [`save_download`] stored, for a message that is being deleted.
pub(super) async fn delete_for_message(
    transaction: &mut WriteTransaction<'_>,
    message_id: i64,
) -> Result<(), StoreError> {
    sqlx::query!("DELETE FROM message_raw WHERE message_id = ?", message_id)
        .execute(&mut **transaction)
        .await?;
    sqlx::query!(
        "DELETE FROM message_attachments WHERE message_id = ?",
        message_id
    )
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

impl AccountStore {
    /// Stores a message downloaded whole together with its raw copy and attachments,
    /// in one transaction. A message whose location is already stored keeps its
    /// content, raw copy and state.
    pub(crate) async fn add_downloaded(
        &self,
        message: &NewMessage,
        download: &Download<'_>,
    ) -> Result<MessageId, Error> {
        self.store_downloaded(message, download, false).await
    }

    pub(crate) async fn add_incoming(
        &self,
        message: &NewMessage,
        download: &Download<'_>,
    ) -> Result<MessageId, Error> {
        self.store_downloaded(message, download, true).await
    }

    async fn store_downloaded(
        &self,
        message: &NewMessage,
        download: &Download<'_>,
        incoming: bool,
    ) -> Result<MessageId, Error> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let known = match &message.location {
            Some(location) => sqlx::query_scalar!(
                "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
                location.scope,
                location.reference
            )
            .fetch_optional(&mut *transaction)
            .await?
            .is_some(),
            None => false,
        };
        let id = super::messages::add_message(
            &mut transaction,
            message,
            super::messages::BodyState::Complete,
        )
        .await?;
        if !known {
            save_download(&mut transaction, id, download).await?;
            if incoming {
                super::incoming_alerts::record(&mut transaction, id).await?;
            }
        }
        transaction.commit().await?;
        self.notify_change();
        Ok(MessageId(id_from_column(id)?))
    }

    /// The message's raw copy, expanded. At most the stored raw size, which was
    /// bounded when it was written.
    pub(crate) async fn raw_message(&self, id: MessageId) -> Result<RawRead, StoreError> {
        let message_id = i64::from(id.0);
        let exists = sqlx::query_scalar!(
            "SELECT message_id FROM messages WHERE message_id = ?",
            message_id
        )
        .fetch_optional(&self.readers)
        .await?;
        if exists.is_none() {
            return Ok(RawRead::NoMessage);
        }
        let row = sqlx::query!(
            "SELECT raw_size, data FROM message_raw WHERE message_id = ?",
            message_id
        )
        .fetch_optional(&self.readers)
        .await?;
        let Some(row) = row else {
            return Ok(RawRead::Partial);
        };
        let raw_size = usize::try_from(row.raw_size).map_err(|_| StoreError::Corrupt)?;
        // Expanding is CPU work proportional to the message: keep it off the reactor.
        let expanded = tokio::task::spawn_blocking(move || raw_mime::expand(&row.data, raw_size))
            .await
            .map_err(|_| StoreError::Unavailable)?;
        Ok(expanded.map_or(RawRead::Damaged, RawRead::Bytes))
    }

    /// Stores a complete raw copy for a message that had only parsed fields.
    pub(crate) async fn complete_raw(
        &self,
        id: MessageId,
        raw: &RawCopy,
    ) -> Result<(), StoreError> {
        let message_id = i64::from(id.0);
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        save_raw(&mut transaction, message_id, raw).await?;
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }

    /// One attachment, or `None` when there is no such attachment.
    pub(crate) async fn attachment_row(
        &self,
        attachment_id: i64,
    ) -> Result<Option<AttachmentRow>, StoreError> {
        Ok(sqlx::query_as!(
            AttachmentRow,
            r#"SELECT attachment.attachment_id AS "attachment_id!", attachment.message_id,
                      attachment.file_name, attachment.content_type, attachment.size,
                      attachment.content_id, attachment.inline,
                      (attachment.file_hash IS NOT NULL) AS "downloaded!: bool",
                      (attachment.keep_offline <> 0) AS "keep_offline!: bool",
                      (messages.raw_partial = 0) AS "in_raw_copy!: bool"
               FROM message_attachments AS attachment
               JOIN messages ON messages.message_id = attachment.message_id
               WHERE attachment.attachment_id = ?"#,
            attachment_id
        )
        .fetch_optional(&self.readers)
        .await?)
    }

    /// The message's attachments, in part order.
    pub(crate) async fn message_attachments(
        &self,
        id: MessageId,
    ) -> Result<Vec<AttachmentRow>, StoreError> {
        let message_id = i64::from(id.0);
        Ok(sqlx::query_as!(
            AttachmentRow,
            r#"SELECT attachment.attachment_id AS "attachment_id!", attachment.message_id,
                      attachment.file_name, attachment.content_type, attachment.size,
                      attachment.content_id, attachment.inline,
                      (attachment.file_hash IS NOT NULL) AS "downloaded!: bool",
                      (attachment.keep_offline <> 0) AS "keep_offline!: bool",
                      (messages.raw_partial = 0) AS "in_raw_copy!: bool"
               FROM message_attachments AS attachment
               JOIN messages ON messages.message_id = attachment.message_id
               WHERE attachment.message_id = ? ORDER BY attachment.part"#,
            message_id
        )
        .fetch_all(&self.readers)
        .await?)
    }
}
