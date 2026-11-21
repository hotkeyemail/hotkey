//! Transport for reading one message: its body and recipients, and asking for a body
//! that has not downloaded yet.
//!
//! List rows (`commands::Message`) never carry the body; the reader asks for the
//! open message here. Opening a message does not mark it read: the interface sends
//! the ordinary `organize_message` read-state change.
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
    pub(crate) html: Option<String>,
    body_complete: bool,
    /// Unix milliseconds, carried as a string to preserve the engine's integer.
    received_at: String,
    /// The provider reported a passing DMARC check for the sender's own domain.
    sender_authenticated: bool,
    unread: bool,
    starred: bool,
    mailbox_ids: Vec<u32>,
}

impl From<hotkey_engine::Message> for MessageDetail {
    fn from(message: hotkey_engine::Message) -> Self {
        Self {
            id: message.id.0,
            sender: message.sender.into(),
            to: message.to.into_iter().map(EmailAddress::from).collect(),
            cc: message.cc.into_iter().map(EmailAddress::from).collect(),
            subject: message.subject,
            body: message.body,
            html: None,
            body_complete: message.body_complete,
            received_at: message.received_at.to_string(),
            sender_authenticated: message.sender_authenticated,
            unread: message.state.unread,
            starred: message.state.starred,
            mailbox_ids: message.mailboxes.iter().map(|mailbox| mailbox.0).collect(),
        }
    }
}

/// Reads one message from the account's local database. Never touches the network.
#[tauri::command]
#[specta::specta]
pub async fn message(
    request: MessageRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<MessageDetail, CommandError> {
    let engine = mail.engine();
    read_message(engine, request).await
}

async fn read_message(
    engine: &Engine,
    request: MessageRequest,
) -> Result<MessageDetail, CommandError> {
    let message = engine
        .message(AccountId(request.account_id), MessageId(request.message_id))
        .await?;
    let mut detail = MessageDetail::from(message);
    detail.html = engine
        .message_html(AccountId(request.account_id), MessageId(request.message_id))
        .await?;
    Ok(detail)
}

/// Asks for a message's missing body now. The download runs in the background;
/// the reader sees the body when the mail-changed event arrives.
#[tauri::command]
#[specta::specta]
pub async fn request_message_body(
    request: MessageRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    engine
        .request_body(AccountId(request.account_id), MessageId(request.message_id))
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_reader_reads_one_message_and_unknown_ones_fail_safely()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 3)]).await?;
        let found = read_message(
            &mail.engine,
            MessageRequest {
                account_id: 1,
                message_id: 1,
            },
        )
        .await
        .map_err(|_| "the message")?;
        assert_eq!(found.subject, "Subject 1");
        assert_eq!(found.body, "Synthetic body");
        assert!(found.body_complete);

        let missing = read_message(
            &mail.engine,
            MessageRequest {
                account_id: 1,
                message_id: 999,
            },
        )
        .await;
        assert!(matches!(missing, Err(CommandError::MessageNotFound)));
        Ok(())
    }
}
