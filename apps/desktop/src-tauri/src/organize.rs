//! Transport for the engine's organizing commands (archive, trash, read state).
//!
//! A `recorded` outcome means the change is saved locally; it does not mean the
//! provider has applied it.
use std::sync::Arc;

use hotkey_engine::{AccountId, Engine, MessageId, MessageTarget, OperationId};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;

#[derive(Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Folder {
    Inbox,
    Archive,
    Trash,
}

#[derive(Clone, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    Move {
        folder: Folder,
    },
    SetUnread {
        unread: bool,
    },
    /// A receipt from an earlier command. The engine resolves the inverse.
    #[serde(rename_all = "camelCase")]
    Undo {
        operation_id: String,
    },
}

#[derive(Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OrganizeRequest {
    account_id: u32,
    message_id: u32,
    change: Change,
}

#[derive(Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OrganizeOutcome {
    /// The message was already in the requested state.
    Unchanged,
    /// Sending `undo` back to the engine cancels or compensates for the operation.
    #[serde(rename_all = "camelCase")]
    Recorded {
        operation_id: String,
        undo: OrganizeRequest,
    },
    Undone,
}

impl From<Folder> for hotkey_engine::Folder {
    fn from(folder: Folder) -> Self {
        match folder {
            Folder::Inbox => Self::Inbox,
            Folder::Archive => Self::Archive,
            Folder::Trash => Self::Trash,
        }
    }
}

impl TryFrom<OrganizeRequest> for hotkey_engine::Command {
    type Error = CommandError;

    fn try_from(request: OrganizeRequest) -> Result<Self, Self::Error> {
        let change = match request.change {
            Change::Move { folder } => hotkey_engine::Change::Move(folder.into()),
            Change::SetUnread { unread } => hotkey_engine::Change::SetUnread(unread),
            Change::Undo { operation_id } => {
                hotkey_engine::Change::Undo(parse_operation_id(&operation_id)?)
            }
        };
        Ok(Self {
            target: MessageTarget {
                account_id: AccountId(request.account_id),
                message_id: MessageId(request.message_id),
            },
            change,
        })
    }
}

pub(crate) fn parse_operation_id(value: &str) -> Result<OperationId, CommandError> {
    let id = value
        .parse::<i64>()
        .map_err(|_| CommandError::OperationUnavailable)?;
    if id <= 0 {
        return Err(CommandError::OperationUnavailable);
    }
    Ok(OperationId(id))
}

impl From<hotkey_engine::Outcome> for OrganizeOutcome {
    fn from(outcome: hotkey_engine::Outcome) -> Self {
        match outcome {
            hotkey_engine::Outcome::Unchanged => Self::Unchanged,
            hotkey_engine::Outcome::Undone => Self::Undone,
            hotkey_engine::Outcome::Recorded { operation_id, undo } => Self::Recorded {
                operation_id: operation_id.0.to_string(),
                undo: OrganizeRequest {
                    account_id: undo.target.account_id.0,
                    message_id: undo.target.message_id.0,
                    change: Change::Undo {
                        operation_id: operation_id.0.to_string(),
                    },
                },
            },
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn organize_message(
    request: OrganizeRequest,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<OrganizeOutcome, CommandError> {
    let outcome = engine.execute(request.try_into()?).await?;
    Ok(outcome.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(account_id: u32, message_id: u32) -> OrganizeRequest {
        OrganizeRequest {
            account_id,
            message_id,
            change: Change::Move {
                folder: Folder::Archive,
            },
        }
    }

    #[tokio::test]
    async fn requests_round_trip_through_the_engine_with_their_undo()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 2)]).await?;
        let engine = &mail.engine;
        let outcome = engine
            .execute(archive(1, 1).try_into().map_err(|_| "invalid request")?)
            .await?
            .into();
        let OrganizeOutcome::Recorded { undo, operation_id } = outcome else {
            panic!("archiving an inbox message must record a change");
        };
        assert_eq!((undo.account_id, undo.message_id), (1, 1));
        let Change::Undo {
            operation_id: undo_id,
        } = &undo.change
        else {
            panic!("undo must reference the saved operation");
        };
        assert_eq!(undo_id, &operation_id);

        let repeated = engine
            .execute(archive(1, 1).try_into().map_err(|_| "invalid request")?)
            .await?
            .into();
        assert!(matches!(repeated, OrganizeOutcome::Unchanged));
        Ok(())
    }

    #[test]
    fn requests_use_the_documented_wire_format() -> Result<(), serde_json::Error> {
        let request: OrganizeRequest = serde_json::from_str(
            r#"{"accountId":2,"messageId":5,"change":{"kind":"setUnread","unread":false}}"#,
        )?;
        assert!(matches!(
            request.change,
            Change::SetUnread { unread: false }
        ));
        let unknown_field = serde_json::from_str::<OrganizeRequest>(
            r#"{"accountId":2,"messageId":5,"change":{"kind":"move","folder":"trash","x":1}}"#,
        );
        assert!(unknown_field.is_err());
        let undo: OrganizeRequest = serde_json::from_str(
            r#"{"accountId":2,"messageId":5,"change":{"kind":"undo","operationId":"7"}}"#,
        )?;
        assert!(matches!(
            undo.change,
            Change::Undo { ref operation_id } if operation_id == "7"
        ));
        Ok(())
    }
}
