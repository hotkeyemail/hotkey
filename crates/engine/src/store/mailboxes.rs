//! Mailboxes: Gmail labels and IMAP folders alike, with the fixed roles the
//! engine's organizing rules rely on.
use sqlx::SqliteConnection;

use super::{AccountStore, StoreError, WriteTransaction, id_from_column, open_writer};
use crate::organize::RoleMailboxes;
use crate::{Mailbox, MailboxId, NewMailbox, Role};
use sqlx::Connection;

struct MailboxRow {
    mailbox_id: i64,
    name: String,
    role: Option<String>,
}

struct RoleRow {
    mailbox_id: i64,
    role: Option<String>,
}

fn role_mailboxes_from_rows(rows: Vec<RoleRow>) -> Result<RoleMailboxes, StoreError> {
    let mut roles = RoleMailboxes::default();
    for row in rows {
        let id = MailboxId(id_from_column(row.mailbox_id)?);
        match row.role.as_deref().and_then(Role::from_column) {
            Some(Role::Inbox) => roles.inbox = Some(id),
            Some(Role::Archive) => roles.archive = Some(id),
            Some(Role::Trash) => roles.trash = Some(id),
            Some(Role::Spam) => roles.spam = Some(id),
            Some(Role::Starred) => roles.starred = Some(id),
            Some(Role::Sent | Role::Drafts | Role::All) => {
                roles.other_roles.insert(id);
            }
            None => {}
        }
    }
    Ok(roles)
}

pub(super) async fn role_mailboxes(
    connection: &mut SqliteConnection,
) -> Result<RoleMailboxes, StoreError> {
    let rows = sqlx::query_as!(
        RoleRow,
        "SELECT mailbox_id, role FROM mailboxes WHERE role IS NOT NULL"
    )
    .fetch_all(connection)
    .await?;
    role_mailboxes_from_rows(rows)
}

pub(super) async fn mailbox_exists(
    transaction: &mut WriteTransaction<'_>,
    mailbox: MailboxId,
) -> Result<bool, StoreError> {
    let mailbox_id = i64::from(mailbox.0);
    let found = sqlx::query_scalar!(
        "SELECT mailbox_id FROM mailboxes WHERE mailbox_id = ?",
        mailbox_id
    )
    .fetch_optional(&mut **transaction)
    .await?;
    Ok(found.is_some())
}

impl AccountStore {
    pub(crate) async fn mailboxes(&self) -> Result<Vec<Mailbox>, StoreError> {
        let rows = sqlx::query_as!(
            MailboxRow,
            "SELECT mailbox_id, name, role FROM mailboxes ORDER BY mailbox_id"
        )
        .fetch_all(&self.readers)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(Mailbox {
                    id: MailboxId(id_from_column(row.mailbox_id)?),
                    name: row.name,
                    role: row.role.as_deref().and_then(Role::from_column),
                })
            })
            .collect()
    }

    /// Stores mailboxes in one transaction, returning their IDs in input order.
    /// A stored mailbox with the same provider reference, else (for one without a
    /// reference) the same role, is updated instead of duplicated.
    pub(crate) async fn add_mailboxes(
        &self,
        mailboxes: &[NewMailbox],
    ) -> Result<Vec<MailboxId>, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let mut ids = Vec::with_capacity(mailboxes.len());
        for mailbox in mailboxes {
            let role = mailbox.role.map(Role::as_column);
            let existing = sqlx::query_scalar!(
                "SELECT mailbox_id FROM mailboxes
                 WHERE provider_ref = ?1 OR (?1 IS NULL AND role = ?2)",
                mailbox.provider_ref,
                role
            )
            .fetch_optional(&mut *transaction)
            .await?;
            let id = match existing {
                Some(id) => {
                    sqlx::query!(
                        "UPDATE mailboxes SET name = ?, role = ? WHERE mailbox_id = ?",
                        mailbox.name,
                        role,
                        id
                    )
                    .execute(&mut *transaction)
                    .await?;
                    id
                }
                None => {
                    sqlx::query_scalar!(
                        r#"INSERT INTO mailboxes (name, role, provider_ref) VALUES (?, ?, ?)
                           RETURNING mailbox_id AS "mailbox_id!""#,
                        mailbox.name,
                        role,
                        mailbox.provider_ref
                    )
                    .fetch_one(&mut *transaction)
                    .await?
                }
            };
            ids.push(MailboxId(id_from_column(id)?));
        }
        transaction.commit().await?;
        Ok(ids)
    }

    /// Mailbox IDs by provider reference.
    pub(crate) async fn mailbox_references(
        &self,
    ) -> Result<std::collections::BTreeMap<String, MailboxId>, StoreError> {
        let rows = sqlx::query!(
            r#"SELECT mailbox_id, provider_ref AS "provider_ref!" FROM mailboxes
               WHERE provider_ref IS NOT NULL"#
        )
        .fetch_all(&self.readers)
        .await?;
        rows.into_iter()
            .map(|row| Ok((row.provider_ref, MailboxId(id_from_column(row.mailbox_id)?))))
            .collect()
    }
}
