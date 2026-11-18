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
    DuplicateAccount,
    ReadUnavailable,
    MessageNotFound,
    SourceUnavailable,
    PreviewTooLarge,
    SessionUnavailable,
}

impl From<hotkey_engine::Error> for CommandError {
    fn from(error: hotkey_engine::Error) -> Self {
        match error {
            hotkey_engine::Error::InvalidPage => Self::InvalidPage,
            hotkey_engine::Error::UnknownAccount => Self::UnknownAccount,
            hotkey_engine::Error::DuplicateAccount => Self::DuplicateAccount,
            hotkey_engine::Error::ReadUnavailable => Self::ReadUnavailable,
            hotkey_engine::Error::MessageNotFound => Self::MessageNotFound,
            hotkey_engine::Error::SourceUnavailable => Self::SourceUnavailable,
            hotkey_engine::Error::PreviewTooLarge => Self::PreviewTooLarge,
            hotkey_engine::Error::SessionUnavailable => Self::SessionUnavailable,
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn accounts(engine: tauri::State<'_, Engine>) -> Result<Vec<Account>, CommandError> {
    Ok(engine
        .accounts()
        .into_iter()
        .map(|account| Account {
            id: account.id.0,
            label: account.label,
            provider_label: account.provider_label,
            can_read_inbox: account.capabilities.read_inbox,
        })
        .collect())
}

// This bounded, generated-on-demand fixture query does no I/O and starts no
// background work. Revisit execution/concurrency before introducing storage.
#[tauri::command]
#[specta::specta]
pub async fn inbox(
    request: InboxRequest,
    engine: tauri::State<'_, Engine>,
) -> Result<Page, CommandError> {
    query_inbox(&engine, request)
}

fn query_inbox(engine: &Engine, request: InboxRequest) -> Result<Page, CommandError> {
    let page = engine.inbox(
        AccountId(request.account_id),
        PageRequest::new(request.offset, request.limit)?,
    )?;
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
                unread: message.unread,
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_requests_preserve_validation_and_account_routing() -> Result<(), hotkey_engine::Error> {
        let engine = hotkey_engine::synthetic::demo_engine()?;
        assert!(matches!(
            query_inbox(
                &engine,
                InboxRequest {
                    account_id: 1,
                    offset: 0,
                    limit: 101
                }
            ),
            Err(CommandError::InvalidPage)
        ));
        assert!(matches!(
            query_inbox(
                &engine,
                InboxRequest {
                    account_id: 99,
                    offset: 0,
                    limit: 10
                }
            ),
            Err(CommandError::UnknownAccount)
        ));
        let result = query_inbox(
            &engine,
            InboxRequest {
                account_id: 2,
                offset: 120,
                limit: 10,
            },
        );
        assert!(matches!(result, Ok(Page { total: 125, messages }) if messages.len() == 5));
        Ok(())
    }
}
