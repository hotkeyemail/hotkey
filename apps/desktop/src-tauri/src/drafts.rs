//! Transport for durable drafts: saving what the person is writing, listing the
//! stored drafts, reopening one, and throwing one away.
//!
//! The engine owns storage and the provider sync. A returned draft ID means the
//! draft is stored on this device (never that the provider has it), which is the only
//! thing the composer may call "saved".
use std::sync::Arc;

use hotkey_engine::{AccountId, DraftEntry, DraftId, Engine, MessageId};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;

/// What the person writes. Recipient fields are comma-separated text as typed; the
/// engine reads and checks them only when the message is sent. Message content: no
/// `Debug`.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub body: String,
    pub body_html_v1: Option<String>,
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
            body_html_v1: draft.body_html_v1,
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
            body_html_v1: draft.body_html_v1,
            in_reply_to: draft.in_reply_to.map(|message| message.0),
        }
    }
}

/// A stored draft put back among the drafts by an undo or a discard from the outgoing
/// queue. The composer reopens it by `id`, so the provider copy is not duplicated.
/// Message content: no `Debug`.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RestoredDraft {
    /// Opaque; send it back to name this draft.
    pub id: String,
    pub draft: Draft,
}

impl From<hotkey_engine::RestoredDraft> for RestoredDraft {
    fn from(restored: hotkey_engine::RestoredDraft) -> Self {
        Self {
            id: restored.id.0.to_string(),
            draft: restored.draft.into(),
        }
    }
}

/// One stored draft for a list. Message content: no `Debug`.
#[derive(PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DraftSummary {
    /// Opaque; send it back to name this draft.
    id: String,
    subject: String,
    /// The To line as the person typed it.
    recipients: String,
    /// When it was last edited, in Unix milliseconds, carried as a string to
    /// preserve the engine's integer.
    updated_at: String,
    /// Whether the provider holds the draft as last edited. A draft saved a moment ago
    /// is stored on this device only until the engine has pushed it.
    on_provider: bool,
}

impl From<DraftEntry> for DraftSummary {
    fn from(entry: DraftEntry) -> Self {
        Self {
            id: entry.id.0.to_string(),
            subject: entry.subject,
            recipients: entry.recipients,
            updated_at: entry.updated_at.to_string(),
            on_provider: entry.on_provider,
        }
    }
}

/// Parses an ID returned in [`DraftSummary::id`] or [`RestoredDraft::id`]. Anything
/// else did not come from Rust, so it names no draft.
pub fn parse_draft_id(value: &str) -> Result<DraftId, CommandError> {
    match value.parse::<i64>() {
        Ok(id) if id > 0 => Ok(DraftId(id)),
        _ => Err(CommandError::OperationUnavailable),
    }
}

/// Stores `draft`, creating it when `draft_id` is `null`, and returns its ID. The
/// draft is on this device before this returns; it reaches the provider a few
/// seconds after the last edit. Only the size is checked: a draft may be half written.
#[tauri::command]
#[specta::specta]
pub async fn save_draft(
    account_id: u32,
    draft_id: Option<String>,
    draft: Draft,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<String, CommandError> {
    let engine = mail.engine();
    store_draft(engine, account_id, draft_id.as_deref(), draft).await
}

async fn store_draft(
    engine: &Engine,
    account_id: u32,
    draft_id: Option<&str>,
    draft: Draft,
) -> Result<String, CommandError> {
    let existing = draft_id.map(parse_draft_id).transpose()?;
    let saved = engine
        .save_draft(AccountId(account_id), existing, &draft.into())
        .await?;
    Ok(saved.0.to_string())
}

/// The account's stored drafts, most recently edited first.
#[tauri::command]
#[specta::specta]
pub async fn list_drafts(
    account_id: u32,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Vec<DraftSummary>, CommandError> {
    let engine = mail.engine();
    let entries = engine.drafts(AccountId(account_id)).await?;
    Ok(entries.into_iter().map(DraftSummary::from).collect())
}

/// One stored draft, to open in the composer.
#[tauri::command]
#[specta::specta]
pub async fn get_draft(
    account_id: u32,
    draft_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Draft, CommandError> {
    let engine = mail.engine();
    let id = parse_draft_id(&draft_id)?;
    Ok(engine.draft(AccountId(account_id), id).await?.into())
}

/// Throws a stored draft away, and has the provider's copy deleted.
#[tauri::command]
#[specta::specta]
pub async fn discard_draft(
    account_id: u32,
    draft_id: String,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    let id = parse_draft_id(&draft_id)?;
    Ok(engine
        .discard_draft_by_id(AccountId(account_id), id)
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mail::engine_with_mail;

    fn draft(subject: &str) -> Draft {
        Draft {
            to: "someone@example.test".into(),
            subject: subject.into(),
            body: "Synthetic body".into(),
            ..Draft::default()
        }
    }

    #[tokio::test]
    async fn a_saved_draft_is_listed_reopened_updated_and_discarded()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 0)]).await?;
        let engine = &mail.engine;

        let id = store_draft(engine, 1, None, draft("First"))
            .await
            .map_err(|_| "creating")?;
        let again = store_draft(engine, 1, Some(&id), draft("Second"))
            .await
            .map_err(|_| "updating")?;
        assert_eq!(again, id, "saving a stored draft keeps its identity");

        let listed: Vec<DraftSummary> = engine
            .drafts(AccountId(1))
            .await?
            .into_iter()
            .map(DraftSummary::from)
            .collect();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, id);
        assert_eq!(listed[0].subject, "Second");
        assert!(!listed[0].on_provider, "nothing has pushed it yet");

        let reopened = Draft::from(
            engine
                .draft(
                    AccountId(1),
                    parse_draft_id(&id).map_err(|_| "the draft id")?,
                )
                .await?,
        );
        assert!(reopened == draft("Second"));

        engine
            .discard_draft_by_id(
                AccountId(1),
                parse_draft_id(&id).map_err(|_| "the draft id")?,
            )
            .await?;
        assert!(engine.drafts(AccountId(1)).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn saving_a_discarded_draft_or_an_oversized_one_is_refused()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 0)]).await?;
        let engine = &mail.engine;
        let id = store_draft(engine, 1, None, draft("Kept"))
            .await
            .map_err(|_| "creating")?;
        engine
            .discard_draft_by_id(
                AccountId(1),
                parse_draft_id(&id).map_err(|_| "the draft id")?,
            )
            .await?;

        assert!(matches!(
            store_draft(engine, 1, Some(&id), draft("Late edit")).await,
            Err(CommandError::OperationUnavailable)
        ));
        let oversized = Draft {
            body: "x".repeat(2 * 1024 * 1024),
            ..draft("Large")
        };
        assert!(matches!(
            store_draft(engine, 1, None, oversized).await,
            Err(CommandError::MessageTooLarge)
        ));
        assert!(matches!(
            store_draft(engine, 99, None, draft("Nowhere")).await,
            Err(CommandError::UnknownAccount)
        ));
        assert!(engine.drafts(AccountId(1)).await?.is_empty());
        Ok(())
    }

    #[test]
    fn draft_ids_must_be_positive_integers_from_rust() {
        assert!(matches!(parse_draft_id("12"), Ok(DraftId(12))));
        for invalid in ["", "0", "-3", "1.5", "abc", "9223372036854775808"] {
            assert!(
                matches!(
                    parse_draft_id(invalid),
                    Err(CommandError::OperationUnavailable)
                ),
                "{invalid:?} must be rejected"
            );
        }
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
