//! Transport for sending mail: queueing a message behind its undo window, listing
//! what is outgoing, and the person's decisions about it (undo, send again, mark as
//! sent, discard).
//!
//! The engine owns the delivery rules. A returned `Scheduled` entry means the finished
//! message is stored locally and will be sent when its undo window ends; it never
//! means the provider has accepted it.
use std::sync::Arc;
use std::time::Duration;

use hotkey_engine::{
    AccountId, DEFAULT_UNDO_WINDOW, Engine, MessageId, OutgoingEntry, OutgoingId, OutgoingState,
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;

/// What the person writes. Recipient fields are comma-separated text as typed; the
/// engine reads and checks them when the message is sent. Message content: no `Debug`.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub body: String,
    /// The message this one answers; it threads the reply.
    pub in_reply_to: Option<u32>,
}

impl From<Draft> for hotkey_engine::Draft {
    fn from(draft: Draft) -> Self {
        Self {
            to: draft.to,
            cc: draft.cc,
            bcc: draft.bcc,
            subject: draft.subject,
            body: draft.body,
            in_reply_to: draft.in_reply_to.map(MessageId),
        }
    }
}

impl From<hotkey_engine::Draft> for Draft {
    fn from(draft: hotkey_engine::Draft) -> Self {
        Self {
            to: draft.to,
            cc: draft.cc,
            bcc: draft.bcc,
            subject: draft.subject,
            body: draft.body,
            in_reply_to: draft.in_reply_to.map(|message| message.0),
        }
    }
}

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

/// The engine's delivery wait: its default, or a number of seconds the engine caps.
fn undo_window(seconds: Option<u32>) -> Duration {
    seconds.map_or(DEFAULT_UNDO_WINDOW, |seconds| {
        Duration::from_secs(u64::from(seconds))
    })
}

/// Parses an ID returned in [`OutgoingMessage::id`]. Anything else did not come from
/// Rust, so it names no message.
fn parse_outgoing_id(value: &str) -> Result<OutgoingId, CommandError> {
    match value.parse::<i64>() {
        Ok(id) if id > 0 => Ok(OutgoingId(id)),
        _ => Err(CommandError::OperationUnavailable),
    }
}

/// Queues `draft` to be sent after the undo window (the engine's default when
/// `undo_window_seconds` is `null`). The finished message is stored before this
/// returns, so it is sent even if the app quits meanwhile.
#[tauri::command]
#[specta::specta]
pub async fn send_message(
    account_id: u32,
    draft: Draft,
    undo_window_seconds: Option<u32>,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<OutgoingMessage, CommandError> {
    let draft = hotkey_engine::Draft::from(draft);
    let window = undo_window(undo_window_seconds);
    let entry = engine.send(AccountId(account_id), &draft, window).await?;
    Ok(entry.into())
}

/// Everything unsent for the account, then recently sent mail, newest first.
#[tauri::command]
#[specta::specta]
pub async fn outgoing_messages(
    account_id: u32,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<Vec<OutgoingMessage>, CommandError> {
    let entries = engine.outgoing(AccountId(account_id)).await?;
    Ok(entries.into_iter().map(OutgoingMessage::from).collect())
}

/// Takes a message back while it still waits for its undo window to end, and returns
/// its draft.
#[tauri::command]
#[specta::specta]
pub async fn undo_send(
    account_id: u32,
    outgoing_id: String,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<Draft, CommandError> {
    let id = parse_outgoing_id(&outgoing_id)?;
    Ok(engine
        .cancel_send(AccountId(account_id), id)
        .await?
        .draft
        .into())
}

/// Sends a refused or uncertain message again. For an uncertain one this is the
/// person's explicit choice to risk a duplicate.
#[tauri::command]
#[specta::specta]
pub async fn send_again(
    account_id: u32,
    outgoing_id: String,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<(), CommandError> {
    let id = parse_outgoing_id(&outgoing_id)?;
    Ok(engine.send_again(AccountId(account_id), id).await?)
}

/// Records the person's word that an uncertain message did go out.
#[tauri::command]
#[specta::specta]
pub async fn mark_sent(
    account_id: u32,
    outgoing_id: String,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<(), CommandError> {
    let id = parse_outgoing_id(&outgoing_id)?;
    Ok(engine.mark_sent(AccountId(account_id), id).await?)
}

/// Removes a refused or uncertain message from the queue and returns its draft.
#[tauri::command]
#[specta::specta]
pub async fn discard_outgoing(
    account_id: u32,
    outgoing_id: String,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<Draft, CommandError> {
    let id = parse_outgoing_id(&outgoing_id)?;
    let draft = engine.discard_outgoing(AccountId(account_id), id).await?;
    Ok(draft.draft.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mail::engine_with_mail;

    fn draft(to: &str) -> Draft {
        Draft {
            to: to.into(),
            subject: "Synthetic subject".into(),
            body: "Synthetic body".into(),
            ..Draft::default()
        }
    }

    async fn queue(
        engine: &Engine,
        account_id: u32,
        draft: Draft,
    ) -> Result<OutgoingMessage, CommandError> {
        let draft = hotkey_engine::Draft::from(draft);
        let entry = engine
            .send(AccountId(account_id), &draft, undo_window(None))
            .await?;
        Ok(entry.into())
    }

    #[tokio::test]
    async fn a_queued_message_can_be_undone_and_returns_its_draft()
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
        let restored = Draft::from(engine.cancel_send(AccountId(1), id).await?.draft);
        assert!(restored == draft("someone@example.test"));
        assert!(engine.outgoing(AccountId(1)).await?.is_empty());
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
    async fn sending_rejects_unreadable_or_missing_recipients_and_unknown_accounts()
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
        assert!(matches!(
            queue(engine, 99, draft("someone@example.test")).await,
            Err(CommandError::UnknownAccount)
        ));
        let oversized = Draft {
            body: "x".repeat(2 * 1024 * 1024),
            ..draft("someone@example.test")
        };
        assert!(matches!(
            queue(engine, 1, oversized).await,
            Err(CommandError::MessageTooLarge)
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

    #[test]
    fn the_undo_window_defaults_to_the_engines() {
        assert_eq!(undo_window(None), DEFAULT_UNDO_WINDOW);
        assert_eq!(undo_window(Some(0)), Duration::ZERO);
        assert_eq!(undo_window(Some(30)), Duration::from_secs(30));
    }

    #[test]
    fn drafts_use_the_documented_wire_format() -> Result<(), serde_json::Error> {
        let draft: Draft = serde_json::from_str(
            r#"{"to":"a@example.test","cc":"","bcc":"","subject":"S","body":"B","inReplyTo":4}"#,
        )?;
        assert_eq!(draft.in_reply_to, Some(4));
        let unknown_field = serde_json::from_str::<Draft>(
            r#"{"to":"","cc":"","bcc":"","subject":"","body":"","inReplyTo":null,"from":"x"}"#,
        );
        assert!(unknown_field.is_err());
        Ok(())
    }
}
