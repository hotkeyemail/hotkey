//! Outbox writes and the confirmed state used to project queued changes.
use super::mailboxes::{
    follow_folder_relocations, mailbox_exists, prune_folder_relocations, role_mailboxes,
};
use super::{
    AccountStore, StoreError, WriteTransaction, id_from_column, membership_of, open_writer,
};
use crate::{
    Change, Error, MailboxId, MessageId, OperationId, OperationKind, OperationState, OutboxEntry,
    OutboxPage, RecordedChange, RemoteLocation, ThreadId, conflict,
    organize::{Delta, Folder, MembershipModel, Organizable, RoleMailboxes, plan},
    provider::{ApplyResult, RemoteDelta, RemoteOperation},
};
use sqlx::Connection;

const PAGE_SIZE: i64 = 50;
const MAX_BATCH_SIZE: usize = 32;

#[derive(sqlx::FromRow)]
struct OperationRow {
    operation_id: i64,
    message_id: i64,
    status: String,
    attempted: bool,
    undoable: bool,
}

impl OperationState {
    fn from_column(status: &str) -> Result<Self, StoreError> {
        match status {
            "queued" => Ok(Self::Queued),
            "synced" => Ok(Self::Synced),
            "failed" => Ok(Self::Failed),
            "uncertain" => Ok(Self::Uncertain),
            "obsolete" => Ok(Self::Obsolete),
            _ => Err(StoreError::Corrupt),
        }
    }
}

impl OperationRow {
    fn can_undo(&self) -> bool {
        self.undoable && (self.status == "synced" || (self.status == "queued" && !self.attempted))
    }
}

pub(crate) struct PushBatch {
    message_id: i64,
    ids: Vec<i64>,
    deltas: Vec<Delta>,
    pub(crate) remote: Option<RemoteOperation>,
}

/// Inserts the confirmed view on the first local edit.
pub(super) async fn save_initial_base(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
    visible: &Organizable,
) -> Result<(), StoreError> {
    let changed =
        sqlx::query("INSERT OR IGNORE INTO outbox_base (message_id, unread) VALUES (?, ?)")
            .bind(message_id)
            .bind(visible.unread)
            .execute(&mut **tx)
            .await?;
    if changed.rows_affected() != 0 {
        save_base(tx, message_id, visible).await?;
    }
    Ok(())
}

async fn confirmed(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
) -> Result<Organizable, StoreError> {
    let unread: bool = sqlx::query_scalar("SELECT unread FROM outbox_base WHERE message_id = ?")
        .bind(message_id)
        .fetch_one(&mut **tx)
        .await?;
    let ids: Vec<i64> =
        sqlx::query_scalar("SELECT mailbox_id FROM outbox_base_mailboxes WHERE message_id = ?")
            .bind(message_id)
            .fetch_all(&mut **tx)
            .await?;
    let membership = ids
        .into_iter()
        .map(|id| id_from_column(id).map(crate::MailboxId))
        .collect::<Result<_, _>>()?;
    Ok(Organizable { membership, unread })
}

