use std::sync::Arc;

use hotkey_engine::mime::InviteTime;
use hotkey_engine::{AccountId, ThreadId, ThreadInvite};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadInviteRequest {
    account_id: u32,
    thread_id: u32,
}

/// How the start of an invitation is to be read.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum InviteTimeKind {
    /// An exact instant.
    Utc,
    /// A wall-clock time in the organizer's zone, kept as written.
    Wall,
    /// A whole day.
    AllDay,
}

impl From<InviteTime> for InviteTimeKind {
    fn from(time: InviteTime) -> Self {
        match time {
            InviteTime::Utc => Self::Utc,
            InviteTime::Wall => Self::Wall,
            InviteTime::AllDay => Self::AllDay,
        }
    }
}

/// A calendar invitation in a conversation. Message content: no `Debug`.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct InviteSummary {
    /// The attachment holding the invitation file; send it to `open_attachment`.
    attachment_id: String,
    summary: String,
    location: String,
    /// Milliseconds since the epoch; for `Wall` and `AllDay` the written time read as UTC.
    starts_at: String,
    time: InviteTimeKind,
}

impl From<ThreadInvite> for InviteSummary {
    fn from(invite: ThreadInvite) -> Self {
        Self {
            attachment_id: invite.attachment.0.to_string(),
            summary: invite.summary,
            location: invite.location,
            starts_at: invite.starts_at.to_string(),
            time: invite.time.into(),
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn thread_invite(
    request: ThreadInviteRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Option<InviteSummary>, CommandError> {
    let invite = mail
        .engine()
        .thread_invite(AccountId(request.account_id), ThreadId(request.thread_id))
        .await?;
    Ok(invite.map(InviteSummary::from))
}
