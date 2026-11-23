//! Account records in the shared application database.
use hotkey_engine::{
    AccountId,
    account::{ExternalIdentity, StoredAuthentication},
};
use sqlx::{Connection, sqlite::SqliteQueryResult};

use super::{Persistence, StorageError};
use crate::appearance::{
    AccountAppearance, AccountColor, AccountIcon, ProviderKind, default_appearance,
};

/// One stored account, including setup that was never acknowledged (`Pending`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRecord {
    pub id: AccountId,
    pub identity: ExternalIdentity,
    pub email: String,
    pub authentication: StoredAuthentication,
    pub remote_revocation_pending: bool,
    pub appearance: AccountAppearance,
    /// Where the person put the account; accounts sort by it, then by ID.
    pub position: u32,
    /// Unix milliseconds of the first acknowledged connection, when known.
    pub connected_at: Option<i64>,
}

struct AccountRow {
    id: i64,
    identity_issuer: String,
    identity_subject: String,
    email: String,
    state: String,
    remote_revocation_pending: i64,
    name: Option<String>,
    color: Option<String>,
    icon: Option<String>,
    position: Option<i64>,
    connected_at: Option<i64>,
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
            appearance: appearance_from_columns(
                row.name.as_deref(),
                row.color.as_deref(),
                row.icon.as_deref(),
            )?,
            position: row
                .position
                .and_then(|position| u32::try_from(position).ok())
                .ok_or(StorageError::Corrupt)?,
            connected_at: row.connected_at,
        })
    }
}

