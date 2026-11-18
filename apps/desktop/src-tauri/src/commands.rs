use std::sync::Arc;

use hotkey_engine::{AccountId, Engine, PageRequest};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    id: u32,
    label: String,
    provider_label: String,
    can_read_inbox: bool,
    can_organize: bool,
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InboxRequest {
    account_id: u32,
    offset: u32,
    limit: u32,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    id: u32,
    sender: String,
    subject: String,
    body: String,
    unread: bool,
}

#[derive(Serialize, Type)]
pub struct Page {
    messages: Vec<Message>,
    total: u32,
}

#[derive(Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CommandError {
    InvalidPage,
    UnknownAccount,
    ReadUnavailable,
    MessageNotFound,
    MailboxNotFound,
    SourceUnavailable,
    PreviewTooLarge,
    SessionUnavailable,
    OrganizeUnavailable,
}

impl From<hotkey_engine::Error> for CommandError {
    fn from(error: hotkey_engine::Error) -> Self {
        match error {
            hotkey_engine::Error::InvalidPage => Self::InvalidPage,
            hotkey_engine::Error::UnknownAccount => Self::UnknownAccount,
            hotkey_engine::Error::ReadUnavailable => Self::ReadUnavailable,
            hotkey_engine::Error::MessageNotFound => Self::MessageNotFound,
            hotkey_engine::Error::MailboxNotFound => Self::MailboxNotFound,
            hotkey_engine::Error::SourceUnavailable => Self::SourceUnavailable,
            hotkey_engine::Error::PreviewTooLarge => Self::PreviewTooLarge,
            hotkey_engine::Error::SessionUnavailable => Self::SessionUnavailable,
            hotkey_engine::Error::OrganizeUnavailable => Self::OrganizeUnavailable,
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn accounts(engine: tauri::State<'_, Arc<Engine>>) -> Result<Vec<Account>, CommandError> {
    Ok(engine
        .accounts()
        .into_iter()
        .map(|account| Account {
            id: account.id.0,
            label: account.label,
            provider_label: account.provider_label,
            can_read_inbox: account.capabilities.read_inbox,
            can_organize: account.capabilities.organize,
        })
        .collect())
}

// A bounded page read from the account's local database; it starts no background
// work and never touches the network.
#[tauri::command]
#[specta::specta]
pub async fn inbox(
    request: InboxRequest,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<Page, CommandError> {
    query_inbox(&engine, request).await
}

async fn query_inbox(engine: &Engine, request: InboxRequest) -> Result<Page, CommandError> {
    let page = engine
        .inbox(
            AccountId(request.account_id),
            PageRequest::new(request.offset, request.limit)?,
        )
        .await?;
    Ok(Page {
        total: page.total,
        messages: page
            .messages
            .into_iter()
            .map(|message| Message {
                id: message.id.0,
                sender: message.sender,
                subject: message.subject,
                body: message.body,
                unread: message.state.unread,
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ipc_requests_preserve_validation_and_account_routing()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 3), (2, 125)]).await?;
        let engine = &mail.engine;
        assert!(matches!(
            query_inbox(
                engine,
                InboxRequest {
                    account_id: 1,
                    offset: 0,
                    limit: 101
                }
            )
            .await,
            Err(CommandError::InvalidPage)
        ));
        assert!(matches!(
            query_inbox(
                engine,
                InboxRequest {
                    account_id: 99,
                    offset: 0,
                    limit: 10
                }
            )
            .await,
            Err(CommandError::UnknownAccount)
        ));
        let result = query_inbox(
            engine,
            InboxRequest {
                account_id: 2,
                offset: 120,
                limit: 10,
            },
        )
        .await;
        assert!(matches!(result, Ok(Page { total: 125, messages }) if messages.len() == 5));
        Ok(())
    }
}
