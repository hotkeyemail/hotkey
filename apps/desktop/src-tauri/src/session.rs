//! Transport for the engine's temporary composer preview, without persistence claims.
//! Sending and replying use [`crate::outgoing`] and [`crate::reply`]; durable drafts
//! will replace this preview.
use std::sync::Arc;

use hotkey_engine::{AccountId, Engine};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;

#[derive(Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DraftPreview {
    account_id: Option<u32>,
    to: String,
    subject: String,
    body: String,
}

impl From<DraftPreview> for hotkey_engine::DraftPreview {
    fn from(draft: DraftPreview) -> Self {
        Self {
            account_id: draft.account_id.map(AccountId),
            to: draft.to,
            subject: draft.subject,
            body: draft.body,
        }
    }
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SessionPreview {
    draft: DraftPreview,
}

impl From<hotkey_engine::SessionPreview> for SessionPreview {
    fn from(session: hotkey_engine::SessionPreview) -> Self {
        Self {
            draft: DraftPreview {
                account_id: session.draft.account_id.map(|account| account.0),
                to: session.draft.to,
                subject: session.draft.subject,
                body: session.draft.body,
            },
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn session(
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<SessionPreview, CommandError> {
    Ok(engine.session()?.into())
}

#[tauri::command]
#[specta::specta]
pub async fn update_draft(
    draft: DraftPreview,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<SessionPreview, CommandError> {
    Ok(engine.update_draft(draft.into())?.into())
}

#[tauri::command]
#[specta::specta]
pub async fn discard_draft(
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<SessionPreview, CommandError> {
    Ok(engine.discard_draft()?.into())
}
