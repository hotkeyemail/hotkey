//! Transport for sending mail: queueing a stored draft behind its undo window, listing
//! what is outgoing, and the person's decisions about it (undo, send again, mark as
//! sent, discard).
//!
//! The engine owns the delivery rules. A returned `Scheduled` entry means the finished
//! message is stored locally and will be sent when its undo window ends; it never
//! means the provider has accepted it.
use std::sync::Arc;
use std::time::Duration;

use hotkey_engine::{AccountId, Engine, OutgoingEntry, OutgoingId, OutgoingState};
use hotkey_mail::MailRuntime;
use serde::Serialize;
use specta::Type;

use crate::commands::CommandError;
use crate::drafts::{RestoredDraft, parse_draft_id};
use crate::preference_storage::PreferencesStore;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum OutgoingStatus {
    /// Waiting for its undo window to end, or to be retried.
    Scheduled,
    /// Being handed to the provider; the outcome is not known yet.
    Sending,
    Sent,
    /// The provider refused it; nothing was sent.
    Failed,
    /// It may or may not have been sent. Only the person can decide what happens next.
    Uncertain,
}

impl From<OutgoingState> for OutgoingStatus {
    fn from(state: OutgoingState) -> Self {
        match state {
            OutgoingState::Scheduled => Self::Scheduled,
            OutgoingState::Sending => Self::Sending,
            OutgoingState::Sent => Self::Sent,
            OutgoingState::Failed => Self::Failed,
            OutgoingState::Uncertain => Self::Uncertain,
        }
    }
}

/// One outgoing message for display, with the decisions the engine allows now.
/// Message content: no `Debug`.
#[derive(PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingMessage {
    /// Opaque; send it back to name this message.
    id: String,
    state: OutgoingStatus,
    subject: String,
    /// The To line as the person typed it.
    recipients: String,
    /// When the undo window ends, in Unix milliseconds, carried as a string to
    /// preserve the engine's integer.
    send_after: String,
    can_undo: bool,
    can_send_again: bool,
    /// Only an uncertain message can be called sent by the person.
    can_mark_sent: bool,
    /// A refused or uncertain message can be taken back into the composer.
    can_discard: bool,
}

impl From<OutgoingEntry> for OutgoingMessage {
    fn from(entry: OutgoingEntry) -> Self {
        Self {
            can_undo: entry.can_undo(),
            can_send_again: entry.can_send_again(),
            can_mark_sent: entry.state == OutgoingState::Uncertain,
            // The engine allows discarding exactly what it allows sending again.
            can_discard: entry.can_send_again(),
            id: entry.id.0.to_string(),
            state: entry.state.into(),
            subject: entry.subject,
            recipients: entry.recipients,
            send_after: entry.send_after.to_string(),
        }
    }
}

/// Parses an ID returned in [`OutgoingMessage::id`]. Anything else did not come from
/// Rust, so it names no message.
fn parse_outgoing_id(value: &str) -> Result<OutgoingId, CommandError> {
    match value.parse::<i64>() {
        Ok(id) if id > 0 => Ok(OutgoingId(id)),
        _ => Err(CommandError::OperationUnavailable),
    }
}

/// Queues a stored draft to be sent after the undo window from the saved preferences
/// (the engine caps it). The draft leaves the drafts and the finished
/// message is stored before this returns, so it is sent even if the app quits meanwhile.
/// Recipients are checked here, not when the draft is saved.
#[tauri::command]
#[specta::specta]
pub async fn send_draft(
    account_id: u32,
    draft_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
    preferences: tauri::State<'_, Arc<PreferencesStore>>,
    safety: tauri::State<'_, crate::update_restart::RestartSafety>,
) -> Result<OutgoingMessage, CommandError> {
    let _send = safety
        .begin_send()
        .ok_or(CommandError::OperationUnavailable)?;
    let engine = mail.engine();
    queue_draft(
        engine,
        account_id,
        &draft_id,
        preferences.current().undo_window(),
    )
    .await
}

pub(crate) async fn queue_draft(
    engine: &Engine,
    account_id: u32,
    draft_id: &str,
    window: Duration,
) -> Result<OutgoingMessage, CommandError> {
    let id = parse_draft_id(draft_id)?;
    let entry = engine.send_draft(AccountId(account_id), id, window).await?;
    Ok(entry.into())
}

