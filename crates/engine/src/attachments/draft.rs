//! Files attached to drafts.
//!
//! A file is copied into the account's file store before the call returns, so
//! the person's original can be moved or deleted at once, and the draft keeps it
//! across a restart. A draft's files are never evicted. They go to the provider with
//! the draft, and a message sent from the draft carries them; undoing the send gives
//! them back to the draft.
use std::path::PathBuf;

use crate::mime::{self, ComposedAttachment};
use crate::store::{AccountStore, AttachedFile, FileFailure, FileSource, Link, StoreError};
use crate::sync::now_ms;
use crate::{AccountId, DraftId, Engine, Error};

/// The largest file one draft attachment may be.
pub const MAX_DRAFT_ATTACHMENT_BYTES: u64 = 25 * 1024 * 1024;
/// The most all attachments of one draft may add up to, which is also what a message
/// carries: providers refuse messages much larger than this.
pub const MAX_DRAFT_ATTACHMENTS_TOTAL_BYTES: u64 = 25 * 1024 * 1024;
/// The most files one draft may have.
pub const MAX_DRAFT_ATTACHMENT_COUNT: usize = 20;

/// A draft attachment's identity, scoped to its account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DraftAttachmentId(pub i64);

/// A file attached to a draft. The name is the person's own: no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct DraftAttachment {
    pub id: DraftAttachmentId,
    pub file_name: String,
    pub content_type: String,
    pub size: u64,
}

impl DraftAttachment {
    fn from_file(file: AttachedFile) -> Result<Self, Error> {
        Ok(Self {
            id: DraftAttachmentId(file.id),
            file_name: file.file_name,
            content_type: file.content_type,
            size: u64::try_from(file.size).map_err(|_| Error::SourceUnavailable)?,
        })
    }
}

/// Where the bytes of a file to attach come from.
pub enum AttachmentSource {
    /// Bytes the caller already holds (a file the interface read).
    Bytes(Vec<u8>),
    /// A file on this device, copied in chunks without holding it in memory.
    Path(PathBuf),
}

impl Engine {
    /// Copies a file into the account's storage and attaches it to the draft. The
    /// copy is durable before this returns. The name and type are cleaned (no path
    /// separators or control characters).
    ///
    /// # Errors
    /// `OperationUnavailable` when the draft is gone; `AttachmentTooLarge` when the
    /// file is over [`MAX_DRAFT_ATTACHMENT_BYTES`]; `MessageTooLarge` when it would
    /// take the draft over [`MAX_DRAFT_ATTACHMENTS_TOTAL_BYTES`] or
    /// [`MAX_DRAFT_ATTACHMENT_COUNT`]; `AttachmentStorageUnavailable` when the file
    /// cannot be read or the disk refuses it; `UnknownAccount`; `SourceUnavailable`.
    pub async fn add_draft_attachment(
        &self,
        account: AccountId,
        draft: DraftId,
        file_name: &str,
        content_type: &str,
        source: AttachmentSource,
    ) -> Result<DraftAttachment, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        if store.draft_record(draft.0).await?.is_none() {
            return Err(Error::OperationUnavailable);
        }
        let size = match &source {
            AttachmentSource::Bytes(bytes) => u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            AttachmentSource::Path(path) => {
                let path = path.clone();
                tokio::task::spawn_blocking(move || std::fs::metadata(path).map(|meta| meta.len()))
                    .await
                    .map_err(|_| Error::AttachmentStorageUnavailable)?
                    .map_err(|_| Error::AttachmentStorageUnavailable)?
            }
        };
        if size > MAX_DRAFT_ATTACHMENT_BYTES {
            return Err(Error::AttachmentTooLarge);
        }
        let existing = store.draft_files(draft.0).await?;
        let total: u64 = existing
            .iter()
            .map(|file| u64::try_from(file.size).unwrap_or(u64::MAX))
            .fold(size, u64::saturating_add);
        if total > MAX_DRAFT_ATTACHMENTS_TOTAL_BYTES || existing.len() >= MAX_DRAFT_ATTACHMENT_COUNT
        {
            return Err(Error::MessageTooLarge);
        }
        let file_name = mime::clean_file_name(file_name);
        let content_type = mime::clean_content_type(content_type);
        let stored = store
            .store_file(
                match source {
                    AttachmentSource::Bytes(bytes) => FileSource::Bytes(bytes),
                    AttachmentSource::Path(path) => FileSource::Path(path),
                },
                MAX_DRAFT_ATTACHMENT_BYTES,
                Link::Draft {
                    draft_id: draft.0,
                    file_name: &file_name,
                    content_type: &content_type,
                    edit: true,
                },
                now_ms(),
            )
            .await
            .map_err(|failure| match failure {
                FileFailure::TooLarge => Error::AttachmentTooLarge,
                FileFailure::Storage => Error::AttachmentStorageUnavailable,
                FileFailure::Gone => Error::OperationUnavailable,
            })?;
        self.draft_edited(account).await;
        store
            .draft_files(draft.0)
            .await?
            .into_iter()
            .rev()
            .find(|file| file.file_hash == stored.hash)
            .map(DraftAttachment::from_file)
            .ok_or(Error::OperationUnavailable)?
    }

    /// The files attached to the draft, in the order they were attached.
    ///
    /// # Errors
    /// `OperationUnavailable` when the draft is gone; `UnknownAccount`;
    /// `SourceUnavailable`.
    pub async fn draft_attachments(
        &self,
        account: AccountId,
        draft: DraftId,
    ) -> Result<Vec<DraftAttachment>, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        if store.draft_record(draft.0).await?.is_none() {
            return Err(Error::OperationUnavailable);
        }
        store
            .draft_files(draft.0)
            .await?
            .into_iter()
            .map(DraftAttachment::from_file)
            .collect()
    }

    /// Removes a file from the draft. The stored copy is deleted when nothing else
    /// uses it.
    ///
    /// # Errors
    /// `OperationUnavailable` when the draft or the attachment is gone;
    /// `UnknownAccount`; `SourceUnavailable`.
    pub async fn remove_draft_attachment(
        &self,
        account: AccountId,
        draft: DraftId,
        attachment: DraftAttachmentId,
    ) -> Result<(), Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        if !store
            .remove_draft_file(draft.0, attachment.0, true, now_ms())
            .await?
        {
            return Err(Error::OperationUnavailable);
        }
        // Nothing refers to the file any more unless another draft shares it.
        let _ = store
            .evict_to_budget(
                self.attachment_cache_limit
                    .load(std::sync::atomic::Ordering::Relaxed),
                None,
            )
            .await;
        self.draft_edited(account).await;
        Ok(())
    }
}

