use std::sync::Arc;

use hotkey_engine::mime::InviteTime;
use hotkey_engine::{AccountId, RsvpResponse, ThreadId, ThreadInvite};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;
use crate::outgoing::OutgoingMessage;
use crate::preference_storage::PreferencesStore;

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
    /// The account is invited and the organizer can be answered.
    can_reply: bool,
}

impl From<ThreadInvite> for InviteSummary {
    fn from(invite: ThreadInvite) -> Self {
        Self {
            attachment_id: invite.attachment.0.to_string(),
            summary: invite.summary,
            location: invite.location,
            starts_at: invite.starts_at.to_string(),
            time: invite.time.into(),
            can_reply: invite.can_reply,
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

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum RsvpAnswer {
    Accept,
    Tentative,
    Decline,
}

impl From<RsvpAnswer> for RsvpResponse {
    fn from(answer: RsvpAnswer) -> Self {
        match answer {
            RsvpAnswer::Accept => Self::Accept,
            RsvpAnswer::Tentative => Self::Tentative,
            RsvpAnswer::Decline => Self::Decline,
        }
    }
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RsvpRequest {
    account_id: u32,
    thread_id: u32,
    answer: RsvpAnswer,
}

/// Answers the invitation in a conversation by queueing a calendar reply to its organizer
/// behind the undo window, like any send.
#[tauri::command]
#[specta::specta]
pub async fn rsvp(
    request: RsvpRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
    preferences: tauri::State<'_, Arc<PreferencesStore>>,
    safety: tauri::State<'_, crate::update_restart::RestartSafety>,
) -> Result<OutgoingMessage, CommandError> {
    let _send = safety
        .begin_send()
        .ok_or(CommandError::OperationUnavailable)?;
    let entry = mail
        .engine()
        .rsvp(
            AccountId(request.account_id),
            ThreadId(request.thread_id),
            request.answer.into(),
            preferences.current().undo_window(),
        )
        .await?;
    Ok(entry.into())
}
