//! Transport for attachments: listing what a message carries, downloading and opening
//! it, keeping it offline, and attaching files to a draft.
//!
//! The engine owns the bytes, the file store and the rules. A command that resolves
//! means the engine finished: a downloaded attachment is stored, an attached file is
//! copied into the account's storage. Opening hands a copy under the attachment's own
//! name to the system (the stored file is named by its hash); the copies are deleted
//! at the next launch.
//!
//! The webview's file input only gives bytes, so a file to attach crosses IPC as
//! base64 in one command. That bounds it by [`MAX_ATTACHED_FILE_BYTES`], below the
//! engine's limit, until a native file picker (which would pass a path) is approved.
use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use hotkey_engine::{
    AccountId, Attachment, AttachmentId, AttachmentSource, DraftAttachment, DraftAttachmentId,
    Engine, MessageId,
};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::Manager;

use crate::commands::CommandError;
use crate::drafts::parse_draft_id;

/// The largest file the interface hands over: base64 makes it a third larger on the
/// wire, and the webview holds it twice while reading it.
pub const MAX_ATTACHED_FILE_BYTES: usize = 10 * 1024 * 1024;
/// Where opened copies go, under the app cache directory. Emptied at launch.
pub const OPENED_DIRECTORY: &str = "opened-attachments";

/// File types a system would run when opened, not just show. They can still be
/// downloaded, never opened from here.
const RUNNABLE_EXTENSIONS: &[&str] = &[
    "app", "action", "bat", "cmd", "com", "command", "csh", "exe", "jar", "js", "jse", "lnk",
    "msi", "pkg", "ps1", "scpt", "scr", "sh", "terminal", "vbs", "workflow", "ws", "wsf",
];

/// One attachment of a message. Names come from the sender: no `Debug`.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentSummary {
    /// Opaque; send it back to name this attachment.
    id: String,
    file_name: String,
    content_type: String,
    /// Decoded size in bytes (at most 64 MiB).
    size: u32,
    /// Shown inside the message rather than offered as a file.
    inline: bool,
    /// The bytes are stored on this device.
    downloaded: bool,
    /// The person asked to keep the bytes on this device.
    keep_offline: bool,
    /// Opening needs no network.
    available_offline: bool,
}

impl From<Attachment> for AttachmentSummary {
    fn from(attachment: Attachment) -> Self {
        Self {
            id: attachment.id.0.to_string(),
            file_name: attachment.file_name,
            content_type: attachment.content_type,
            size: u32::try_from(attachment.size).unwrap_or(u32::MAX),
            inline: attachment.inline,
            downloaded: attachment.downloaded,
            keep_offline: attachment.keep_offline,
            available_offline: attachment.available_offline,
        }
    }
}

/// A file attached to a draft.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DraftAttachmentSummary {
    /// Opaque; send it back to name this attachment.
    id: String,
    file_name: String,
    content_type: String,
    size: u32,
}