async fn save_base(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
    state: &Organizable,
) -> Result<(), StoreError> {
    sqlx::query("UPDATE outbox_base SET unread = ? WHERE message_id = ?")
        .bind(state.unread)
        .bind(message_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM outbox_base_mailboxes WHERE message_id = ?")
        .bind(message_id)
        .execute(&mut **tx)
        .await?;
    for mailbox in &state.membership {
        sqlx::query("INSERT INTO outbox_base_mailboxes (message_id, mailbox_id) VALUES (?, ?)")
            .bind(message_id)
            .bind(i64::from(mailbox.0))
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

async fn operation_deltas(
    tx: &mut WriteTransaction<'_>,
    id: i64,
) -> Result<Vec<Delta>, StoreError> {
    sqlx::query_as::<_, DeltaRow>(
        "SELECT kind, mailbox_id, unread FROM pending_deltas WHERE operation_id = ? ORDER BY delta_id",
    ).bind(id).fetch_all(&mut **tx).await?.into_iter().map(delta_from_row).collect()
}

pub(super) async fn write_projection(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
    visible: &Organizable,
) -> Result<bool, StoreError> {
    let unread: bool = sqlx::query_scalar("SELECT unread FROM messages WHERE message_id = ?")
        .bind(message_id)
        .fetch_one(&mut **tx)
        .await?;
    let old_membership = membership_of(tx, message_id).await?;
    let before = Organizable {
        unread,
        membership: old_membership,
    };
    write_projection_from(tx, message_id, &before, visible).await
}

async fn write_projection_from(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
    before: &Organizable,
    visible: &Organizable,
) -> Result<bool, StoreError> {
    if before == visible {
        return Ok(false);
    }
    if before.unread != visible.unread {
        sqlx::query("UPDATE messages SET unread = ? WHERE message_id = ?")
            .bind(visible.unread)
            .bind(message_id)
            .execute(&mut **tx)
            .await?;
    }
    for mailbox in before.membership.difference(&visible.membership) {
        sqlx::query("DELETE FROM message_mailboxes WHERE message_id = ? AND mailbox_id = ?")
            .bind(message_id)
            .bind(i64::from(mailbox.0))
            .execute(&mut **tx)
            .await?;
    }
    for mailbox in visible.membership.difference(&before.membership) {
        sqlx::query("INSERT INTO message_mailboxes (message_id, mailbox_id) VALUES (?, ?)")
            .bind(message_id)
            .bind(i64::from(mailbox.0))
            .execute(&mut **tx)
            .await?;
    }
    Ok(true)
}

pub(super) async fn record_deltas(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
    deltas: &[Delta],
    undoable: bool,
) -> Result<OperationId, StoreError> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO pending_operations (message_id, undoable) VALUES (?, ?) RETURNING operation_id",
    ).bind(message_id).bind(undoable).fetch_one(&mut **tx).await?;
    for delta in deltas {
        let (kind, mailbox_id, unread) = match *delta {
            Delta::AddMailbox(mailbox) => ("add_mailbox", Some(i64::from(mailbox.0)), None),
            Delta::RemoveMailbox(mailbox) => ("remove_mailbox", Some(i64::from(mailbox.0)), None),
            Delta::SetUnread(unread) => ("set_unread", None, Some(unread)),
        };
        sqlx::query("INSERT INTO pending_deltas (operation_id, kind, mailbox_id, unread) VALUES (?, ?, ?, ?)")
            .bind(id).bind(kind).bind(mailbox_id).bind(unread).execute(&mut **tx).await?;
    }
    Ok(OperationId(id))
}

async fn project(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
    base: Organizable,
    model: MembershipModel,
) -> Result<bool, StoreError> {
    let pending = sqlx::query_as::<_, DeltaRow>(
        "SELECT d.kind, d.mailbox_id, d.unread
         FROM pending_deltas d JOIN pending_operations o USING (operation_id)
         WHERE o.message_id = ? AND o.status IN ('queued', 'uncertain')
         ORDER BY o.operation_id, d.delta_id",
    )
    .bind(message_id)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .map(delta_from_row)
    .collect::<Result<Vec<_>, _>>()?;
    let base = conflict::project_pending(base, &pending, model);
    write_projection(tx, message_id, &base).await
}

pub(super) async fn rebase(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
    remote: Organizable,
    model: MembershipModel,
) -> Result<bool, StoreError> {
    let has_base: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM outbox_base WHERE message_id = ?)")
            .bind(message_id)
            .fetch_one(&mut **tx)
            .await?;
    if !has_base {
        return write_projection(tx, message_id, &remote).await;
    }
    save_base(tx, message_id, &remote).await?;
    project(tx, message_id, remote, model).await
}

