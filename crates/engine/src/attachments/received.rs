//! Received attachments: fetching on demand, keeping offline, handing a copy to the
//! person, eviction and the startup sweep.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use tokio::sync::Semaphore;

use super::{AttachmentId, EvictionReport, MAX_ATTACHMENT_BYTES, SweepSummary};
use crate::budget::Lane;
use crate::provider::{AttachmentRequest, MailProvider, ProviderError};
use crate::raw_mime::RawCopy;
use crate::store::{AccountStore, FileFailure, FileSource, Link, RawRead, ReceivedTarget};
use crate::sync::now_ms;
use crate::{AccountId, Engine, Error, MessageId};

/// How many attachments download at once. Each holds its bytes in memory while it
/// does, so this bounds memory as well as the provider's load.
const CONCURRENT_DOWNLOADS: usize = 2;
/// Raw copies are only completed for messages whose attachments are well under the
/// raw size limit, so completing one never holds a message the limit would refuse.
const RAW_COMPLETION_ATTACHMENT_BYTES: u64 = MAX_ATTACHMENT_BYTES / 2;

fn downloads() -> &'static Semaphore {
    static DOWNLOADS: Semaphore = Semaphore::const_new(CONCURRENT_DOWNLOADS);
    &DOWNLOADS
}

fn file_error(failure: FileFailure) -> Error {
    match failure {
        FileFailure::TooLarge | FileFailure::DraftLimit => Error::AttachmentTooLarge,
        FileFailure::Storage => Error::AttachmentStorageUnavailable,
        FileFailure::Gone => Error::AttachmentNotFound,
    }
}

fn provider_error(error: ProviderError) -> Error {
    match error {
        ProviderError::Temporary | ProviderError::AuthorizationRejected => {
            Error::ProviderUnavailable
        }
        _ => Error::AttachmentUnavailable,
    }
}

impl Engine {
    /// The limit, in bytes, for downloaded attachments that may be evicted. Takes
    /// effect at the next download or eviction.
    pub fn set_attachment_cache_limit(&self, bytes: u64) {
        self.attachment_cache_limit.store(bytes, Ordering::Relaxed);
    }

    /// Makes sure the attachment's bytes are stored on this device, fetching them
    /// when they are not. The fetch is a foreground request.
    ///
    /// # Errors
    /// `AttachmentNotFound`; `AttachmentTooLarge`; `AttachmentUnavailable` when the
    /// provider no longer has the message or the part; `ProviderUnavailable` when it
    /// cannot be reached now (offline, signed out); `AttachmentStorageUnavailable`
    /// when the file could not be stored; `UnknownAccount`; `SourceUnavailable`.
    pub async fn download_attachment(
        &self,
        account: AccountId,
        attachment: AttachmentId,
    ) -> Result<(), Error> {
        self.ensure_stored(account, attachment).await.map(|_| ())
    }

    /// Keeps the attachment on this device (downloading it first) or lets it be
    /// evicted again. Keeping one also completes the message's raw copy when the
    /// message was too large to keep it, as far as the size limits allow.
    ///
    /// # Errors
    /// As [`Engine::download_attachment`] when keeping.
    pub async fn keep_attachment_offline(
        &self,
        account: AccountId,
        attachment: AttachmentId,
        keep: bool,
    ) -> Result<(), Error> {
        let store = if keep {
            self.ensure_stored(account, attachment).await?.0
        } else {
            self.readable(account)?
        };
        if !store.set_keep_offline(attachment.0, keep).await? {
            return Err(Error::AttachmentNotFound);
        }
        if keep {
            self.complete_raw_copy(account, &store, attachment).await;
        }
        Ok(())
    }

