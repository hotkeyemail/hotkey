//! Transport for listing an account's mailboxes and reading a page of any of them.
//!
//! Gmail labels and IMAP folders are both mailboxes. A few carry a fixed role (Inbox,
//! Starred, Sent, ...); the rest are the account's own labels or folders.
use std::sync::Arc;

use hotkey_engine::{AccountId, Category, Engine, MailboxId, PageRequest, Role, StarColor};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::{CommandError, Page, PagePosition, page_response};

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

/// Which page of which mailbox to read. Like inbox pages, cursors are opaque strings
/// Rust returned with an earlier page of the same account.
#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MailboxPageRequest {
    account_id: u32,
    mailbox_id: u32,
    position: PagePosition,
    limit: u32,
    /// List only unread messages; the page's total then counts only those.
    unread_only: bool,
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

// A bounded page read from the account's local database; like the inbox it never
// touches the network.
#[tauri::command]
#[specta::specta]
pub async fn mailbox_page(
    request: MailboxPageRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<Page, CommandError> {
    let engine = mail.engine();
    query_mailbox_page(engine, request).await
}

async fn list_mailboxes(engine: &Engine, account: AccountId) -> Result<Vec<Mailbox>, CommandError> {
    let mailboxes = engine.mailboxes(account).await?;
    Ok(mailboxes.into_iter().map(Mailbox::from).collect())
}

async fn query_mailbox_page(
    engine: &Engine,
    request: MailboxPageRequest,
) -> Result<Page, CommandError> {
    let account = AccountId(request.account_id);
    let position = request.position.into_engine(account)?;
    let page = engine
        .mailbox_page(
            account,
            MailboxId(request.mailbox_id),
            PageRequest::new(position, request.limit)?.unread_only(request.unread_only),
        )
        .await?;
    page_response(engine, account, page).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_mail::{LABEL, STARRED, engine_with_mail};

    fn request(account_id: u32, mailbox_id: u32, limit: u32) -> MailboxPageRequest {
        MailboxPageRequest {
            account_id,
            mailbox_id,
            position: PagePosition::Newest,
            limit,
            unread_only: false,
        }
    }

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

    #[tokio::test]
    async fn a_mailbox_page_holds_only_that_mailboxs_messages()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 3)]).await?;
        let engine = &mail.engine;
        let star = hotkey_engine::Command {
            target: hotkey_engine::MessageTarget {
                account_id: AccountId(1),
                message_id: hotkey_engine::MessageId(2),
            },
            change: hotkey_engine::Change::SetStarred(true),
        };
        let outcome = engine.execute(star).await?;
        assert!(matches!(outcome, hotkey_engine::Outcome::Recorded { .. }));

        let starred = query_mailbox_page(engine, request(1, STARRED.0, 10))
            .await
            .map_err(|_| "the starred page")?;

        assert_eq!(starred.total, 1);
        assert_eq!(starred.messages.len(), 1);
        let message = &starred.messages[0];
        assert_eq!(message.id, 2);
        assert!(message.starred);
        assert!(message.mailbox_ids.contains(&STARRED.0));
        let empty_label = query_mailbox_page(engine, request(1, LABEL.0, 10))
            .await
            .map_err(|_| "the label page")?;
        assert_eq!(empty_label.total, 0);
        Ok(())
    }

    #[tokio::test]
    async fn mailbox_pages_reject_unknown_mailboxes_and_foreign_cursors()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = engine_with_mail(&[(1, 2), (2, 2)]).await?;
        let engine = &mail.engine;

        assert!(matches!(
            query_mailbox_page(engine, request(1, 999, 10)).await,
            Err(CommandError::MailboxNotFound)
        ));
        assert!(matches!(
            query_mailbox_page(engine, request(1, 1, 101)).await,
            Err(CommandError::InvalidPage)
        ));
        assert!(matches!(
            query_mailbox_page(engine, request(99, 1, 10)).await,
            Err(CommandError::UnknownAccount)
        ));
        let malformed_cursor = MailboxPageRequest {
            position: PagePosition::OlderThan {
                cursor: "not-a-cursor".into(),
            },
            ..request(1, 1, 10)
        };
        assert!(matches!(
            query_mailbox_page(engine, malformed_cursor).await,
            Err(CommandError::InvalidPage)
        ));
        Ok(())
    }

    #[test]
    fn requests_use_the_documented_wire_format() -> Result<(), serde_json::Error> {
        let request: MailboxPageRequest = serde_json::from_str(
            r#"{"accountId":2,"mailboxId":5,"position":{"kind":"newest"},"limit":25,"unreadOnly":true}"#,
        )?;
        assert_eq!((request.account_id, request.mailbox_id), (2, 5));
        assert!(request.unread_only);
        let unknown_field = serde_json::from_str::<MailboxPageRequest>(
            r#"{"accountId":2,"mailboxId":5,"position":{"kind":"newest"},"limit":25,"unreadOnly":false,"x":1}"#,
        );
        assert!(unknown_field.is_err());
        Ok(())
    }
}