impl From<DraftAttachment> for DraftAttachmentSummary {
    fn from(attachment: DraftAttachment) -> Self {
        Self {
            id: attachment.id.0.to_string(),
            file_name: attachment.file_name,
            content_type: attachment.content_type,
            size: u32::try_from(attachment.size).unwrap_or(u32::MAX),
        }
    }
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddDraftAttachmentRequest {
    account_id: u32,
    draft_id: String,
    file_name: String,
    content_type: String,
    /// The file's bytes, base64 (standard alphabet).
    data: String,
}

fn parse_attachment_id(value: &str) -> Result<AttachmentId, CommandError> {
    match value.parse::<i64>() {
        Ok(id) if id > 0 => Ok(AttachmentId(id)),
        _ => Err(CommandError::AttachmentNotFound),
    }
}

fn parse_draft_attachment_id(value: &str) -> Result<DraftAttachmentId, CommandError> {
    match value.parse::<i64>() {
        Ok(id) if id > 0 => Ok(DraftAttachmentId(id)),
        _ => Err(CommandError::OperationUnavailable),
    }
}

/// The attachments a message lists. Reads the local database only.
#[tauri::command]
#[specta::specta]
pub async fn message_attachments(
    account_id: u32,
    message_id: u32,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Vec<AttachmentSummary>, CommandError> {
    let engine = mail.engine();
    let attachments = engine
        .attachments(AccountId(account_id), MessageId(message_id))
        .await?;
    Ok(attachments
        .into_iter()
        .map(AttachmentSummary::from)
        .collect())
}

/// Downloads the attachment onto this device if it is not there yet. Resolves once the
/// file is stored.
#[tauri::command]
#[specta::specta]
pub async fn download_attachment(
    account_id: u32,
    attachment_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    let id = parse_attachment_id(&attachment_id)?;
    Ok(engine
        .download_attachment(AccountId(account_id), id)
        .await?)
}

/// Keeps the attachment on this device (downloading it first), or lets it be removed
/// again when space is needed.
#[tauri::command]
#[specta::specta]
pub async fn keep_attachment_offline(
    account_id: u32,
    attachment_id: String,
    keep: bool,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    let id = parse_attachment_id(&attachment_id)?;
    Ok(engine
        .keep_attachment_offline(AccountId(account_id), id, keep)
        .await?)
}

/// Opens the attachment with the system's default application, after downloading it
/// when needed. Files a system would run (applications, scripts) are refused.
#[tauri::command]
#[specta::specta]
pub async fn open_attachment(
    account_id: u32,
    attachment_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
    app: tauri::AppHandle,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    let id = parse_attachment_id(&attachment_id)?;
    let directory = app
        .path()
        .app_cache_dir()
        .map_err(|_| CommandError::AttachmentStorageUnavailable)?
        .join(OPENED_DIRECTORY);
    let path = export_for_opening(engine, AccountId(account_id), id, &directory).await?;
    // Handing the file over is not a request to the provider and does not wait for the
    // application to quit.
    tokio::task::spawn_blocking(move || open::that_detached(path))
        .await
        .map_err(|_| CommandError::AttachmentStorageUnavailable)?
        .map_err(|_| CommandError::AttachmentStorageUnavailable)
}

/// Copies the attachment into `directory` for opening, unless it is a runnable type.
pub(crate) async fn export_for_opening(
    engine: &Engine,
    account: AccountId,
    attachment: AttachmentId,
    directory: &std::path::Path,
) -> Result<std::path::PathBuf, CommandError> {
    let listed = engine.attachment(account, attachment).await?;
    if is_runnable(&listed.file_name) {
        return Err(CommandError::AttachmentNotOpenable);
    }
    // One directory per attachment, so two files with the same name cannot collide.
    let directory = directory.join(attachment.0.to_string());
    Ok(engine
        .export_attachment(account, attachment, &directory)
        .await?)
}

fn is_runnable(file_name: &str) -> bool {
    file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .is_some_and(|extension| RUNNABLE_EXTENSIONS.contains(&extension.as_str()))
}

/// Deletes the copies made for opening, which an earlier run left behind.
pub fn remove_opened_copies(cache_directory: &std::path::Path) {
    // Best effort: a copy that cannot be deleted is only disk space.
    let _ = std::fs::remove_dir_all(cache_directory.join(OPENED_DIRECTORY));
}

/// The files attached to a draft, in the order they were attached.
#[tauri::command]
#[specta::specta]
pub async fn list_draft_attachments(
    account_id: u32,
    draft_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Vec<DraftAttachmentSummary>, CommandError> {
    let engine = mail.engine();
    let draft = parse_draft_id(&draft_id)?;
    let files = engine
        .draft_attachments(AccountId(account_id), draft)
        .await?;
    Ok(files
        .into_iter()
        .map(DraftAttachmentSummary::from)
        .collect())
}

/// Copies a file into the account's storage and attaches it to the draft. Resolves
/// once the copy is durable, which is the only thing the composer may call attached.
#[tauri::command]
#[specta::specta]
pub async fn add_draft_attachment(
    request: AddDraftAttachmentRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<DraftAttachmentSummary, CommandError> {
    let engine = mail.engine();
    attach(engine, request).await
}

async fn attach(
    engine: &Engine,
    request: AddDraftAttachmentRequest,
) -> Result<DraftAttachmentSummary, CommandError> {
    let draft = parse_draft_id(&request.draft_id)?;
    // Refuse before decoding: base64 is four characters for every three bytes.
    if request.data.len() > MAX_ATTACHED_FILE_BYTES.div_ceil(3) * 4 + 4 {
        return Err(CommandError::AttachmentTooLarge);
    }
    let data = request.data;
    let bytes = tokio::task::spawn_blocking(move || STANDARD.decode(data))
        .await
        .map_err(|_| CommandError::AttachmentStorageUnavailable)?
        .map_err(|_| CommandError::AttachmentStorageUnavailable)?;
    if bytes.len() > MAX_ATTACHED_FILE_BYTES {
        return Err(CommandError::AttachmentTooLarge);
    }
    let attached = engine
        .add_draft_attachment(
            AccountId(request.account_id),
            draft,
            &request.file_name,
            &request.content_type,
            AttachmentSource::Bytes(bytes),
        )
        .await?;
    Ok(attached.into())
}

/// Removes a file from the draft.
#[tauri::command]
#[specta::specta]
pub async fn remove_draft_attachment(
    account_id: u32,
    draft_id: String,
    attachment_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    let draft = parse_draft_id(&draft_id)?;
    let attachment = parse_draft_attachment_id(&attachment_id)?;
    Ok(engine
        .remove_draft_attachment(AccountId(account_id), draft, attachment)
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mail::engine_with_mail;

    fn encoded(bytes: &[u8]) -> String {
        STANDARD.encode(bytes)
    }

    async fn draft_id(engine: &Engine) -> Result<String, Box<dyn std::error::Error>> {
        let id = engine
            .save_draft(
                AccountId(1),
                None,
                &hotkey_engine::Draft {
                    to: "someone@example.test".into(),
                    ..hotkey_engine::Draft::default()
                },
            )
            .await?;
        Ok(id.0.to_string())
    }

    #[tokio::test]
    async fn an_attached_file_is_listed_and_removed_by_opaque_ids()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 0)]).await?;
        let engine = &mail.engine;
        let draft = draft_id(engine).await?;

        let attached = attach(
            engine,
            AddDraftAttachmentRequest {
                account_id: 1,
                draft_id: draft.clone(),
                file_name: "../notes.txt".into(),
                content_type: "text/plain".into(),
                data: encoded(b"hello"),
            },
        )
        .await
        .map_err(|_| "attaching")?;

        assert_eq!(attached.file_name, "_notes.txt");
        assert_eq!(attached.size, 5);
        let listed = engine
            .draft_attachments(
                AccountId(1),
                parse_draft_id(&draft).map_err(|_| "draft id")?,
            )
            .await?;
        assert_eq!(listed.len(), 1);
        engine
            .remove_draft_attachment(
                AccountId(1),
                parse_draft_id(&draft).map_err(|_| "draft id")?,
                parse_draft_attachment_id(&attached.id).map_err(|_| "attachment id")?,
            )
            .await?;
        assert!(
            engine
                .draft_attachments(
                    AccountId(1),
                    parse_draft_id(&draft).map_err(|_| "draft id")?
                )
                .await?
                .is_empty()
        );
        Ok(())
    }

    #[tokio::test]
    async fn bad_ids_oversized_and_undecodable_files_are_refused_without_storing_anything()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 0)]).await?;
        let engine = &mail.engine;
        let draft = draft_id(engine).await?;
        let request = |data: String, draft_id: &str| AddDraftAttachmentRequest {
            account_id: 1,
            draft_id: draft_id.into(),
            file_name: "a.bin".into(),
            content_type: "application/octet-stream".into(),
            data,
        };

        let too_large = attach(
            engine,
            request("A".repeat(MAX_ATTACHED_FILE_BYTES * 2), &draft),
        )
        .await;
        assert!(matches!(too_large, Err(CommandError::AttachmentTooLarge)));
        let garbage = attach(engine, request("not base64 !!".into(), &draft)).await;
        assert!(matches!(
            garbage,
            Err(CommandError::AttachmentStorageUnavailable)
        ));
        let no_draft = attach(engine, request(encoded(b"x"), "abc")).await;
        assert!(matches!(no_draft, Err(CommandError::OperationUnavailable)));
        let missing = attach(engine, request(encoded(b"x"), "999")).await;
        assert!(matches!(missing, Err(CommandError::OperationUnavailable)));

        let listed = engine
            .draft_attachments(
                AccountId(1),
                parse_draft_id(&draft).map_err(|_| "draft id")?,
            )
            .await?;
        assert!(listed.is_empty());
        assert!(matches!(
            parse_attachment_id("0"),
            Err(CommandError::AttachmentNotFound)
        ));
        assert!(matches!(
            parse_attachment_id("x"),
            Err(CommandError::AttachmentNotFound)
        ));
        Ok(())
    }

    #[test]
    fn programs_and_scripts_are_not_opened_but_documents_are() {
        for name in ["setup.EXE", "run.sh", "Tool.app", "x.command", "a.b.js"] {
            assert!(is_runnable(name), "{name}");
        }
        for name in [
            "plan.pdf",
            "photo.jpeg",
            "notes",
            "archive.tar.gz",
            ".hidden",
        ] {
            assert!(!is_runnable(name), "{name}");
        }
    }
}
