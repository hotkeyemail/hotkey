//! Transport for starting a reply, reply-all or forward from a stored message.
//!
//! The engine fills in the recipients, subject and threading; the composer starts
//! from the returned draft. Nothing is stored until the composer saves it.
use std::sync::Arc;

use hotkey_engine::{AccountId, Engine, MessageId, MessageTarget};
use hotkey_mail::MailRuntime;
use serde::Deserialize;
use specta::Type;

use crate::commands::CommandError;
use crate::drafts::Draft;

#[derive(Clone, Copy, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ReplyMode {
    Reply,
    All,
    Forward,
}

impl From<ReplyMode> for hotkey_engine::ReplyMode {
    fn from(mode: ReplyMode) -> Self {
        match mode {
            ReplyMode::Reply => Self::Reply,
            ReplyMode::All => Self::All,
            ReplyMode::Forward => Self::Forward,
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn draft_reply(
    account_id: u32,
    message_id: u32,
    mode: ReplyMode,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Draft, CommandError> {
    let engine = mail.engine();
    start_draft(engine, account_id, message_id, mode).await
}

async fn start_draft(
    engine: &Engine,
    account_id: u32,
    message_id: u32,
    mode: ReplyMode,
) -> Result<Draft, CommandError> {
    let target = MessageTarget {
        account_id: AccountId(account_id),
        message_id: MessageId(message_id),
    };
    Ok(engine.draft_reply(target, mode.into()).await?.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mail::engine_with_mail;

    #[tokio::test]
    async fn a_reply_is_threaded_under_the_message_and_a_forward_starts_a_new_conversation()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2)]).await?;
        let engine = &mail.engine;

        let reply = start_draft(engine, 1, 2, ReplyMode::Reply)
            .await
            .map_err(|_| "the reply")?;
        let forward = start_draft(engine, 1, 2, ReplyMode::Forward)
            .await
            .map_err(|_| "the forward")?;

        assert_eq!(reply.subject, "Re: Subject 2");
        assert_eq!(reply.in_reply_to, Some(2));
        assert_eq!(forward.subject, "Fwd: Subject 2");
        assert_eq!(forward.in_reply_to, None);
        assert!(forward.body.contains("Forwarded message"));
        Ok(())
    }

    #[tokio::test]
    async fn drafting_an_unknown_message_or_account_fails() -> Result<(), Box<dyn std::error::Error>>
    {
        let mail = engine_with_mail(&[(1, 1)]).await?;
        let engine = &mail.engine;

        assert!(matches!(
            start_draft(engine, 1, 999, ReplyMode::All).await,
            Err(CommandError::MessageNotFound)
        ));
        assert!(matches!(
            start_draft(engine, 99, 1, ReplyMode::Reply).await,
            Err(CommandError::UnknownAccount)
        ));
        Ok(())
    }
}
