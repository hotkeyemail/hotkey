//! The transport form of one whole message, and asking for a body that has not
//! downloaded yet.
//!
//! List rows (`commands::Message`) never carry the body; the reader gets it with the
//! thread. Opening a message does not mark it read: the interface sends the ordinary
//! `organize_message` read-state change.
use std::sync::Arc;

use hotkey_engine::{AccountId, Engine, MessageId};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::{CommandError, EmailAddress};

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageRequest {
    account_id: u32,
    message_id: u32,
}

/// One whole message for the reader. Message content: no `Debug`.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MessageDetail {
    id: u32,
    sender: EmailAddress,
    to: Vec<EmailAddress>,
    cc: Vec<EmailAddress>,
    subject: String,
    /// Plain text. Empty while `body_complete` is false.
    body: String,
    html: Option<String>,
    body_complete: bool,
    /// Unix milliseconds, carried as a string to preserve the engine's integer.
    received_at: String,
    unread: bool,
    starred: bool,
    mailbox_ids: Vec<u32>,
}

impl MessageDetail {
    /// `html` is the sanitized HTML of the same message, when it has any.
    pub(crate) fn new(message: hotkey_engine::Message, html: Option<String>) -> Self {
        Self {
            id: message.id.0,
            sender: message.sender.into(),
            to: message.to.into_iter().map(EmailAddress::from).collect(),
            cc: message.cc.into_iter().map(EmailAddress::from).collect(),
            subject: message.subject,
            body: message.body,
            html,
            body_complete: message.body_complete,
            received_at: message.received_at.to_string(),
            unread: message.state.unread,
            starred: message.state.starred,
            mailbox_ids: message.mailboxes.iter().map(|mailbox| mailbox.0).collect(),
        }
    }
}

/// Asks for a message's missing body now. The download runs in the background;
/// the reader sees the body when the mail-changed event arrives.
#[tauri::command]
#[specta::specta]
pub async fn request_message_body(
    request: MessageRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    request_body(mail.engine(), request).await
}

async fn request_body(engine: &Engine, request: MessageRequest) -> Result<(), CommandError> {
    engine
        .request_body(AccountId(request.account_id), MessageId(request.message_id))
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_reader_gets_the_whole_message_with_its_html()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 1)]).await?;
        let message = mail.engine.message(AccountId(1), MessageId(1)).await?;

        let detail = MessageDetail::new(message, Some("<p>Synthetic</p>".into()));

        assert_eq!(
            serde_json::to_value(detail)?,
            serde_json::json!({
                "id": 1,
                "sender": { "name": "Sender 1", "address": "sender1@example.test" },
                "to": [],
                "cc": [],
                "subject": "Subject 1",
                "body": "Synthetic body",
                "html": "<p>Synthetic</p>",
                "bodyComplete": true,
                "receivedAt": "-1",
                "unread": true,
                "starred": false,
                "mailboxIds": [1],
            })
        );
        Ok(())
    }

    #[tokio::test]
    async fn asking_for_a_body_names_a_message_that_exists()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 1)]).await?;
        let ask = |account_id, message_id| {
            request_body(
                &mail.engine,
                MessageRequest {
                    account_id,
                    message_id,
                },
            )
        };

        // A body that is already stored needs no download, and asking is no error.
        assert!(ask(1, 1).await.is_ok());
        assert!(matches!(
            ask(1, 999).await,
            Err(CommandError::MessageNotFound)
        ));
        assert!(matches!(
            ask(99, 1).await,
            Err(CommandError::UnknownAccount)
        ));
        Ok(())
    }
}
