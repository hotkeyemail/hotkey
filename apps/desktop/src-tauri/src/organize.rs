//! Transport for the engine's organizing commands (archive, trash, read state, stars
//! and labels).
//!
//! A `recorded` outcome means the change is saved locally; it does not mean the
//! provider has applied it.
use std::sync::Arc;

use hotkey_engine::{AccountId, MailboxId, MessageId, MessageTarget, OperationId};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;

#[derive(Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Folder {
    Inbox,
    Archive,
    Trash,
    /// Moving to Spam; moving to the Inbox marks a message as not spam.
    Spam,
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
    /// Stars or unstars: membership of the account's Starred mailbox. Refused on
    /// accounts without labels.
    SetStarred {
        starred: bool,
    },
    /// Applies one of the account's own labels. Refused on accounts without labels.
    #[serde(rename_all = "camelCase")]
    AddLabel {
        mailbox_id: u32,
    },
    /// Removes one of the account's own labels. Refused on accounts without labels.
    #[serde(rename_all = "camelCase")]
    RemoveLabel {
        mailbox_id: u32,
    },
    /// Moves into one of the account's own mailboxes: leaves the Inbox, Spam and
    /// Trash and keeps other labels, or replaces the folder on folder providers.
    #[serde(rename_all = "camelCase")]
    MoveToMailbox {
        mailbox_id: u32,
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
            Folder::Spam => Self::Spam,
        }
    }
}

impl TryFrom<Change> for hotkey_engine::Change {
    type Error = CommandError;

    fn try_from(change: Change) -> Result<Self, Self::Error> {
        Ok(match change {
            Change::Move { folder } => Self::Move(folder.into()),
            Change::SetUnread { unread } => Self::SetUnread(unread),
            Change::SetStarred { starred } => Self::SetStarred(starred),
            Change::AddLabel { mailbox_id } => Self::AddLabel(MailboxId(mailbox_id)),
            Change::RemoveLabel { mailbox_id } => Self::RemoveLabel(MailboxId(mailbox_id)),
            Change::MoveToMailbox { mailbox_id } => Self::MoveToMailbox(MailboxId(mailbox_id)),
            Change::Undo { operation_id } => Self::Undo(parse_operation_id(&operation_id)?),
        })
    }
}

impl OrganizeRequest {
    /// The request that undoes `operation_id`, recorded for one message.
    pub(crate) fn undoing(account_id: u32, message_id: u32, operation_id: OperationId) -> Self {
        Self {
            account_id,
            message_id,
            change: Change::Undo {
                operation_id: operation_id.0.to_string(),
            },
        }
    }
}

impl TryFrom<OrganizeRequest> for hotkey_engine::Command {
    type Error = CommandError;

    fn try_from(request: OrganizeRequest) -> Result<Self, Self::Error> {
        let change = request.change.try_into()?;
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
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<OrganizeOutcome, CommandError> {
    let engine = mail.engine();
    let outcome = engine.execute(request.try_into()?).await?;
    Ok(outcome.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hotkey_engine::Engine;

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

    fn request(account_id: u32, message_id: u32, change: Change) -> OrganizeRequest {
        OrganizeRequest {
            account_id,
            message_id,
            change,
        }
    }

    async fn has_label(engine: &Engine, label: MailboxId) -> Result<bool, hotkey_engine::Error> {
        let message = engine.message(AccountId(1), MessageId(1)).await?;
        Ok(message.mailboxes.contains(&label))
    }

    async fn run(
        engine: &Engine,
        request: OrganizeRequest,
    ) -> Result<OrganizeOutcome, Box<dyn std::error::Error>> {
        let command = request.try_into().map_err(|_| "invalid request")?;
        Ok(engine.execute(command).await?.into())
    }

    #[tokio::test]
    async fn stars_are_recorded_by_the_engine_and_undone_with_its_receipt()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 2)]).await?;
        let engine = &mail.engine;
        let message = MessageId(1);

        let outcome = run(engine, request(1, 1, Change::SetStarred { starred: true })).await?;
        let OrganizeOutcome::Recorded { undo, .. } = outcome else {
            panic!("starring an unstarred message must record a change");
        };
        assert!(engine.message(AccountId(1), message).await?.state.starred);
        let repeated = run(engine, request(1, 1, Change::SetStarred { starred: true })).await?;
        assert!(matches!(repeated, OrganizeOutcome::Unchanged));

        let undone = run(engine, undo).await?;
        assert!(matches!(undone, OrganizeOutcome::Undone));
        assert!(!engine.message(AccountId(1), message).await?.state.starred);
        Ok(())
    }

    #[tokio::test]
    async fn labels_are_applied_and_removed_but_role_mailboxes_are_not_labels()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 1)]).await?;
        let engine = &mail.engine;
        let label = crate::test_mail::LABEL;

        let add = Change::AddLabel {
            mailbox_id: label.0,
        };
        assert!(matches!(
            run(engine, request(1, 1, add)).await?,
            OrganizeOutcome::Recorded { .. }
        ));
        assert!(has_label(engine, label).await?);

        let remove = Change::RemoveLabel {
            mailbox_id: label.0,
        };
        assert!(matches!(
            run(engine, request(1, 1, remove)).await?,
            OrganizeOutcome::Recorded { .. }
        ));
        assert!(!has_label(engine, label).await?);

        let trash_as_label = Change::AddLabel {
            mailbox_id: crate::test_mail::TRASH.0,
        };
        let refused = engine
            .execute(
                request(1, 1, trash_as_label)
                    .try_into()
                    .map_err(|_| "request")?,
            )
            .await;
        assert!(matches!(
            refused,
            Err(hotkey_engine::Error::OrganizeUnavailable)
        ));
        Ok(())
    }

    #[test]
    fn star_and_label_requests_use_the_documented_wire_format() -> Result<(), serde_json::Error> {
        let star: OrganizeRequest = serde_json::from_str(
            r#"{"accountId":2,"messageId":5,"change":{"kind":"setStarred","starred":true}}"#,
        )?;
        assert!(matches!(star.change, Change::SetStarred { starred: true }));
        let add: OrganizeRequest = serde_json::from_str(
            r#"{"accountId":2,"messageId":5,"change":{"kind":"addLabel","mailboxId":9}}"#,
        )?;
        assert!(matches!(add.change, Change::AddLabel { mailbox_id: 9 }));
        let remove: OrganizeRequest = serde_json::from_str(
            r#"{"accountId":2,"messageId":5,"change":{"kind":"removeLabel","mailboxId":9}}"#,
        )?;
        assert!(matches!(
            remove.change,
            Change::RemoveLabel { mailbox_id: 9 }
        ));
        let missing_mailbox = serde_json::from_str::<OrganizeRequest>(
            r#"{"accountId":2,"messageId":5,"change":{"kind":"addLabel"}}"#,
        );
        assert!(missing_mailbox.is_err());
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

    #[test]
    fn spam_is_a_folder_on_the_wire_and_in_the_engine() -> Result<(), Box<dyn std::error::Error>> {
        let request: OrganizeRequest = serde_json::from_str(
            r#"{"accountId":2,"messageId":5,"change":{"kind":"move","folder":"spam"}}"#,
        )?;
        let command = hotkey_engine::Command::try_from(request).map_err(|_| "invalid request")?;
        assert_eq!(
            command.change,
            hotkey_engine::Change::Move(hotkey_engine::Folder::Spam)
        );
        Ok(())
    }
}
