use std::sync::Arc;

use hotkey_engine::{AccountId, Signal, SignalKind, ThreadId, ThreadLink};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadSignalsRequest {
    account_id: u32,
    thread_id: u32,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum SignalCategory {
    VerificationCode,
    MeetingLink,
    Date,
}

impl From<SignalKind> for SignalCategory {
    fn from(kind: SignalKind) -> Self {
        match kind {
            SignalKind::VerificationCode => Self::VerificationCode,
            SignalKind::MeetingLink => Self::MeetingLink,
            SignalKind::Date => Self::Date,
        }
    }
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SignalSummary {
    kind: SignalCategory,
    value: String,
    evidence: String,
    confidence: u8,
}

impl From<Signal> for SignalSummary {
    fn from(signal: Signal) -> Self {
        Self {
            kind: signal.kind.into(),
            value: signal.value,
            evidence: signal.evidence,
            confidence: signal.confidence,
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn thread_signals(
    request: ThreadSignalsRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Vec<SignalSummary>, CommandError> {
    let signals = mail
        .engine()
        .thread_signals(AccountId(request.account_id), ThreadId(request.thread_id))
        .await?;
    Ok(signals.into_iter().map(SignalSummary::from).collect())
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LinkSummary {
    url: String,
    label: Option<String>,
}

impl From<ThreadLink> for LinkSummary {
    fn from(link: ThreadLink) -> Self {
        Self {
            url: link.url,
            label: link.label,
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn thread_link(
    request: ThreadSignalsRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Option<LinkSummary>, CommandError> {
    let link = mail
        .engine()
        .thread_link(AccountId(request.account_id), ThreadId(request.thread_id))
        .await?;
    Ok(link.map(LinkSummary::from))
}
