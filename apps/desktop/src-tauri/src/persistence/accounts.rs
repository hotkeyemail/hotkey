//! Account records in the shared application database.
use hotkey_engine::{
    AccountId,
    account::{ExternalIdentity, StoredAuthentication},
};
use sqlx::sqlite::SqliteQueryResult;

use super::{Persistence, StorageError};

/// One stored account, including setup that was never acknowledged (`Pending`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRecord {
    pub id: AccountId,
    pub identity: ExternalIdentity,
    pub email: String,
    pub authentication: StoredAuthentication,
    pub remote_revocation_pending: bool,
}

struct AccountRow {
    id: i64,
    identity_issuer: String,
    identity_subject: String,
    email: String,
    state: String,
    remote_revocation_pending: i64,
}

impl TryFrom<AccountRow> for AccountRecord {
    type Error = StorageError;

    fn try_from(row: AccountRow) -> Result<Self, StorageError> {
        Ok(Self {
            id: account_id(row.id)?,
            identity: ExternalIdentity::new(row.identity_issuer, row.identity_subject)
                .map_err(|_| StorageError::Corrupt)?,
            email: row.email,
            authentication: authentication_from_column(&row.state)?,
            remote_revocation_pending: row.remote_revocation_pending != 0,
        })
    }
}

fn account_id(column: i64) -> Result<AccountId, StorageError> {
    u32::try_from(column)
        .map(AccountId)
        .map_err(|_| StorageError::Corrupt)
}

// These strings are the stored format; changing one needs a migration.
fn authentication_to_column(state: StoredAuthentication) -> &'static str {
    match state {
        StoredAuthentication::Pending => "pending",
        StoredAuthentication::Authenticated => "authenticated",
        StoredAuthentication::ReconnectRequired => "reconnect_required",
        StoredAuthentication::Disconnected => "disconnected",
    }
}

fn authentication_from_column(column: &str) -> Result<StoredAuthentication, StorageError> {
    match column {
        "pending" => Ok(StoredAuthentication::Pending),
        "authenticated" => Ok(StoredAuthentication::Authenticated),
        "reconnect_required" => Ok(StoredAuthentication::ReconnectRequired),
        "disconnected" => Ok(StoredAuthentication::Disconnected),
        _ => Err(StorageError::Corrupt),
    }
}

/// Writes that target one existing account must change exactly one row.
fn require_one_row(result: SqliteQueryResult) -> Result<(), StorageError> {
    if result.rows_affected() == 1 {
        Ok(())
    } else {
        Err(StorageError::NotFound)
    }
}

impl Persistence {
    /// Every stored account in ID order, including `Pending` ones.
    ///
    /// # Errors
    /// Returns `Unavailable` on read failure or `Corrupt` on unrecognized data.
    pub async fn accounts(&self) -> Result<Vec<AccountRecord>, StorageError> {
        let rows = sqlx::query_as!(
            AccountRow,
            r#"SELECT id AS "id!", identity_issuer, identity_subject, email, state,
                      remote_revocation_pending
               FROM accounts ORDER BY id"#
        )
        .fetch_all(&self.readers)
        .await?;
        rows.into_iter().map(AccountRecord::try_from).collect()
    }

    /// # Errors
    /// Returns `Unavailable` on read failure or `Corrupt` on unrecognized data.
    pub async fn account(&self, id: AccountId) -> Result<Option<AccountRecord>, StorageError> {
        let id = i64::from(id.0);
        let row = sqlx::query_as!(
            AccountRow,
            r#"SELECT id AS "id!", identity_issuer, identity_subject, email, state,
                      remote_revocation_pending
               FROM accounts WHERE id = ?"#,
            id
        )
        .fetch_optional(&self.readers)
        .await?;
        row.map(AccountRecord::try_from).transpose()
    }

    /// # Errors
    /// Returns `Unavailable` on read failure or `Corrupt` on unrecognized data.
    pub async fn account_by_identity(
        &self,
        identity: &ExternalIdentity,
    ) -> Result<Option<AccountRecord>, StorageError> {
        let issuer = identity.issuer();
        let subject = identity.subject();
        let row = sqlx::query_as!(
            AccountRow,
            r#"SELECT id AS "id!", identity_issuer, identity_subject, email, state,
                      remote_revocation_pending
               FROM accounts WHERE identity_issuer = ? AND identity_subject = ?"#,
            issuer,
            subject
        )
        .fetch_optional(&self.readers)
        .await?;
        row.map(AccountRecord::try_from).transpose()
    }