async fn delete_operation(tx: &mut WriteTransaction<'_>, id: i64) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM pending_deltas WHERE operation_id = ?")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM pending_operations WHERE operation_id = ?")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn prune_finished(tx: &mut WriteTransaction<'_>) -> Result<(), StoreError> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT operation_id FROM pending_operations WHERE status IN ('synced', 'obsolete')
         ORDER BY operation_id DESC LIMIT -1 OFFSET ?",
    )
    .bind(PAGE_SIZE)
    .fetch_all(&mut **tx)
    .await?;
    for id in ids {
        delete_operation(tx, id).await?;
    }
    // A confirmed baseline is only needed while some outbox history refers to it.
    sqlx::query(
        "DELETE FROM outbox_base WHERE NOT EXISTS (
            SELECT 1 FROM pending_operations o WHERE o.message_id = outbox_base.message_id
        )",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Retains the cached message and operation receipts while hiding the deleted
/// target from mailboxes. No later body fetch or undo can resurrect it locally.
pub(super) async fn mark_obsolete(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
) -> Result<(), StoreError> {
    sqlx::query("UPDATE pending_operations SET status = 'obsolete', undoable = 0 WHERE message_id = ? AND status <> 'synced'")
        .bind(message_id).execute(&mut **tx).await?;
    sqlx::query("UPDATE pending_operations SET undoable = 0 WHERE message_id = ?")
        .bind(message_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("UPDATE message_locations SET remote_missing = 1 WHERE message_id = ?")
        .bind(message_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM message_mailboxes WHERE message_id = ?")
        .bind(message_id)
        .execute(&mut **tx)
        .await?;
    prune_finished(tx).await
}

impl AccountStore {
    pub(crate) async fn outbox(
        &self,
        before: Option<OperationId>,
    ) -> Result<OutboxPage, StoreError> {
        #[derive(sqlx::FromRow)]
        struct ListedOperation {
            #[sqlx(flatten)]
            operation: OperationRow,
            subject: String,
            unread: Option<bool>,
        }

        let mut rows = sqlx::query_as::<_, ListedOperation>(
            "SELECT o.operation_id, o.message_id, o.status, o.attempted, o.undoable, m.subject,
                (SELECT unread FROM pending_deltas d WHERE d.operation_id = o.operation_id
                 AND d.kind = 'set_unread' ORDER BY d.delta_id DESC LIMIT 1) AS unread
             FROM pending_operations o JOIN messages m USING (message_id)
             WHERE o.operation_id < ? ORDER BY o.operation_id DESC LIMIT ?",
        )
        .bind(before.map_or(i64::MAX, |id| id.0))
        .bind(PAGE_SIZE + 1)
        .fetch_all(&self.readers)
        .await?;
        let older = if rows.len() > usize::try_from(PAGE_SIZE).map_err(|_| StoreError::Corrupt)? {
            rows.pop();
            rows.last()
                .map(|row| OperationId(row.operation.operation_id))
        } else {
            None
        };
        let entries = rows
            .into_iter()
            .map(|row| {
                let operation = row.operation;
                Ok(OutboxEntry {
                    id: OperationId(operation.operation_id),
                    message_id: MessageId(id_from_column(operation.message_id)?),
                    state: OperationState::from_column(&operation.status)?,
                    can_undo: operation.can_undo(),
                    subject: row.subject,
                    kind: match row.unread {
                        None => OperationKind::MailboxChange,
                        Some(false) => OperationKind::MarkRead,
                        Some(true) => OperationKind::MarkUnread,
                    },
                })
            })
            .collect::<Result<_, StoreError>>()?;
        Ok(OutboxPage { entries, older })
    }

    pub(crate) async fn undo_operation(
        &self,
        target: MessageId,
        id: OperationId,
        model: MembershipModel,
    ) -> Result<(), Error> {
        let mut guard = self.writer.lock().await;
        let mut tx = open_writer(&mut guard)?.begin().await?;
        let row = sqlx::query_as::<_, OperationRow>(
            "SELECT operation_id, message_id, status, attempted, undoable FROM pending_operations
             WHERE operation_id = ? AND message_id = ?",
        )
        .bind(id.0)
        .bind(i64::from(target.0))
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::OperationUnavailable)?;
        if row.status == "queued" && row.attempted {
            return Err(Error::OperationInProgress);
        }
        if !row.can_undo() {
            return Err(Error::OperationUnavailable);
        }

        let base = confirmed(&mut tx, row.message_id).await?;
        if row.status == "queued" {
            delete_operation(&mut tx, id.0).await?;
        } else {
            compensate(&mut tx, &row, model).await?;
        }
        project(&mut tx, row.message_id, base, model).await?;
        prune_finished(&mut tx).await?;
        tx.commit().await?;
        self.notify_change();
        Ok(())
    }

    pub(crate) async fn resolve_failure(
        &self,
        id: OperationId,
        retry: bool,
        model: MembershipModel,
    ) -> Result<(), Error> {
        let mut guard = self.writer.lock().await;
        let mut tx = open_writer(&mut guard)?.begin().await?;
        let message_id: i64 = sqlx::query_scalar(
            "SELECT message_id FROM pending_operations WHERE operation_id = ? AND status = 'failed'",
        ).bind(id.0).fetch_optional(&mut *tx).await?.ok_or(Error::OperationUnavailable)?;
        if retry {
            sqlx::query("UPDATE pending_operations SET status = 'queued', attempted = 0 WHERE operation_id = ?")
                .bind(id.0).execute(&mut *tx).await?;
        } else {
            delete_operation(&mut tx, id.0).await?;
        }
        let base = confirmed(&mut tx, message_id).await?;
        project(&mut tx, message_id, base, model).await?;
        prune_finished(&mut tx).await?;
        tx.commit().await?;
        self.notify_change();
        Ok(())
    }

    pub(crate) async fn prepare_push(
        &self,
        model: MembershipModel,
    ) -> Result<Option<PushBatch>, StoreError> {
        let mut guard = self.writer.lock().await;
        let mut tx = open_writer(&mut guard)?.begin().await?;
        let candidates = sqlx::query_as::<_, (i64, i64, String, bool, bool)>(
            "SELECT o.operation_id, o.message_id, o.status, o.attempted,
                EXISTS (SELECT 1 FROM message_locations l
                        WHERE l.message_id = o.message_id AND l.remote_missing = 0)
             FROM pending_operations o WHERE o.status IN ('queued', 'failed', 'uncertain')
             ORDER BY o.operation_id",
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|(operation, target, status, attempted, reachable)| {
            Ok(conflict::Candidate {
                operation,
                target,
                state: OperationState::from_column(&status)?,
                attempted,
                reachable,
            })
        })
        .collect::<Result<Vec<_>, StoreError>>()?;
        let Some(first) = conflict::select_batch(&candidates, MAX_BATCH_SIZE) else {
            return Ok(None);
        };
        let ids = first.operations.clone();
        let base = confirmed(&mut tx, first.target).await?;
        let mut operations = Vec::with_capacity(ids.len());
        for id in &ids {
            operations.push(operation_deltas(&mut tx, *id).await?);
            sqlx::query("UPDATE pending_operations SET attempted = 1 WHERE operation_id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        let deltas = conflict::batch_deltas(&base, &operations, model);
        let remote = remote_operation(&mut tx, first.target, &deltas).await?;
        tx.commit().await?;
        if !first.attempted {
            self.notify_change();
        }
        Ok(Some(PushBatch {
            message_id: first.target,
            ids,
            deltas,
            remote,
        }))
    }

    pub(crate) async fn finish_push(
        &self,
        batch: PushBatch,
        result: ApplyResult,
        model: MembershipModel,
    ) -> Result<(), StoreError> {
        let mut guard = self.writer.lock().await;
        let mut tx = open_writer(&mut guard)?.begin().await?;
        if result == ApplyResult::Obsolete {
            mark_obsolete(&mut tx, batch.message_id).await?;
        } else {
            let applied = matches!(result, ApplyResult::Applied | ApplyResult::Relocated(_));
            let status = if applied { "synced" } else { "failed" };
            for id in &batch.ids {
                sqlx::query("UPDATE pending_operations SET status = ? WHERE operation_id = ?")
                    .bind(status)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
            let mut base = confirmed(&mut tx, batch.message_id).await?;
            if let ApplyResult::Relocated(locations) = result {
                // A folder deletion may have moved the reported copy while the provider
                // answered; never keep a copy in a folder that no longer exists.
                let locations = follow_folder_relocations(&mut tx, locations).await?;
                replace_locations(&mut tx, batch.message_id, &locations).await?;
            }
            if applied {
                for delta in batch.deltas {
                    // Folder deletion can complete while this batch is with the provider.
                    // Never reintroduce a deleted destination from the prepared delta.
                    if let Some(mailbox) = delta.field()
                        && !mailbox_exists(&mut tx, mailbox).await?
                    {
                        continue;
                    }
                    delta.apply(&mut base, model);
                }
                save_base(&mut tx, batch.message_id, &base).await?;
            }
            project(&mut tx, batch.message_id, base, model).await?;
            prune_finished(&mut tx).await?;
        }
        prune_folder_relocations(&mut tx).await?;
        tx.commit().await?;
        self.notify_change();
        Ok(())
    }
}

async fn compensate(
    tx: &mut WriteTransaction<'_>,
    row: &OperationRow,
    model: MembershipModel,
) -> Result<(), StoreError> {
    // Undo must not override newer user intent on the same field.
    let later = sqlx::query_as::<_, DeltaRow>(
        "SELECT d.kind, d.mailbox_id, d.unread FROM pending_deltas d
         JOIN pending_operations o USING (operation_id)
         WHERE o.message_id = ? AND o.operation_id > ? AND o.status IN ('queued', 'synced', 'uncertain')",
    ).bind(row.message_id).bind(row.operation_id).fetch_all(&mut **tx).await?;
    let later = later
        .into_iter()
        .map(delta_from_row)
        .collect::<Result<Vec<_>, _>>()?;
    let own = operation_deltas(tx, row.operation_id).await?;
    let inverse = conflict::compensation(&own, &later, model);
    if !inverse.is_empty() {
        record_deltas(tx, row.message_id, &inverse, false).await?;
    }
    sqlx::query("UPDATE pending_operations SET undoable = 0 WHERE operation_id = ?")
        .bind(row.operation_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub(super) async fn replace_locations(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
    locations: &[RemoteLocation],
) -> Result<(), StoreError> {
    if locations.is_empty() {
        return Err(StoreError::Corrupt);
    }
    sqlx::query("DELETE FROM message_locations WHERE message_id = ?")
        .bind(message_id)
        .execute(&mut **tx)
        .await?;
    for location in locations {
        sqlx::query(
            "INSERT INTO message_locations (message_id, scope, reference) VALUES (?, ?, ?)",
        )
        .bind(message_id)
        .bind(&location.scope)
        .bind(&location.reference)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn remote_operation(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
    deltas: &[Delta],
) -> Result<Option<RemoteOperation>, StoreError> {
    let locations = sqlx::query_as::<_, (String, String)>(
        "SELECT scope, reference FROM message_locations WHERE message_id = ? AND remote_missing = 0
         ORDER BY scope, reference",
    )
    .bind(message_id)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .map(|(scope, reference)| RemoteLocation { scope, reference })
    .collect();
    let mut remote = Vec::with_capacity(deltas.len());
    for delta in deltas {
        let is_add = matches!(delta, Delta::AddMailbox(_));
        let mailbox = match delta {
            Delta::SetUnread(unread) => {
                remote.push(RemoteDelta::SetUnread(*unread));
                continue;
            }
            Delta::AddMailbox(mailbox) | Delta::RemoveMailbox(mailbox) => mailbox,
        };
        let reference: Option<String> =
            sqlx::query_scalar("SELECT provider_ref FROM mailboxes WHERE mailbox_id = ?")
                .bind(i64::from(mailbox.0))
                .fetch_one(&mut **tx)
                .await?;
        let Some(reference) = reference else {
            return Ok(None);
        };
        remote.push(if is_add {
            RemoteDelta::AddMailbox(reference)
        } else {
            RemoteDelta::RemoveMailbox(reference)
        });
    }
    Ok(Some(RemoteOperation {
        locations,
        deltas: remote,
    }))
}

#[derive(sqlx::FromRow)]
struct DeltaRow {
    kind: String,
    mailbox_id: Option<i64>,
    unread: Option<i64>,
}

fn delta_from_row(row: DeltaRow) -> Result<Delta, StoreError> {
    let mailbox = || {
        row.mailbox_id
            .ok_or(StoreError::Corrupt)
            .and_then(id_from_column)
            .map(MailboxId)
    };
    match row.kind.as_str() {
        "add_mailbox" => Ok(Delta::AddMailbox(mailbox()?)),
        "remove_mailbox" => Ok(Delta::RemoveMailbox(mailbox()?)),
        "set_unread" => Ok(Delta::SetUnread(
            row.unread.ok_or(StoreError::Corrupt)? != 0,
        )),
        _ => Err(StoreError::Corrupt),
    }
}

impl AccountStore {
    /// Applies `change` and queues its deltas for synchronization in one
    /// transaction. Returns its receipt ID, or `None` when nothing changed.
    pub(crate) async fn record(
        &self,
        id: MessageId,
        change: &Change,
        model: MembershipModel,
    ) -> Result<Option<OperationId>, Error> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let unread = message_unread(&mut transaction, id).await?;
        validate_mailboxes(&mut transaction, change).await?;
        let roles = role_mailboxes(&mut transaction).await?;
        let receipt = record_change(&mut transaction, id, unread, change, &roles, model).await?;
        transaction.commit().await?;
        if receipt.is_some() {
            self.notify_change();
        }
        Ok(receipt)
    }

    /// Records all applicable changes to a thread in the same transaction.
    pub(crate) async fn record_thread(
        &self,
        thread: ThreadId,
        change: &Change,
        model: MembershipModel,
    ) -> Result<Vec<RecordedChange>, Error> {
        let mut guard = self.writer.lock().await;
        let mut transaction = open_writer(&mut guard)?.begin().await?;
        let thread_id = i64::from(thread.0);
        let rows = sqlx::query!(
            r#"SELECT message_id AS "message_id!", unread FROM messages
               WHERE thread_id = ? ORDER BY received_at, message_id"#,
            thread_id
        )
        .fetch_all(&mut *transaction)
        .await?;
        if rows.is_empty() {
            return Err(Error::MessageNotFound);
        }
        validate_mailboxes(&mut transaction, change).await?;
        let roles = role_mailboxes(&mut transaction).await?;
        let messages = if matches!(change, Change::SetUnread(true) | Change::SetStarred(_)) {
            &rows[rows.len() - 1..]
        } else {
            &rows
        };
        let mut recorded = Vec::new();
        for row in messages {
            let message_id = MessageId(id_from_column(row.message_id)?);
            if let Some(operation_id) = record_change(
                &mut transaction,
                message_id,
                row.unread != 0,
                change,
                &roles,
                model,
            )
            .await?
            {
                recorded.push(RecordedChange {
                    message_id,
                    operation_id,
                });
            }
        }
        transaction.commit().await?;
        if !recorded.is_empty() {
            self.notify_change();
        }
        Ok(recorded)
    }

    /// Operations the provider refused, which only the person can retry or discard.
    pub(crate) async fn failed_operation_count(&self) -> Result<u32, StoreError> {
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM pending_operations WHERE status = 'failed'")
                .fetch_one(&self.readers)
                .await?;
        u32::try_from(count).map_err(|_| StoreError::Corrupt)
    }

    /// How many recorded operations the provider has not confirmed yet.
    pub(crate) async fn pending_operation_count(&self) -> Result<u32, StoreError> {
        let count =
            sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!: i64" FROM pending_operations WHERE status IN ('queued', 'failed', 'uncertain')"#)
                .fetch_one(&self.readers)
                .await?;
        u32::try_from(count).map_err(|_| StoreError::Corrupt)
    }
}

async fn message_unread(tx: &mut WriteTransaction<'_>, id: MessageId) -> Result<bool, Error> {
    let message_id = i64::from(id.0);
    let unread = sqlx::query_scalar!(
        "SELECT unread FROM messages WHERE message_id = ?",
        message_id
    )
    .fetch_optional(&mut **tx)
    .await?;
    let Some(unread) = unread else {
        return Err(Error::MessageNotFound);
    };
    Ok(unread != 0)
}

async fn validate_mailboxes(tx: &mut WriteTransaction<'_>, change: &Change) -> Result<(), Error> {
    let named_mailboxes: &[MailboxId] = match change {
        Change::RestoreMailboxes(mailboxes) => mailboxes,
        Change::AddLabel(mailbox)
        | Change::RemoveLabel(mailbox)
        | Change::MoveToMailbox(mailbox) => std::slice::from_ref(mailbox),
        _ => &[],
    };
    for &mailbox in named_mailboxes {
        if !mailbox_exists(tx, mailbox).await? {
            return Err(Error::MailboxNotFound);
        }
    }

    Ok(())
}

async fn reminder_stays(
    tx: &mut WriteTransaction<'_>,
    message_id: i64,
    roles: &RoleMailboxes,
) -> Result<bool, Error> {
    let reminded: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM reminders
         WHERE thread_id = (SELECT thread_id FROM messages WHERE message_id = ?))",
    )
    .bind(message_id)
    .fetch_one(&mut **tx)
    .await?;
    if !reminded {
        return Ok(true);
    }
    let siblings: Vec<i64> = sqlx::query_scalar(
        "SELECT message_id FROM messages
         WHERE thread_id = (SELECT thread_id FROM messages WHERE message_id = ?)",
    )
    .bind(message_id)
    .fetch_all(&mut **tx)
    .await?;
    for sibling in siblings {
        if roles.folder_of(&membership_of(tx, sibling).await?) == Folder::Inbox {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn record_change(
    tx: &mut WriteTransaction<'_>,
    id: MessageId,
    unread: bool,
    change: &Change,
    roles: &RoleMailboxes,
    model: MembershipModel,
) -> Result<Option<OperationId>, Error> {
    let message_id = i64::from(id.0);
    let before = Organizable {
        membership: membership_of(tx, message_id).await?,
        unread,
    };
    let (after, deltas) = plan(change, &before, roles, model)?;
    if deltas.is_empty() {
        return Ok(None);
    }
    let deleted: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM message_locations WHERE message_id = ?)
                AND NOT EXISTS(SELECT 1 FROM message_locations WHERE message_id = ? AND remote_missing = 0)",
        ).bind(message_id).bind(message_id).fetch_one(&mut **tx).await?;
    if deleted {
        return Err(Error::OperationUnavailable);
    }
    save_initial_base(tx, message_id, &before).await?;
    let id = record_deltas(tx, message_id, &deltas, true).await?;
    write_projection_from(tx, message_id, &before, &after).await?;
    if roles.folder_of(&before.membership) == Folder::Inbox
        && roles.folder_of(&after.membership) != Folder::Inbox
        && !reminder_stays(tx, message_id, roles).await?
    {
        sqlx::query!(
            "DELETE FROM reminders
             WHERE thread_id = (SELECT thread_id FROM messages WHERE message_id = ?)",
            message_id
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(Some(id))
}
