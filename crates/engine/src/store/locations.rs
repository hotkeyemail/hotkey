//! Where messages live on the server: applying what the provider reports about a
//! stored copy, and forgetting copies the provider no longer has.
use std::collections::BTreeSet;

use sqlx::Connection;

use super::{AccountStore, StoreError, WriteTransaction, open_writer, outbox};
use crate::MailboxId;
use crate::conflict::{self, CopyDisposition};
use crate::organize::{MembershipModel, Organizable};

impl AccountStore {
    /// Sets a stored message's mailboxes and read state to what the provider
    /// reports, then replays the message's pending local changes on top, so a
    /// change the provider has not seen yet is never visibly undone. Returns
    /// `false` when no message has that location.
    pub(crate) async fn apply_remote_state(
        &self,
        scope: &str,
        reference: &str,
        mailboxes: &BTreeSet<MailboxId>,
        unread: bool,
        model: MembershipModel,
    ) -> Result<bool, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let message_id = sqlx::query_scalar!(
            "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
            scope,
            reference
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(message_id) = message_id else {
            return Ok(false);
        };

        let restored = sqlx::query!(
            "UPDATE message_locations SET remote_missing = 0
             WHERE scope = ? AND reference = ? AND remote_missing = 1",
            scope,
            reference
        )
        .execute(&mut *transaction)
        .await?;
        let remote = Organizable {
            membership: mailboxes.clone(),
            unread,
        };
        let changed = outbox::rebase(&mut transaction, message_id, remote, model).await?;
        transaction.commit().await?;
        if changed || restored.rows_affected() > 0 {
            self.notify_change();
        }
        Ok(true)
    }

    /// Forgets one server copy. A message with no remaining copy is deleted only
    /// when it has no pending local work. Otherwise keep the old reference for
    /// the outbox and mark it unavailable for body downloads.
    pub(crate) async fn remove_location(
        &self,
        scope: &str,
        reference: &str,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let message_id = sqlx::query_scalar!(
            "SELECT message_id FROM message_locations WHERE scope = ? AND reference = ?",
            scope,
            reference
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(message_id) = message_id else {
            return Ok(());
        };
        let remaining = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "count!: i64" FROM message_locations WHERE message_id = ?"#,
            message_id
        )
        .fetch_one(&mut *transaction)
        .await?;
        let has_history = sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM pending_operations WHERE message_id = ?)
                       AS "has_history!: bool""#,
            message_id
        )
        .fetch_one(&mut *transaction)
        .await?;
        let disposition =
            conflict::last_copy_vanished(u32::try_from(remaining).unwrap_or(u32::MAX), has_history);
        if disposition == CopyDisposition::ObsoleteMessage {
            outbox::mark_obsolete(&mut transaction, message_id).await?;
            transaction.commit().await?;
            self.notify_change();
            return Ok(());
        }
        let is_last_copy = disposition == CopyDisposition::DeleteMessage;
        sqlx::query!(
            "DELETE FROM message_locations WHERE scope = ? AND reference = ?",
            scope,
            reference
        )
        .execute(&mut *transaction)
        .await?;
        if is_last_copy {
            delete_message(&mut transaction, message_id).await?;
        }
        transaction.commit().await?;
        self.notify_change();
        Ok(())
    }
}

/// Deletes a message that has no copy and no pending work, and its thread when no
/// other message or RFC ancestor placeholder is left in it.
async fn delete_message(
    transaction: &mut WriteTransaction<'_>,
    message_id: i64,
) -> Result<(), StoreError> {
    let thread_id = sqlx::query_scalar!(
        "SELECT thread_id FROM messages WHERE message_id = ?",
        message_id
    )
    .fetch_optional(&mut **transaction)
    .await?;
    sqlx::query!(
        "DELETE FROM message_mailboxes WHERE message_id = ?",
        message_id
    )
    .execute(&mut **transaction)
    .await?;
    super::raw::delete_for_message(transaction, message_id).await?;
    sqlx::query!("DELETE FROM messages WHERE message_id = ?", message_id)
        .execute(&mut **transaction)
        .await?;
    if let Some(thread_id) = thread_id {
        sqlx::query!(
            "DELETE FROM threads WHERE thread_id = ?1
               AND NOT EXISTS (SELECT 1 FROM messages WHERE thread_id = ?1)
               AND NOT EXISTS (SELECT 1 FROM header_threads WHERE thread_id = ?1)",
            thread_id
        )
        .execute(&mut **transaction)
        .await?;
    }
    Ok(())
}