    /// Creates an unacknowledged account. It stays hidden until credentials are
    /// stored and [`Persistence::mark_authenticated`] succeeds.
    ///
    /// # Errors
    /// Returns `DuplicateIdentity` if the identity is already stored.
    pub async fn insert_pending_account(
        &self,
        identity: &ExternalIdentity,
        email: &str,
    ) -> Result<AccountRecord, StorageError> {
        let issuer = identity.issuer();
        let subject = identity.subject();
        let mut writer = self.writer.lock().await;
        let inserted = sqlx::query_scalar!(
            r#"INSERT INTO accounts(identity_issuer, identity_subject, email, state)
               VALUES (?, ?, ?, 'pending') RETURNING id AS "id!""#,
            issuer,
            subject,
            email
        )
        .fetch_one(&mut *writer)
        .await;
        let id = match inserted {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => {
                return Err(StorageError::DuplicateIdentity);
            }
            Err(error) => return Err(error.into()),
        };
        Ok(AccountRecord {
            id: account_id(id)?,
            identity: identity.clone(),
            email: email.to_owned(),
            authentication: StoredAuthentication::Pending,
            remote_revocation_pending: false,
        })
    }

    /// Acknowledges setup: the account is usable, with its latest display email.
    ///
    /// # Errors
    /// Returns `NotFound` if the account was removed.
    pub async fn mark_authenticated(&self, id: AccountId, email: &str) -> Result<(), StorageError> {
        let id = i64::from(id.0);
        let mut writer = self.writer.lock().await;
        let result = sqlx::query!(
            "UPDATE accounts
             SET state = 'authenticated', email = ?, remote_revocation_pending = 0
             WHERE id = ?",
            email,
            id
        )
        .execute(&mut *writer)
        .await?;
        require_one_row(result)
    }

    /// # Errors
    /// Returns `NotFound` if the account was removed.
    pub async fn set_authentication(
        &self,
        id: AccountId,
        state: StoredAuthentication,
    ) -> Result<(), StorageError> {
        let id = i64::from(id.0);
        let state = authentication_to_column(state);
        let mut writer = self.writer.lock().await;
        let result = sqlx::query!("UPDATE accounts SET state = ? WHERE id = ?", state, id)
            .execute(&mut *writer)
            .await?;
        require_one_row(result)
    }

    /// Stops provider access for the account. When credentials existed, records
    /// that the provider has not yet confirmed revocation.
    ///
    /// # Errors
    /// Returns `NotFound` if the account was removed.
    pub async fn mark_disconnected(
        &self,
        id: AccountId,
        revocation_pending: bool,
    ) -> Result<(), StorageError> {
        let id = i64::from(id.0);
        let revocation_pending = i64::from(revocation_pending);
        let mut writer = self.writer.lock().await;
        let result = sqlx::query!(
            "UPDATE accounts SET state = 'disconnected', remote_revocation_pending = ?
             WHERE id = ?",
            revocation_pending,
            id
        )
        .execute(&mut *writer)
        .await?;
        require_one_row(result)
    }

    /// # Errors
    /// Returns `NotFound` if the account was removed.
    pub async fn clear_revocation_pending(&self, id: AccountId) -> Result<(), StorageError> {
        let id = i64::from(id.0);
        let mut writer = self.writer.lock().await;
        let result = sqlx::query!(
            "UPDATE accounts SET remote_revocation_pending = 0 WHERE id = ?",
            id
        )
        .execute(&mut *writer)
        .await?;
        require_one_row(result)
    }

    /// Deletes the account record. Removing an absent account is not an error.
    ///
    /// # Errors
    /// Returns `Unavailable` on write failure.
    pub async fn delete_account(&self, id: AccountId) -> Result<(), StorageError> {
        let id = i64::from(id.0);
        let mut writer = self.writer.lock().await;
        sqlx::query!("DELETE FROM accounts WHERE id = ?", id)
            .execute(&mut *writer)
            .await?;
        Ok(())
    }
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|database_error| database_error.is_unique_violation())
}
