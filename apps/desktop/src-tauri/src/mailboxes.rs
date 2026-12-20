//! Transport for listing an account's mailboxes.
//!
//! Gmail labels and IMAP folders are both mailboxes. A few carry a fixed role (Inbox,
//! Starred, Sent, ...); the rest are the account's own labels or folders.
use std::sync::Arc;

use hotkey_engine::{AccountId, Category, Engine, Role, StarColor};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MailboxRole {
    Inbox,
    Sent,
    Drafts,
    Trash,
    Spam,
    Archive,
    /// Every message, such as Gmail's "All Mail".
    All,
    Starred,
}

impl From<Role> for MailboxRole {
    fn from(role: Role) -> Self {
        match role {
            Role::Inbox => Self::Inbox,
            Role::Sent => Self::Sent,
            Role::Drafts => Self::Drafts,
            Role::Trash => Self::Trash,
            Role::Spam => Self::Spam,
            Role::Archive => Self::Archive,
            Role::All => Self::All,
            Role::Starred => Self::Starred,
        }
    }
}

impl From<MailboxRole> for Role {
    fn from(role: MailboxRole) -> Self {
        match role {
            MailboxRole::Inbox => Self::Inbox,
            MailboxRole::Sent => Self::Sent,
            MailboxRole::Drafts => Self::Drafts,
            MailboxRole::Trash => Self::Trash,
            MailboxRole::Spam => Self::Spam,
            MailboxRole::Archive => Self::Archive,
            MailboxRole::All => Self::All,
            MailboxRole::Starred => Self::Starred,
        }
    }
}

/// The inbox tabs a provider exposes as labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MailboxCategory {
    Personal,
    Social,
    Promotions,
    Updates,
    Forums,
}

impl From<Category> for MailboxCategory {
    fn from(category: Category) -> Self {
        match category {
            Category::Personal => Self::Personal,
            Category::Social => Self::Social,
            Category::Promotions => Self::Promotions,
            Category::Updates => Self::Updates,
            Category::Forums => Self::Forums,
        }
    }
}

impl From<MailboxCategory> for Category {
    fn from(category: MailboxCategory) -> Self {
        match category {
            MailboxCategory::Personal => Self::Personal,
            MailboxCategory::Social => Self::Social,
            MailboxCategory::Promotions => Self::Promotions,
            MailboxCategory::Updates => Self::Updates,
            MailboxCategory::Forums => Self::Forums,
        }
    }
}

/// The color of a star.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MailboxStarColor {
    Yellow,
    Orange,
    Red,
    Purple,
    Blue,
    Green,
}

impl From<StarColor> for MailboxStarColor {
    fn from(color: StarColor) -> Self {
        match color {
            StarColor::Yellow => Self::Yellow,
            StarColor::Orange => Self::Orange,
            StarColor::Red => Self::Red,
            StarColor::Purple => Self::Purple,
            StarColor::Blue => Self::Blue,
            StarColor::Green => Self::Green,
        }
    }
}

/// What a mailbox without a role is: the person's own label or one of the provider's
/// bookkeeping labels, which the interface presents with its own icon and color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MailboxKind {
    Label,
    Category { category: MailboxCategory },
    Star { color: MailboxStarColor },
    Important,
    Chat,
}

impl From<hotkey_engine::MailboxKind> for MailboxKind {
    fn from(kind: hotkey_engine::MailboxKind) -> Self {
        match kind {
            hotkey_engine::MailboxKind::Label => Self::Label,
            hotkey_engine::MailboxKind::Category(category) => Self::Category {
                category: category.into(),
            },
            hotkey_engine::MailboxKind::Star(color) => Self::Star {
                color: color.into(),
            },
            hotkey_engine::MailboxKind::Important => Self::Important,
            hotkey_engine::MailboxKind::Chat => Self::Chat,
        }
    }
}

/// A label or folder name is the person's own text: no `Debug`.
#[derive(PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Mailbox {
    id: u32,
    name: String,
    /// `None` for the account's own labels and folders.
    role: Option<MailboxRole>,
    kind: MailboxKind,
    /// The provider's color for the label, as `#rrggbb`.
    color: Option<String>,
}

impl From<hotkey_engine::Mailbox> for Mailbox {
    fn from(mailbox: hotkey_engine::Mailbox) -> Self {
        Self {
            id: mailbox.id.0,
            name: mailbox.name,
            role: mailbox.role.map(MailboxRole::from),
            kind: mailbox.kind.into(),
            color: mailbox.color,
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn mailboxes(
    account_id: u32,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Vec<Mailbox>, CommandError> {
    let engine = mail.engine();
    list_mailboxes(engine, AccountId(account_id)).await
}

async fn list_mailboxes(engine: &Engine, account: AccountId) -> Result<Vec<Mailbox>, CommandError> {
    let mailboxes = engine.mailboxes(account).await?;
    Ok(mailboxes.into_iter().map(Mailbox::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mail::engine_with_mail;

    #[tokio::test]
    async fn mailboxes_list_roles_and_labels_in_id_order() -> Result<(), Box<dyn std::error::Error>>
    {
        let mail = engine_with_mail(&[(1, 0)]).await?;

        let mailboxes = list_mailboxes(&mail.engine, AccountId(1))
            .await
            .map_err(|_| "listing mailboxes")?;

        let listed: Vec<(&str, Option<MailboxRole>)> = mailboxes
            .iter()
            .map(|mailbox| (mailbox.name.as_str(), mailbox.role))
            .collect();
        assert_eq!(
            listed,
            [
                ("Inbox", Some(MailboxRole::Inbox)),
                ("Trash", Some(MailboxRole::Trash)),
                ("Starred", Some(MailboxRole::Starred)),
                ("Receipts", None),
            ]
        );
        assert!(matches!(
            list_mailboxes(&mail.engine, AccountId(99)).await,
            Err(CommandError::UnknownAccount)
        ));
        Ok(())
    }
}
