//! Transport for managing an account's labels. Each command asks the provider
//! first and changes the local mailbox list only when it agrees, so a failure
//! leaves everything as it was.
use std::sync::Arc;

use hotkey_engine::{AccountId, MailboxId};
use hotkey_mail::MailRuntime;
use serde::Deserialize;
use specta::Type;

use crate::commands::CommandError;

/// A label name is the person's own text: no `Debug`.
#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateLabelRequest {
    account_id: u32,
    name: String,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenameLabelRequest {
    account_id: u32,
    mailbox_id: u32,
    name: String,
}

/// Creates a label and returns its mailbox ID.
#[tauri::command]
#[specta::specta]
pub async fn create_label(
    request: CreateLabelRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<u32, CommandError> {
    let engine = mail.engine();
    let created = engine
        .create_label(AccountId(request.account_id), &request.name)
        .await?;
    Ok(created.0)
}

#[tauri::command]
#[specta::specta]
pub async fn rename_label(
    request: RenameLabelRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    engine
        .rename_label(
            AccountId(request.account_id),
            MailboxId(request.mailbox_id),
            &request.name,
        )
        .await?;
    Ok(())
}

/// Deletes a label. The messages that carried it are kept.
#[tauri::command]
#[specta::specta]
pub async fn delete_label(
    account_id: u32,
    mailbox_id: u32,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    engine
        .delete_label(AccountId(account_id), MailboxId(mailbox_id))
        .await?;
    Ok(())
}