/// Everything unsent for the account, then recently sent mail, newest first.
#[tauri::command]
#[specta::specta]
pub async fn outgoing_messages(
    account_id: u32,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Vec<OutgoingMessage>, CommandError> {
    let engine = mail.engine();
    let entries = engine.outgoing(AccountId(account_id)).await?;
    Ok(entries.into_iter().map(OutgoingMessage::from).collect())
}

/// Takes a message back while it still waits for its undo window to end. It returns to
/// the stored drafts; the result names the draft to reopen.
#[tauri::command]
#[specta::specta]
pub async fn undo_send(
    account_id: u32,
    outgoing_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<RestoredDraft, CommandError> {
    let engine = mail.engine();
    let id = parse_outgoing_id(&outgoing_id)?;
    Ok(engine.cancel_send(AccountId(account_id), id).await?.into())
}

/// Sends a refused or uncertain message again. For an uncertain one this is the
/// person's explicit choice to risk a duplicate.
#[tauri::command]
#[specta::specta]
pub async fn send_again(
    account_id: u32,
    outgoing_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
    safety: tauri::State<'_, crate::update_restart::RestartSafety>,
) -> Result<(), CommandError> {
    let _send = safety
        .begin_send()
        .ok_or(CommandError::OperationUnavailable)?;
    let engine = mail.engine();
    let id = parse_outgoing_id(&outgoing_id)?;
    Ok(engine.send_again(AccountId(account_id), id).await?)
}

/// Records the person's word that an uncertain message did go out.
#[tauri::command]
#[specta::specta]
pub async fn mark_sent(
    account_id: u32,
    outgoing_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    let id = parse_outgoing_id(&outgoing_id)?;
    Ok(engine.mark_sent(AccountId(account_id), id).await?)
}

/// Removes a refused or uncertain message from the queue. It returns to the stored
/// drafts; the result names the draft to reopen.
#[tauri::command]
#[specta::specta]
pub async fn discard_outgoing(
    account_id: u32,
    outgoing_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<RestoredDraft, CommandError> {
    let engine = mail.engine();
    let id = parse_outgoing_id(&outgoing_id)?;
    let restored = engine.discard_outgoing(AccountId(account_id), id).await?;
    Ok(restored.into())
}

#[cfg(test)]
mod tests {
    use hotkey_engine::DEFAULT_UNDO_WINDOW;

    use super::*;
    use crate::drafts::Draft;
    use crate::test_mail::engine_with_mail;

    fn draft(to: &str) -> Draft {
        Draft {
            to: to.into(),
            subject: "Synthetic subject".into(),
            body: "Synthetic body".into(),
            ..Draft::default()
        }
    }

    /// Stores `draft` and queues it, as the composer does.
    async fn queue(
        engine: &Engine,
        account_id: u32,
        draft: Draft,
    ) -> Result<OutgoingMessage, CommandError> {
        let draft_id = engine
            .save_draft(AccountId(account_id), None, &draft.into())
            .await?;
        queue_draft(
            engine,
            account_id,
            &draft_id.0.to_string(),
            DEFAULT_UNDO_WINDOW,
        )
        .await
    }

    #[tokio::test]
    async fn a_queued_message_can_be_undone_and_returns_to_the_stored_drafts()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 0)]).await?;
        let engine = &mail.engine;

        let queued = queue(engine, 1, draft("someone@example.test"))
            .await
            .map_err(|_| "queueing")?;

        assert_eq!(queued.state, OutgoingStatus::Scheduled);
        assert!(queued.can_undo);
        assert!(!queued.can_send_again && !queued.can_mark_sent && !queued.can_discard);
        let listed = engine.outgoing(AccountId(1)).await?;
        assert_eq!(listed.len(), 1);
        let listed_entry = listed.into_iter().next().ok_or("an entry")?;
        assert!(OutgoingMessage::from(listed_entry) == queued);

        let id = parse_outgoing_id(&queued.id).map_err(|_| "the outgoing id")?;
        assert!(
            engine.drafts(AccountId(1)).await?.is_empty(),
            "a queued message is no longer a draft"
        );

        let restored = RestoredDraft::from(engine.cancel_send(AccountId(1), id).await?);
        assert!(restored.draft == draft("someone@example.test"));
        assert!(engine.outgoing(AccountId(1)).await?.is_empty());
        let stored = engine.drafts(AccountId(1)).await?;
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].id.0.to_string(), restored.id);
        Ok(())
    }

    #[tokio::test]
    async fn the_undo_window_ends_where_the_engine_says() -> Result<(), Box<dyn std::error::Error>>
    {
        let mail = engine_with_mail(&[(1, 0)]).await?;
        let before = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();

        let queued = queue(&mail.engine, 1, draft("someone@example.test"))
            .await
            .map_err(|_| "queueing")?;

        let send_after: u128 = queued.send_after.parse()?;
        let window = DEFAULT_UNDO_WINDOW.as_millis();
        assert!(send_after >= before + window);
        assert!(send_after <= before + window + 5_000);
        Ok(())
    }

    #[tokio::test]
    async fn sending_rejects_unreadable_or_missing_recipients_and_unknown_drafts()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 0)]).await?;
        let engine = &mail.engine;

        for recipients in ["", "not an address", "a@example.test, <"] {
            assert!(
                matches!(
                    queue(engine, 1, draft(recipients)).await,
                    Err(CommandError::InvalidRecipients)
                ),
                "{recipients:?} must be rejected"
            );
        }
        // A refused send leaves the draft stored, so no text is lost.
        assert_eq!(engine.drafts(AccountId(1)).await?.len(), 3);
        for unknown in ["999", "not-an-id"] {
            assert!(matches!(
                queue_draft(engine, 1, unknown, DEFAULT_UNDO_WINDOW).await,
                Err(CommandError::OperationUnavailable)
            ));
        }
        assert!(matches!(
            queue_draft(engine, 99, "1", DEFAULT_UNDO_WINDOW).await,
            Err(CommandError::UnknownAccount)
        ));
        assert!(engine.outgoing(AccountId(1)).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn decisions_that_the_engine_does_not_allow_yet_are_refused()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 0)]).await?;
        let engine = &mail.engine;
        let queued = queue(engine, 1, draft("someone@example.test"))
            .await
            .map_err(|_| "queueing")?;
        let id = parse_outgoing_id(&queued.id).map_err(|_| "the outgoing id")?;

        // A message that is merely waiting was neither refused nor left uncertain.
        for result in [
            engine.send_again(AccountId(1), id).await,
            engine.mark_sent(AccountId(1), id).await,
            engine.discard_outgoing(AccountId(1), id).await.map(|_| ()),
        ] {
            assert!(matches!(
                CommandError::from(result.expect_err("the decision is not available yet")),
                CommandError::OperationUnavailable
            ));
        }
        assert_eq!(engine.outgoing(AccountId(1)).await?.len(), 1);
        Ok(())
    }

    #[test]
    fn decision_flags_follow_the_delivery_state() {
        let entry = |state| OutgoingEntry {
            id: OutgoingId(7),
            state,
            subject: String::new(),
            recipients: String::new(),
            send_after: 0,
        };
        let flags = |state| {
            let message = OutgoingMessage::from(entry(state));
            (
                message.can_undo,
                message.can_send_again,
                message.can_mark_sent,
                message.can_discard,
            )
        };

        assert_eq!(flags(OutgoingState::Scheduled), (true, false, false, false));
        assert_eq!(flags(OutgoingState::Sending), (false, false, false, false));
        assert_eq!(flags(OutgoingState::Sent), (false, false, false, false));
        assert_eq!(flags(OutgoingState::Failed), (false, true, false, true));
        assert_eq!(flags(OutgoingState::Uncertain), (false, true, true, true));
    }

    #[test]
    fn outgoing_ids_must_be_positive_integers_from_rust() {
        assert!(matches!(parse_outgoing_id("12"), Ok(OutgoingId(12))));
        for invalid in ["", "0", "-3", "1.5", "abc", "9223372036854775808"] {
            assert!(
                matches!(
                    parse_outgoing_id(invalid),
                    Err(CommandError::OperationUnavailable)
                ),
                "{invalid:?} must be rejected"
            );
        }
    }
}
