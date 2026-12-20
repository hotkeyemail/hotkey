//! Transport for local reminders: set, move, clear and restore one conversation's
//! reminder, and list them with their counts. Nothing here reaches a provider.
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use hotkey_engine::{AccountId, ReminderChange, ThreadId};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;
use crate::conversations::Conversation;

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetReminderRequest {
    account_id: u32,
    thread_id: u32,
    /// Unix milliseconds, carried as a string like message times.
    due_at: String,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClearReminderRequest {
    account_id: u32,
    thread_id: u32,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestoreReminderRequest {
    account_id: u32,
    thread_id: u32,
    previous_due_at: Option<String>,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemindersRequest {
    unread_only: bool,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReminderUndo {
    previous_due_at: Option<String>,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    due_at: String,
    conversation: Conversation,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReminderList {
    reminders: Vec<Reminder>,
    total: u32,
    due: u32,
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

fn parse_millis(text: &str) -> Result<i64, CommandError> {
    text.parse().map_err(|_| CommandError::InvalidReminder)
}

impl From<ReminderChange> for ReminderUndo {
    fn from(change: ReminderChange) -> Self {
        Self {
            previous_due_at: change.previous_due_at.map(|due_at| due_at.to_string()),
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn set_reminder(
    request: SetReminderRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<ReminderUndo, CommandError> {
    let change = mail
        .engine()
        .set_reminder(
            AccountId(request.account_id),
            ThreadId(request.thread_id),
            parse_millis(&request.due_at)?,
            now_millis(),
        )
        .await?;
    Ok(change.into())
}

#[tauri::command]
#[specta::specta]
pub async fn clear_reminder(
    request: ClearReminderRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<ReminderUndo, CommandError> {
    let change = mail
        .engine()
        .clear_reminder(AccountId(request.account_id), ThreadId(request.thread_id))
        .await?;
    Ok(change.into())
}

#[tauri::command]
#[specta::specta]
pub async fn restore_reminder(
    request: RestoreReminderRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<ReminderUndo, CommandError> {
    let previous_due_at = request
        .previous_due_at
        .as_deref()
        .map(parse_millis)
        .transpose()?;
    let change = mail
        .engine()
        .restore_reminder(
            AccountId(request.account_id),
            ThreadId(request.thread_id),
            ReminderChange { previous_due_at },
            now_millis(),
        )
        .await?;
    Ok(change.into())
}

/// The matching reminders soonest first, with how many exist and how many are due now,
/// whether or not they match.
#[tauri::command]
#[specta::specta]
pub async fn reminders(
    request: RemindersRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<ReminderList, CommandError> {
    let engine = mail.engine();
    let now = now_millis();
    let counts = engine.reminder_counts(now).await?;
    let reminders = engine
        .reminders(None, request.unread_only)
        .await?
        .into_iter()
        .map(|reminder| Reminder {
            due_at: reminder.due_at.to_string(),
            conversation: reminder.conversation.into(),
        })
        .collect();
    Ok(ReminderList {
        reminders,
        total: counts.total,
        due: counts.due,
    })
}