/// The migration fills every column, so a missing or unknown value is corrupt storage.
fn appearance_from_columns(
    name: Option<&str>,
    color: Option<&str>,
    icon: Option<&str>,
) -> Result<AccountAppearance, StorageError> {
    let (Some(name), Some(color), Some(icon)) = (name, color, icon) else {
        return Err(StorageError::Corrupt);
    };
    let color = AccountColor::parse(color).map_err(|_| StorageError::Corrupt)?;
    let icon = AccountIcon::parse(icon).map_err(|_| StorageError::Corrupt)?;
    AccountAppearance::new(name, color, icon).map_err(|_| StorageError::Corrupt)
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
    /// Every stored account in the person's order, including `Pending` ones.
    ///
    /// # Errors
    /// Returns `Unavailable` on read failure or `Corrupt` on unrecognized data.
    pub async fn accounts(&self) -> Result<Vec<AccountRecord>, StorageError> {
        let rows = sqlx::query_as!(
            AccountRow,
            r#"SELECT id AS "id!", identity_issuer, identity_subject, email, state,
                      remote_revocation_pending, name, color, icon, position, connected_at
               FROM accounts ORDER BY position, id"#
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
                      remote_revocation_pending, name, color, icon, position, connected_at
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
                      remote_revocation_pending, name, color, icon, position, connected_at
               FROM accounts WHERE identity_issuer = ? AND identity_subject = ?"#,
            issuer,
            subject
        )
        .fetch_optional(&self.readers)
        .await?;
        row.map(AccountRecord::try_from).transpose()
    }

    /// Creates an unacknowledged account with the appearance a new account starts with,
    /// last in the person's order. It stays hidden until credentials are stored and
    /// [`Persistence::mark_authenticated`] succeeds.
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
        // Reading what is taken and inserting happen under the writer lock, so two
        // simultaneous connections cannot be given the same default name.
        let mut writer = self.writer.lock().await;
        let taken = sqlx::query!("SELECT name, color, icon FROM accounts")
            .fetch_all(&mut *writer)
            .await?
            .into_iter()
            .map(|row| {
                appearance_from_columns(
                    row.name.as_deref(),
                    row.color.as_deref(),
                    row.icon.as_deref(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let appearance = default_appearance(ProviderKind::from_issuer(issuer), &taken);
        let name = appearance.name();
        let color = appearance.color().as_str();
        let icon = appearance.icon().as_str();
        let inserted = sqlx::query!(
            r#"INSERT INTO accounts(identity_issuer, identity_subject, email, state,
                                    name, color, icon, position)
               VALUES (?, ?, ?, 'pending', ?, ?, ?,
                       (SELECT COALESCE(MAX(position), 0) + 1 FROM accounts))
               RETURNING id AS "id!", position AS "position!""#,
            issuer,
            subject,
            email,
            name,
            color,
            icon
        )
        .fetch_one(&mut *writer)
        .await;
        let inserted = match inserted {
            Ok(inserted) => inserted,
            Err(error) if is_unique_violation(&error, "accounts.identity") => {
                return Err(StorageError::DuplicateIdentity);
            }
            Err(error) => return Err(error.into()),
        };
        Ok(AccountRecord {
            id: account_id(inserted.id)?,
            identity: identity.clone(),
            email: email.to_owned(),
            authentication: StoredAuthentication::Pending,
            remote_revocation_pending: false,
            appearance,
            position: u32::try_from(inserted.position).map_err(|_| StorageError::Corrupt)?,
            connected_at: None,
        })
    }

    /// Acknowledges setup: the account is usable, with its latest display email. The
    /// first acknowledgment also records `connected_at` (Unix milliseconds); a later
    /// reconnection keeps it.
    ///
    /// # Errors
    /// Returns `NotFound` if the account was removed.
    pub async fn mark_authenticated(
        &self,
        id: AccountId,
        email: &str,
        connected_at: i64,
    ) -> Result<(), StorageError> {
        let mut writer = self.writer.lock().await;
        // Only pending setup can establish a first-connection timestamp. A migrated
        // acknowledged account with no timestamp must keep that history unknown.
        let connected_at = match self.account(id).await? {
            Some(record) if record.authentication == StoredAuthentication::Pending => {
                Some(connected_at)
            }
            Some(record) => record.connected_at,
            None => return Err(StorageError::NotFound),
        };
        let id = i64::from(id.0);
        let result = sqlx::query!(
            "UPDATE accounts
             SET state = 'authenticated', email = ?, remote_revocation_pending = 0,
                 connected_at = COALESCE(connected_at, ?)
             WHERE id = ?",
            email,
            connected_at,
            id
        )
        .execute(&mut *writer)
        .await?;
        require_one_row(result)
    }

    /// Replaces the account's name, color and icon.
    ///
    /// # Errors
    /// Returns `NotFound` if the account was removed and `NameTaken` if another
    /// account already has the name, compared without regard to ASCII case.
    pub async fn update_appearance(
        &self,
        id: AccountId,
        appearance: &AccountAppearance,
    ) -> Result<(), StorageError> {
        let id = i64::from(id.0);
        let name = appearance.name();
        let color = appearance.color().as_str();
        let icon = appearance.icon().as_str();
        let mut writer = self.writer.lock().await;
        let result = sqlx::query!(
            "UPDATE accounts SET name = ?, color = ?, icon = ? WHERE id = ?",
            name,
            color,
            icon,
            id
        )
        .execute(&mut *writer)
        .await;
        match result {
            Ok(result) => require_one_row(result),
            Err(error) if is_unique_violation(&error, "accounts.name") => {
                Err(StorageError::NameTaken)
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Stores the person's order. `order` must list every acknowledged account exactly
    /// once; the change is all or nothing.
    ///
    /// # Errors
    /// Returns `InvalidOrder` when `order` omits, repeats or invents an account.
    pub async fn reorder_accounts(&self, order: &[AccountId]) -> Result<(), StorageError> {
        let mut writer = self.writer.lock().await;
        let mut transaction = writer.begin().await?;
        let mut current: Vec<u32> =
            sqlx::query_scalar!(r#"SELECT id AS "id!" FROM accounts WHERE state != 'pending'"#)
                .fetch_all(&mut *transaction)
                .await?
                .into_iter()
                .map(|id| u32::try_from(id).map_err(|_| StorageError::Corrupt))
                .collect::<Result<_, _>>()?;
        let mut requested: Vec<u32> = order.iter().map(|id| id.0).collect();
        current.sort_unstable();
        requested.sort_unstable();
        if current != requested {
            return Err(StorageError::InvalidOrder);
        }
        for (index, id) in order.iter().enumerate() {
            let id = i64::from(id.0);
            let position = i64::try_from(index + 1).map_err(|_| StorageError::Corrupt)?;
            sqlx::query!(
                "UPDATE accounts SET position = ? WHERE id = ?",
                position,
                id
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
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

/// Whether `error` is a uniqueness violation on `column` (as `table.column`).
fn is_unique_violation(error: &sqlx::Error, column: &str) -> bool {
    error.as_database_error().is_some_and(|database_error| {
        database_error.is_unique_violation() && database_error.message().contains(column)
    })
}
