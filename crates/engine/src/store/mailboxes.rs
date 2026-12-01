//! Mailboxes: Gmail labels and IMAP folders alike, with the fixed roles the
//! engine's organizing rules rely on.
use std::collections::BTreeMap;

use sqlx::SqliteConnection;

use super::{AccountStore, StoreError, WriteTransaction, id_from_column, open_writer};
use crate::organize::RoleMailboxes;
use crate::{Mailbox, MailboxId, MailboxKind, NewMailbox, RemoteLocation, Role};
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
        reference: &str,
    ) -> Result<(), StoreError> {
        let mailbox_id = i64::from(mailbox.0);
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let previous = sqlx::query_scalar!(
            "SELECT provider_ref FROM mailboxes WHERE mailbox_id = ? AND role IS NULL",
            mailbox_id
        )
        .fetch_optional(&mut *transaction)
        .await?
        .flatten();
        sqlx::query!(
            "UPDATE mailboxes SET name = ?, provider_ref = ? WHERE mailbox_id = ? AND role IS NULL",
            name,
            reference,
            mailbox_id
        )
        .execute(&mut *transaction)
        .await?;
        if let Some(previous) = previous
            && previous != reference
        {
            // Pending deletion receipts are looked up by the scope they were
            // recorded under, so they move with the folder.
            sqlx::query(
                "UPDATE folder_relocations SET previous_scope = ?
                 WHERE mailbox_id = ? AND previous_scope = ?",
            )
            .bind(reference)
            .bind(mailbox_id)
            .bind(previous.as_str())
            .execute(&mut *transaction)
            .await?;
            sqlx::query!(
                "UPDATE message_locations SET scope = ? WHERE scope = ?",
                reference,
                previous
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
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

    /// Records where a folder deletion moved mail, before the folder is removed.
    ///
    /// A later [`Self::delete_folder_relocated`] applies these receipts; a deletion that
    /// fails after the moves still leaves them stored for the retry.
    pub(crate) async fn record_folder_relocations(
        &self,
        mailbox: MailboxId,
        relocated: &[crate::provider::FolderRelocation],
    ) -> Result<(), StoreError> {
        // A moved copy always has somewhere it went.
        if relocated.iter().any(|moved| moved.locations.is_empty()) {
            return Err(StoreError::Corrupt);
        }
        if relocated.is_empty() {
            return Ok(());
        }
        let mailbox_id = i64::from(mailbox.0);
        let mut guard = self.writer.lock().await;
        let mut receipt = open_writer(&mut guard)?.begin().await?;
        for moved in relocated {
            for location in &moved.locations {
                sqlx::query(
                    "INSERT OR IGNORE INTO folder_relocations
                     (mailbox_id, previous_scope, previous_reference, scope, reference)
                     VALUES (?, ?, ?, ?, ?)",
                )
                .bind(mailbox_id)
                .bind(&moved.previous.scope)
                .bind(&moved.previous.reference)
                .bind(&location.scope)
                .bind(&location.reference)
                .execute(&mut *receipt)
                .await?;
            }
        }
        receipt.commit().await?;
        drop(guard);
        Ok(())
    }

    /// Removes a folder after the provider moved its mail, replacing each moved server copy
    /// with the copies that replaced it.
    ///
    /// The provider reports its moves only once, so the receipt is committed on its own
    /// before the folder is removed: when removal fails, a retry whose provider call finds the
    /// folder already gone still replaces every moved copy.
    pub(crate) async fn delete_folder_relocated(
        &self,
        mailbox: MailboxId,
        keep_in: Option<MailboxId>,
        relocated: &[crate::provider::FolderRelocation],
    ) -> Result<(), StoreError> {
        // A moved copy always has somewhere it went.
        if relocated.iter().any(|moved| moved.locations.is_empty()) {
            return Err(StoreError::Corrupt);
        }
        let mailbox_id = i64::from(mailbox.0);
        let mut guard = self.writer.lock().await;
        if !relocated.is_empty() {
            let mut receipt = open_writer(&mut guard)?.begin().await?;
            for moved in relocated {
                for location in &moved.locations {
                    sqlx::query(
                        "INSERT OR IGNORE INTO folder_relocations
                         (mailbox_id, previous_scope, previous_reference, scope, reference)
                         VALUES (?, ?, ?, ?, ?)",
                    )
                    .bind(mailbox_id)
                    .bind(&moved.previous.scope)
                    .bind(&moved.previous.reference)
                    .bind(&location.scope)
                    .bind(&location.reference)
                    .execute(&mut *receipt)
                    .await?;
                }
            }
            receipt.commit().await?;
        }
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        relocate_folder_copies(&mut transaction, mailbox_id).await?;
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
        // A push already with the provider may still report a copy this deletion moved.
        sqlx::query(
            "DELETE FROM folder_relocations
             WHERE mailbox_id NOT IN (SELECT mailbox_id FROM mailboxes)
               AND NOT EXISTS (SELECT 1 FROM pending_operations
                               WHERE attempted = 1 AND status IN ('queued', 'failed', 'uncertain'))",
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        drop(guard);
        self.notify_change();
        Ok(())
    }
}

/// Applies a folder's stored deletion receipt: every stored copy the provider moved is
/// replaced by the copies it moved to, and the message's other copies stay. A message can
/// have several copies in the folder, so all of them are resolved before any changes.
async fn relocate_folder_copies(
    transaction: &mut WriteTransaction<'_>,
    mailbox_id: i64,
) -> Result<(), StoreError> {
    let receipt: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT previous_scope, previous_reference, scope, reference
         FROM folder_relocations WHERE mailbox_id = ? ORDER BY rowid",
    )
    .bind(mailbox_id)
    .fetch_all(&mut **transaction)
    .await?;
    let mut moves: BTreeMap<i64, (Vec<RemoteLocation>, Vec<RemoteLocation>)> = BTreeMap::new();
    for (previous_scope, previous_reference, scope, reference) in receipt {
        let message: Option<i64> = sqlx::query_scalar(
            "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
        )
        .bind(&previous_scope)
        .bind(&previous_reference)
        .fetch_optional(&mut **transaction)
        .await?;
        let Some(message) = message else {
            continue;
        };
        let (previous, replacements) = moves.entry(message).or_default();
        push_unique(
            previous,
            RemoteLocation {
                scope: previous_scope,
                reference: previous_reference,
            },
        );
        push_unique(replacements, RemoteLocation { scope, reference });
    }
    for (message, (previous, replacements)) in moves {
        for location in previous.iter().chain(&replacements) {
            sqlx::query(
                "DELETE FROM message_locations
                 WHERE message_id = ? AND scope = ? AND reference = ?",
            )
            .bind(message)
            .bind(&location.scope)
            .bind(&location.reference)
            .execute(&mut **transaction)
            .await?;
        }
        for location in &replacements {
            sqlx::query(
                "INSERT INTO message_locations (message_id, scope, reference) VALUES (?, ?, ?)",
            )
            .bind(message)
            .bind(&location.scope)
            .bind(&location.reference)
            .execute(&mut **transaction)
            .await?;
        }
    }
    Ok(())
}

/// The copies a push reported, with each copy a folder deletion has since moved replaced by
/// where it went: the provider moved it before this push's result reached the store.
pub(super) async fn follow_folder_relocations(
    transaction: &mut WriteTransaction<'_>,
    locations: Vec<RemoteLocation>,
) -> Result<Vec<RemoteLocation>, StoreError> {
    let mut followed = Vec::with_capacity(locations.len());
    for location in locations {
        let moved: Vec<(String, String)> = sqlx::query_as(
            "SELECT scope, reference FROM folder_relocations
             WHERE previous_scope = ? AND previous_reference = ? ORDER BY rowid",
        )
        .bind(&location.scope)
        .bind(&location.reference)
        .fetch_all(&mut **transaction)
        .await?;
        if moved.is_empty() {
            push_unique(&mut followed, location);
        }
        for (scope, reference) in moved {
            push_unique(&mut followed, RemoteLocation { scope, reference });
        }
    }
    Ok(followed)
}

/// Forgets the receipts of folders removed locally. Called once the account's push in flight
/// has followed them; receipts of a removal that has not committed yet stay for its retry.
pub(super) async fn prune_folder_relocations(
    transaction: &mut WriteTransaction<'_>,
) -> Result<(), StoreError> {
    sqlx::query(
        "DELETE FROM folder_relocations WHERE mailbox_id NOT IN (SELECT mailbox_id FROM mailboxes)",
    )
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

fn push_unique(locations: &mut Vec<RemoteLocation>, location: RemoteLocation) {
    if !locations.contains(&location) {
        locations.push(location);
    }
}