/// A draft's file read back, ready to be written into a message.
pub(crate) struct LoadedAttachment {
    pub file_name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

impl LoadedAttachment {
    pub(crate) fn composed(&self) -> ComposedAttachment<'_> {
        ComposedAttachment {
            file_name: &self.file_name,
            content_type: &self.content_type,
            bytes: &self.bytes,
        }
    }
}

/// Reads a draft's or queued message's files from the file store. Fails when one is
/// missing or damaged: a message must never go out without a file the person attached.
pub(crate) async fn load(
    store: &AccountStore,
    files: &[AttachedFile],
) -> Result<Vec<LoadedAttachment>, StoreError> {
    let mut loaded = Vec::with_capacity(files.len());
    for file in files {
        let size = u64::try_from(file.size).map_err(|_| StoreError::Corrupt)?;
        let bytes = store
            .read_file_bytes(&file.file_hash, size)
            .await?
            .ok_or(StoreError::Unavailable)?;
        loaded.push(LoadedAttachment {
            file_name: file.file_name.clone(),
            content_type: file.content_type.clone(),
            bytes,
        });
    }
    Ok(loaded)
}

/// Brings the attachments of the provider's copy of a draft (`raw`) into the local
/// draft, without counting it as a local edit. With `replace`, the draft's current
/// files are replaced by the provider's, unless they already match.
///
/// If a file cannot be stored the draft is marked edited so its own files are pushed
/// again instead of the provider's being lost silently.
pub(crate) async fn import_remote(
    store: &AccountStore,
    draft_id: i64,
    raw: &[u8],
    replace: bool,
    now: i64,
) -> Result<(), StoreError> {
    let remote = mime::parse(raw).attachments;
    let existing = if replace {
        store.draft_files(draft_id).await?
    } else {
        Vec::new()
    };
    let key = |name: &str, size: u64| (name.to_owned(), size);
    let mut have: Vec<(String, u64)> = existing
        .iter()
        .map(|file| key(&file.file_name, u64::try_from(file.size).unwrap_or(0)))
        .collect();
    let mut want: Vec<(String, u64)> = remote
        .iter()
        .map(|part| key(&part.file_name, part.size))
        .collect();
    have.sort();
    want.sort();
    if have == want {
        return Ok(());
    }
    for part in &remote {
        let owned = raw.to_vec();
        let number = part.part;
        let limit = usize::try_from(MAX_DRAFT_ATTACHMENT_BYTES).unwrap_or(usize::MAX);
        let bytes =
            tokio::task::spawn_blocking(move || mime::extract_attachment(&owned, number, limit))
                .await
                .map_err(|_| StoreError::Unavailable)?;
        let Some(bytes) = bytes else {
            store.mark_draft_edited(draft_id, now).await?;
            continue;
        };
        let stored = store
            .store_file(
                FileSource::Bytes(bytes),
                MAX_DRAFT_ATTACHMENT_BYTES,
                Link::Draft {
                    draft_id,
                    file_name: &part.file_name,
                    content_type: &part.content_type,
                    edit: false,
                },
                now,
            )
            .await;
        if stored.is_err() {
            store.mark_draft_edited(draft_id, now).await?;
        }
    }
    for old in existing {
        store
            .remove_draft_file(draft_id, old.id, false, now)
            .await?;
    }
    Ok(())
}