    /// Copies the attachment into `directory` under its own name (downloading it
    /// first when needed) and returns the path, so the person can open or save it.
    /// A name already taken in `directory` gets a number added.
    ///
    /// # Errors
    /// As [`Engine::download_attachment`], and `AttachmentStorageUnavailable` when
    /// the copy could not be written.
    pub async fn export_attachment(
        &self,
        account: AccountId,
        attachment: AttachmentId,
        directory: &Path,
    ) -> Result<PathBuf, Error> {
        let (store, hash) = self.ensure_stored(account, attachment).await?;
        let target = store
            .received_target(attachment.0)
            .await?
            .ok_or(Error::AttachmentNotFound)?;
        let source = store
            .open_stored_file(&hash, now_ms())
            .await?
            .ok_or(Error::AttachmentStorageUnavailable)?;
        let directory = directory.to_path_buf();
        let name = target.file_name;
        tokio::task::spawn_blocking(move || copy_into(source, &directory, &name))
            .await
            .map_err(|_| Error::AttachmentStorageUnavailable)?
            .map_err(|_| Error::AttachmentStorageUnavailable)
    }

    /// Deletes least recently used downloads until the evictable ones fit in
    /// `budget_bytes`. Files kept offline, attached to a draft or part of an unsent
    /// message are never deleted.
    ///
    /// # Errors
    /// `UnknownAccount` or `SourceUnavailable`.
    pub async fn evict_attachments(
        &self,
        account: AccountId,
        budget_bytes: u64,
    ) -> Result<EvictionReport, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        let evicted = store.evict_to_budget(budget_bytes, None).await?;
        Ok(EvictionReport {
            files: evicted.files,
            bytes: evicted.bytes,
        })
    }

    /// Reconciles the account's attachment files with the database: deletes files
    /// nothing refers to and forgets downloads whose file is gone. Runs when the
    /// account opens.
    ///
    /// # Errors
    /// `UnknownAccount` or `SourceUnavailable`.
    pub async fn sweep_attachments(&self, account: AccountId) -> Result<SweepSummary, Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        let report = store.sweep_files().await?;
        Ok(SweepSummary {
            orphan_files: report.orphan_files,
            forgotten_downloads: report.forgotten_rows,
        })
    }

    /// The attachment's file hash once its bytes are stored on this device.
    async fn ensure_stored(
        &self,
        account: AccountId,
        attachment: AttachmentId,
    ) -> Result<(Arc<AccountStore>, String), Error> {
        let store = self.readable(account)?;
        let target = store
            .received_target(attachment.0)
            .await?
            .ok_or(Error::AttachmentNotFound)?;
        if let Some(hash) = &target.file_hash
            && store.open_stored_file(hash, now_ms()).await?.is_some()
        {
            return Ok((store, hash.clone()));
        }
        // Missing or damaged on disk (or never downloaded): fetch it again.
        let size = u64::try_from(target.size).map_err(|_| Error::SourceUnavailable)?;
        if size > MAX_ATTACHMENT_BYTES {
            return Err(Error::AttachmentTooLarge);
        }
        let _place = downloads()
            .acquire()
            .await
            .map_err(|_| Error::AttachmentStorageUnavailable)?;
        let bytes = self.attachment_bytes(account, &store, &target).await?;
        let (stored, _) = store
            .store_file(
                FileSource::Bytes(bytes),
                MAX_ATTACHMENT_BYTES,
                Link::Received {
                    attachment_id: target.attachment_id,
                },
                now_ms(),
            )
            .await
            .map_err(file_error)?;
        // Best effort: the download succeeded whether or not the cache could be
        // trimmed.
        let _ = store
            .evict_to_budget(
                self.attachment_cache_limit.load(Ordering::Relaxed),
                Some(&stored.hash),
            )
            .await;
        Ok((store, stored.hash))
    }

    /// The attachment's bytes: from the stored raw copy when there is one, else
    /// from the provider as a foreground request.
    async fn attachment_bytes(
        &self,
        account: AccountId,
        store: &AccountStore,
        target: &ReceivedTarget,
    ) -> Result<Vec<u8>, Error> {
        let message =
            MessageId(u32::try_from(target.message_id).map_err(|_| Error::SourceUnavailable)?);
        let part = u32::try_from(target.part).map_err(|_| Error::SourceUnavailable)?;
        let limit = usize::try_from(MAX_ATTACHMENT_BYTES).unwrap_or(usize::MAX);
        if let RawRead::Bytes(raw) = store.raw_message(message).await? {
            let extracted = tokio::task::spawn_blocking(move || {
                crate::mime::extract_attachment(&raw, part, limit)
            })
            .await
            .map_err(|_| Error::AttachmentStorageUnavailable)?;
            if let Some(bytes) = extracted {
                return Ok(bytes);
            }
        }
        let (Some(scope), Some(reference)) = (&target.scope, &target.reference) else {
            return Err(Error::AttachmentUnavailable);
        };
        let provider = self.foreground_provider(account).await?;
        let request = AttachmentRequest {
            part,
            file_name: &target.file_name,
            content_type: &target.content_type,
            size: u64::try_from(target.size).unwrap_or(u64::MAX),
            limit: MAX_ATTACHMENT_BYTES,
        };
        let bytes = provider
            .attachment(scope, reference, request)
            .await
            .map_err(provider_error)?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_ATTACHMENT_BYTES {
            return Err(Error::AttachmentTooLarge);
        }
        Ok(bytes)
    }

    /// The account's provider with its reads on the foreground lane, so what the
    /// person asked for does not wait behind history. Without a running worker
    /// (signed out, not started) there is no provider to ask.
    async fn foreground_provider(
        &self,
        account: AccountId,
    ) -> Result<Arc<dyn MailProvider>, Error> {
        let provider = self
            .workers
            .lock()
            .await
            .get(&account)
            .map(|worker| worker.provider())
            .ok_or(Error::ProviderUnavailable)?;
        Ok(provider.with_lane(Lane::Foreground).unwrap_or(provider))
    }

    /// Fetches the whole message and keeps its raw copy, for a message whose copy was
    /// left out for size. Best effort: keeping the attachment succeeded either way.
    async fn complete_raw_copy(
        &self,
        account: AccountId,
        store: &AccountStore,
        attachment: AttachmentId,
    ) {
        let Ok(Some(target)) = store.received_target(attachment.0).await else {
            return;
        };
        let Ok(message_id) = u32::try_from(target.message_id) else {
            return;
        };
        let message = MessageId(message_id);
        if !matches!(store.raw_message(message).await, Ok(RawRead::Partial)) {
            return;
        }
        let Ok(attachments) = store.message_attachments(message).await else {
            return;
        };
        let total: u64 = attachments
            .iter()
            .map(|row| u64::try_from(row.size).unwrap_or(u64::MAX))
            .fold(0, u64::saturating_add);
        if total > RAW_COMPLETION_ATTACHMENT_BYTES {
            return;
        }
        let (Some(scope), Some(reference)) = (target.scope, target.reference) else {
            return;
        };
        let Ok(provider) = self.foreground_provider(account).await else {
            return;
        };
        let Ok(raw) = provider.raw(&scope, &reference).await else {
            return;
        };
        let copy = tokio::task::spawn_blocking(move || RawCopy::of_complete(&raw)).await;
        if let Ok(copy @ RawCopy::Stored(_)) = copy {
            let _ = store.complete_raw(message, &copy).await;
        }
    }
}

/// Copies `source` to `directory/name`, adding ` (1)`, ` (2)`... before the extension
/// when the name is taken. Never overwrites.
fn copy_into(mut source: std::fs::File, directory: &Path, name: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(directory)?;
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    for attempt in 0_u32..1000 {
        let candidate = if attempt == 0 {
            name.to_owned()
        } else {
            format!("{stem} ({attempt}){extension}")
        };
        let path = directory.join(candidate);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut destination) => {
                let copied = std::io::copy(&mut source, &mut destination)
                    .and_then(|_| destination.sync_all());
                if copied.is_err() {
                    let _ = std::fs::remove_file(&path);
                }
                copied?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists))
}
