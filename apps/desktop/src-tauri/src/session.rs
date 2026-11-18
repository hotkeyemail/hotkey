//! Transport for temporary engine-owned previews, without persistence claims.
use std::sync::Arc;

use hotkey_engine::{AccountId, Engine, MessageId};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;

#[derive(Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageTarget {
    account_id: u32,
    message_id: u32,
}

impl From<MessageTarget> for hotkey_engine::MessageTarget {
    fn from(target: MessageTarget) -> Self {
        Self {
            account_id: AccountId(target.account_id),
            message_id: MessageId(target.message_id),
        }
    }
}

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

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ReplyMode {
    Reply,
    All,
    Forward,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReplyPreviewRequest {
    account_id: u32,
    message_id: u32,
    mode: ReplyMode,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SessionPreview {
    stars: Vec<MessageTarget>,
    draft: DraftPreview,
}

impl From<hotkey_engine::SessionPreview> for SessionPreview {
    fn from(session: hotkey_engine::SessionPreview) -> Self {
        Self {
            stars: session
                .stars
                .into_iter()
                .map(|target| MessageTarget {
                    account_id: target.account_id.0,
                    message_id: target.message_id.0,
                })
                .collect(),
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
pub async fn toggle_star(
    target: MessageTarget,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<SessionPreview, CommandError> {
    Ok(engine.toggle_star(target.into()).await?.into())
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

#[tauri::command]
#[specta::specta]
pub async fn prepare_reply(
    request: ReplyPreviewRequest,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<SessionPreview, CommandError> {
    let mode = match request.mode {
        ReplyMode::Reply => hotkey_engine::ReplyMode::Reply,
        ReplyMode::All => hotkey_engine::ReplyMode::All,
        ReplyMode::Forward => hotkey_engine::ReplyMode::Forward,
    };
    let target = hotkey_engine::MessageTarget {
        account_id: AccountId(request.account_id),
        message_id: MessageId(request.message_id),
    };
    Ok(engine.prepare_reply(target, mode).await?.into())
}
