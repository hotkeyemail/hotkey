//! Mailboxes: Gmail labels and IMAP folders alike, with the fixed roles the
//! engine's organizing rules rely on.
use sqlx::SqliteConnection;

use super::{AccountStore, StoreError, WriteTransaction, id_from_column, open_writer};
use crate::organize::RoleMailboxes;
use crate::{Mailbox, MailboxId, MailboxKind, NewMailbox, Role};
use sqlx::Connection;

struct MailboxRow {
    mailbox_id: i64,
    name: String,
    role: Option<String>,
    kind: Option<String>,
    color: Option<String>,
}

struct RoleRow {
    mailbox_id: i64,
    role: Option<String>,
    kind: Option<String>,
}

fn role_mailboxes_from_rows(rows: Vec<RoleRow>) -> Result<RoleMailboxes, StoreError> {
    let mut roles = RoleMailboxes::default();
    for row in rows {
        let id = MailboxId(id_from_column(row.mailbox_id)?);
        if matches!(
            MailboxKind::from_column(row.kind.as_deref()),
            MailboxKind::Star(_)
        ) {
            roles.colored_stars.insert(id);
        }
        match row.role.as_deref().and_then(Role::from_column) {
            Some(Role::Inbox) => roles.inbox = Some(id),
            Some(Role::Archive) => roles.archive = Some(id),
            Some(Role::Trash) => roles.trash = Some(id),
            Some(Role::Spam) => roles.spam = Some(id),
            Some(Role::Starred) => roles.starred = Some(id),
            Some(Role::Sent | Role::Drafts | Role::All) => {
                roles.other_roles.insert(id);
            }
            // A provider's own bookkeeping label (a category, a colored star) is not
            // one the person applies, whatever the provider would accept.
            None if row.kind.is_some() => {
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
        "SELECT mailbox_id, role, kind FROM mailboxes
         WHERE role IS NOT NULL OR kind IS NOT NULL"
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
            "SELECT mailbox_id, name, role, kind, color FROM mailboxes ORDER BY mailbox_id"
        )
        .fetch_all(&self.readers)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(Mailbox {
                    id: MailboxId(id_from_column(row.mailbox_id)?),
                    name: row.name,
                    role: row.role.as_deref().and_then(Role::from_column),
                    kind: MailboxKind::from_column(row.kind.as_deref()),
                    color: row.color,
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
            let kind = mailbox.kind.as_column();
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
                        "UPDATE mailboxes SET name = ?, role = ?, kind = ?, color = ?
                         WHERE mailbox_id = ?",
                        mailbox.name,
                        role,
                        kind,
                        mailbox.color,
                        id
                    )
                    .execute(&mut *transaction)
                    .await?;
                    id
                }
                None => {
                    sqlx::query_scalar!(
                        r#"INSERT INTO mailboxes (name, role, provider_ref, kind, color)
                           VALUES (?, ?, ?, ?, ?)
                           RETURNING mailbox_id AS "mailbox_id!""#,
                        mailbox.name,
                        role,
                        mailbox.provider_ref,
                        kind,
                        mailbox.color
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

    /// A label's provider reference, for a request to the provider. `None` when
    /// there is no such mailbox, it has a role or a kind (a provider's own mailbox,
    /// never a label the person manages) or it has no reference.
    pub(crate) async fn folder_reference(
        &self,
        mailbox: MailboxId,
    ) -> Result<Option<String>, StoreError> {
        let mailbox_id = i64::from(mailbox.0);
        let reference = sqlx::query_scalar!(
            "SELECT provider_ref FROM mailboxes
             WHERE mailbox_id = ? AND role IS NULL AND kind IS NULL",
            mailbox_id
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(reference.flatten())
    }

    /// Whether a mailbox other than `except` already has this name, ignoring case:
    /// Gmail treats label names as case-insensitive.
    pub(crate) async fn folder_name_taken(
        &self,
        name: &str,
        except: Option<MailboxId>,
    ) -> Result<bool, StoreError> {
        let except_id = except.map_or(0, |mailbox| i64::from(mailbox.0));
        let found = sqlx::query_scalar!(
            "SELECT mailbox_id FROM mailboxes
             WHERE name = ?1 COLLATE NOCASE AND mailbox_id <> ?2 AND role IS NULL",
            name,
            except_id
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(found.is_some())
    }

    /// Stores a label the provider just created, returning its ID.
    pub(crate) async fn add_label(
        &self,
        name: &str,
        reference: &str,
    ) -> Result<MailboxId, StoreError> {
        let created = self
            .add_mailboxes(&[NewMailbox {
                name: name.to_owned(),
                role: None,
                provider_ref: Some(reference.to_owned()),
                ..NewMailbox::default()
            }])
            .await?;
        self.notify_change();
        created.first().copied().ok_or(StoreError::Unavailable)
    }

    /// Renames a label, and only a label.
    pub(crate) async fn rename_folder(
        &self,
        mailbox: MailboxId,
        name: &str,
    ) -> Result<(), StoreError> {
        let mailbox_id = i64::from(mailbox.0);
        let mut guard = self.writer.lock().await;
        let writer = open_writer(&mut guard)?;
        sqlx::query!(
            "UPDATE mailboxes SET name = ? WHERE mailbox_id = ? AND role IS NULL",
            name,
            mailbox_id
        )
        .execute(writer)
        .await?;
        drop(guard);
        self.notify_change();
        Ok(())
    }

    /// Removes the labels the provider no longer lists: those with a provider
    /// reference that is not in `present`. Labels made here and not yet given a
    /// reference, and every mailbox with a role, stay. Returns how many were removed.
    pub(crate) async fn remove_labels_missing_from(
        &self,
        present: &[String],
    ) -> Result<u32, StoreError> {
        let labels = sqlx::query!(
            r#"SELECT mailbox_id, provider_ref AS "provider_ref!"
               FROM mailboxes WHERE role IS NULL AND provider_ref IS NOT NULL"#
        )
        .fetch_all(&self.readers)
        .await?;
        let mut removed = 0;
        for label in labels {
            if present.contains(&label.provider_ref) {
                continue;
            }
            self.delete_folder(MailboxId(id_from_column(label.mailbox_id)?), None)
                .await?;
            removed += 1;
        }
        Ok(removed)
    }

    /// Removes a label and every use of it. Messages are untouched except that they
    /// no longer carry the label; queued changes that mention it are dropped,
    /// because the provider no longer has it.
    ///
    /// With `keep_in`, the messages that were only in this folder go there first, so a provider
    /// that keeps each message in one folder never leaves one without a place.
    pub(crate) async fn delete_folder(
        &self,
        mailbox: MailboxId,
        keep_in: Option<MailboxId>,
    ) -> Result<(), StoreError> {
        self.delete_folder_relocated(mailbox, keep_in, &[]).await
    }

    /// Replaces moved server locations in the same transaction as folder removal.
    pub(crate) async fn delete_folder_relocated(
        &self,
        mailbox: MailboxId,
        keep_in: Option<MailboxId>,
        relocated: &[crate::provider::FolderRelocation],
    ) -> Result<(), StoreError> {
        let mailbox_id = i64::from(mailbox.0);
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        for moved in relocated {
            let message: Option<i64> = sqlx::query_scalar(
                "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
            )
            .bind(&moved.previous.scope)
            .bind(&moved.previous.reference)
            .fetch_optional(&mut *transaction)
            .await?;
            if let Some(message) = message {
                super::outbox::replace_locations(&mut transaction, message, &moved.locations)
                    .await?;
            }
        }
        if let Some(destination) = keep_in {
            sqlx::query(
                "INSERT OR IGNORE INTO message_mailboxes (message_id, mailbox_id)
                 SELECT message_id, ?2 FROM message_mailboxes
                 WHERE mailbox_id = ?1
                   AND EXISTS (SELECT 1 FROM mailboxes WHERE mailbox_id = ?1 AND role IS NULL)",
            )
            .bind(mailbox_id)
            .bind(i64::from(destination.0))
            .execute(&mut *transaction)
            .await?;
            // A later pending-operation acknowledgment reprojects these base memberships.
            sqlx::query(
                "INSERT OR IGNORE INTO outbox_base_mailboxes (message_id, mailbox_id)
                 SELECT DISTINCT b.message_id, ?2 FROM outbox_base_mailboxes b
                 WHERE (b.mailbox_id = ?1 OR EXISTS (
                     SELECT 1 FROM message_mailboxes m
                     WHERE m.message_id = b.message_id AND m.mailbox_id = ?1))
                   AND EXISTS (SELECT 1 FROM mailboxes WHERE mailbox_id = ?1 AND role IS NULL)",
            )
            .bind(mailbox_id)
            .bind(i64::from(destination.0))
            .execute(&mut *transaction)
            .await?;
        }
        sqlx::query!(
            "DELETE FROM message_mailboxes WHERE mailbox_id = ?1
             AND EXISTS (SELECT 1 FROM mailboxes WHERE mailbox_id = ?1 AND role IS NULL)",
            mailbox_id
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            "DELETE FROM pending_deltas WHERE mailbox_id = ?1
             AND EXISTS (SELECT 1 FROM mailboxes WHERE mailbox_id = ?1 AND role IS NULL)",
            mailbox_id
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            "DELETE FROM outbox_base_mailboxes WHERE mailbox_id = ?1
             AND EXISTS (SELECT 1 FROM mailboxes WHERE mailbox_id = ?1 AND role IS NULL)",
            mailbox_id
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            "DELETE FROM mailboxes WHERE mailbox_id = ? AND role IS NULL",
            mailbox_id
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        drop(guard);
        self.notify_change();
        Ok(())
    }
}
