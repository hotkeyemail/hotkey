//! Transport for completing a recipient field from stored mail. Nothing here reaches a
//! provider.
use std::sync::Arc;

use hotkey_engine::AccountId;
use hotkey_mail::MailRuntime;
use serde::Serialize;
use specta::Type;

use crate::commands::CommandError;

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RecipientSuggestion {
    name: Option<String>,
    address: String,
}

/// The people the account has exchanged mail with, best first.
#[tauri::command]
#[specta::specta]
pub async fn recipient_suggestions(
    account_id: u32,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Vec<RecipientSuggestion>, CommandError> {
    Ok(mail
        .engine()
        .recipient_suggestions(AccountId(account_id))
        .await?
        .into_iter()
        .map(|person| RecipientSuggestion {
            name: person.name,
            address: person.address,
        })
        .collect())
}
