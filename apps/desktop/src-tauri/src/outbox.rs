//! Transport for engine-owned outbox snapshots and recovery commands.
use std::sync::Arc;

use hotkey_engine::{AccountId, OperationKind, OperationState};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;

use crate::{commands::CommandError, organize::parse_operation_id};

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
enum OutboxState {
    Queued,
    Synced,
    Failed,
    Uncertain,
    Obsolete,
}

impl From<OperationState> for OutboxState {
    fn from(state: OperationState) -> Self {
        match state {
            OperationState::Queued => Self::Queued,
            OperationState::Synced => Self::Synced,
            OperationState::Failed => Self::Failed,
            OperationState::Uncertain => Self::Uncertain,
            OperationState::Obsolete => Self::Obsolete,
        }
    }
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
enum OutboxKind {
    MailboxChange,
    MarkRead,
    MarkUnread,
}

impl From<OperationKind> for OutboxKind {
    fn from(kind: OperationKind) -> Self {
        match kind {
            OperationKind::MailboxChange => Self::MailboxChange,
            OperationKind::MarkRead => Self::MarkRead,
            OperationKind::MarkUnread => Self::MarkUnread,
        }
    }
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
struct OutboxOperation {
    id: String,
    message_id: u32,
    state: OutboxState,
    kind: OutboxKind,
    subject: String,
    can_undo: bool,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OutboxPage {
    entries: Vec<OutboxOperation>,
    older: Option<String>,
    can_push: bool,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum OutboxResolution {
    Retry,
    Discard,
}

#[tauri::command]
#[specta::specta]
pub async fn mail_outbox(
    account_id: u32,
    before: Option<String>,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<OutboxPage, CommandError> {
    let engine = mail.engine();
    let before = before.as_deref().map(parse_operation_id).transpose()?;
    let account = AccountId(account_id);
    let page = engine.outbox(account, before).await?;
    let can_push = engine.can_push_changes(account).await;
    Ok(OutboxPage {
        entries: page
            .entries
            .into_iter()
            .map(|entry| OutboxOperation {
                id: entry.id.0.to_string(),
                message_id: entry.message_id.0,
                state: entry.state.into(),
                kind: entry.kind.into(),
                subject: entry.subject,
                can_undo: entry.can_undo,
            })
            .collect(),
        older: page.older.map(|id| id.0.to_string()),
        can_push,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn resolve_mail_operation(
    account_id: u32,
    operation_id: String,
    resolution: OutboxResolution,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    let account = AccountId(account_id);
    let operation = parse_operation_id(&operation_id)?;
    match resolution {
        OutboxResolution::Retry => engine.retry_operation(account, operation).await?,
        OutboxResolution::Discard => engine.discard_operation(account, operation).await?,
    }
    Ok(())
}
