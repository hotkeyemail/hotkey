mod network;
mod request;

use std::sync::Arc;

use hotkey_engine::mime::Unsubscribe;
use hotkey_engine::{AccountId, Draft, ThreadId};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;
use crate::outgoing::{OutgoingMessage, queue_draft};
use crate::preference_storage::PreferencesStore;
use crate::update_restart::RestartSafety;
use request::{OneClickClient, Posted};

const DEFAULT_SUBJECT: &str = "Unsubscribe";
const REQUEST_BODY: &str = "Please unsubscribe this address from your mailing list.";

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnsubscribeRequest {
    account_id: u32,
    thread_id: u32,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum UnsubscribeKind {
    OneClick,
    Mailto,
    Link,
}

impl From<&Unsubscribe> for UnsubscribeKind {
    fn from(method: &Unsubscribe) -> Self {
        match method {
            Unsubscribe::OneClick { .. } => Self::OneClick,
            Unsubscribe::Mailto { .. } => Self::Mailto,
            Unsubscribe::Link { .. } => Self::Link,
        }
    }
}

/// What running a conversation's unsubscribe method did. Carries no address except
/// where the interface must act on it itself.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum UnsubscribeOutcome {
    NotOffered,
    Unsubscribed,
    Rejected,
    Refused,
    Unreachable,
    OpenLink { url: String },
    MailQueued { outgoing: OutgoingMessage },
}

#[tauri::command]
#[specta::specta]
pub async fn thread_unsubscribe(
    request: UnsubscribeRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Option<UnsubscribeKind>, CommandError> {
    let method = mail
        .engine()
        .thread_unsubscribe(AccountId(request.account_id), ThreadId(request.thread_id))
        .await?;
    Ok(method.as_ref().map(UnsubscribeKind::from))
}

#[tauri::command]
#[specta::specta]
pub async fn unsubscribe(
    request: UnsubscribeRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
    preferences: tauri::State<'_, Arc<PreferencesStore>>,
    safety: tauri::State<'_, RestartSafety>,
) -> Result<UnsubscribeOutcome, CommandError> {
    let method = mail
        .engine()
        .thread_unsubscribe(AccountId(request.account_id), ThreadId(request.thread_id))
        .await?;
    Ok(match method {
        None => UnsubscribeOutcome::NotOffered,
        Some(Unsubscribe::Link { url }) => UnsubscribeOutcome::OpenLink { url },
        Some(Unsubscribe::Mailto { address, subject }) => {
            let _send = safety
                .begin_send()
                .ok_or(CommandError::OperationUnavailable)?;
            let engine = mail.engine();
            let draft = Draft {
                to: address,
                subject: subject.unwrap_or_else(|| DEFAULT_SUBJECT.to_owned()),
                body: REQUEST_BODY.to_owned(),
                ..Draft::default()
            };
            let saved = engine
                .save_draft(AccountId(request.account_id), None, &draft)
                .await?;
            let outgoing = queue_draft(
                engine,
                request.account_id,
                &saved.0.to_string(),
                preferences.current().undo_window(),
            )
            .await?;
            UnsubscribeOutcome::MailQueued { outgoing }
        }
        Some(Unsubscribe::OneClick { url }) => {
            let posted =
                tauri::async_runtime::spawn_blocking(move || OneClickClient::new().post(&url))
                    .await
                    .unwrap_or(Posted::Unreachable);
            match posted {
                Posted::Accepted => UnsubscribeOutcome::Unsubscribed,
                Posted::Rejected => UnsubscribeOutcome::Rejected,
                Posted::Refused => UnsubscribeOutcome::Refused,
                Posted::Unreachable => UnsubscribeOutcome::Unreachable,
            }
        }
    })
}
