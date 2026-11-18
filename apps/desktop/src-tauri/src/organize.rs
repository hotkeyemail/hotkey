//! Transport for the engine's organizing commands (archive, trash, read state).
//!
//! A `recorded` outcome means the change is saved locally; it does not mean the
//! provider has applied it.
use std::sync::Arc;

use hotkey_engine::{AccountId, Engine, MailboxId, MessageId, MessageTarget};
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
    /// Only produced by the engine as an undo; the frontend sends it back unchanged.
    #[serde(rename_all = "camelCase")]
    RestoreMailboxes {
        mailbox_ids: Vec<u32>,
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
    /// Sending `undo` back through `organize_message` restores the previous state.
    Recorded { undo: OrganizeRequest },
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

impl From<hotkey_engine::Folder> for Folder {
    fn from(folder: hotkey_engine::Folder) -> Self {
        match folder {
            hotkey_engine::Folder::Inbox => Self::Inbox,
            hotkey_engine::Folder::Archive => Self::Archive,
            hotkey_engine::Folder::Trash => Self::Trash,
        }
    }
}

impl From<Change> for hotkey_engine::Change {
    fn from(change: Change) -> Self {
        match change {
            Change::Move { folder } => Self::Move(folder.into()),
            Change::SetUnread { unread } => Self::SetUnread(unread),
            Change::RestoreMailboxes { mailbox_ids } => {
                Self::RestoreMailboxes(mailbox_ids.into_iter().map(MailboxId).collect())
            }
        }
    }
}

impl From<hotkey_engine::Change> for Change {
    fn from(change: hotkey_engine::Change) -> Self {
        match change {
            hotkey_engine::Change::Move(folder) => Self::Move {
                folder: folder.into(),
            },
            hotkey_engine::Change::SetUnread(unread) => Self::SetUnread { unread },
            hotkey_engine::Change::RestoreMailboxes(mailboxes) => Self::RestoreMailboxes {
                mailbox_ids: mailboxes.into_iter().map(|mailbox| mailbox.0).collect(),
            },
        }
    }
}

impl From<OrganizeRequest> for hotkey_engine::Command {
    fn from(request: OrganizeRequest) -> Self {
        Self {
            target: MessageTarget {
                account_id: AccountId(request.account_id),
                message_id: MessageId(request.message_id),
            },
            change: request.change.into(),
        }
    }
}

impl From<hotkey_engine::Command> for OrganizeRequest {
    fn from(command: hotkey_engine::Command) -> Self {
        Self {
            account_id: command.target.account_id.0,
            message_id: command.target.message_id.0,
            change: command.change.into(),
        }
    }
}

impl From<hotkey_engine::Outcome> for OrganizeOutcome {
    fn from(outcome: hotkey_engine::Outcome) -> Self {
        match outcome {
            hotkey_engine::Outcome::Unchanged => Self::Unchanged,
            hotkey_engine::Outcome::Recorded { undo } => Self::Recorded { undo: undo.into() },
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn organize_message(
    request: OrganizeRequest,
    engine: tauri::State<'_, Arc<Engine>>,
) -> Result<OrganizeOutcome, CommandError> {
    let outcome = engine.execute(request.into()).await?;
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
        let outcome = engine.execute(archive(1, 1).into()).await?.into();
        let OrganizeOutcome::Recorded { undo } = outcome else {
            panic!("archiving an inbox message must record a change");
        };
        assert_eq!((undo.account_id, undo.message_id), (1, 1));
        let Change::RestoreMailboxes { mailbox_ids } = &undo.change else {
            panic!("undoing a move restores the previous mailboxes");
        };
        assert_eq!(*mailbox_ids, [crate::test_mail::INBOX.0]);

        let repeated = engine.execute(archive(1, 1).into()).await?.into();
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
            r#"{"accountId":2,"messageId":5,"change":{"kind":"restoreMailboxes","mailboxIds":[1,4]}}"#,
        )?;
        assert!(matches!(
            undo.change,
            Change::RestoreMailboxes { ref mailbox_ids } if *mailbox_ids == [1, 4]
        ));
        Ok(())
    }
}
