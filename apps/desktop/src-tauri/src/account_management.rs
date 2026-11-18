//! Transport for account connection and status, over the account lifecycle.
//!
//! Commands return safe, typed results; secrets and provider diagnostics never
//! cross this boundary. Status is a snapshot followed by pushed updates, ordered by
//! `revision`.
use hotkey_engine::{
    AccountId,
    account::{self as engine, RemoteRevocation as EngineRevocation},
};
use serde::Serialize;
use specta::Type;
use tauri::{State, ipc::Channel};

use crate::accounts::{AccountLifecycle, LifecycleError, StatusSnapshot as EngineSnapshot};

#[derive(Debug, Clone, Copy, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Authentication {
    Disconnected,
    Connecting,
    Authenticated,
    ReconnectRequired,
    CredentialsUnavailable,
}

#[derive(Debug, Clone, Copy, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Connection {
    Checking,
    Online,
    Offline,
}

#[derive(Clone, Copy, Serialize, Type)]
#[serde(rename_all = "camelCase")]
enum SyncActivity {
    CheckingMailboxes,
    CheckingForChanges,
    DownloadingInbox,
    ReconcilingMailbox,
    DownloadingRecentHeaders,
    DownloadingBodies,
    DownloadingOlderMail,
    WaitingForNextCheck,
    DownloadsPaused,
}

impl From<hotkey_engine::SyncActivity> for SyncActivity {
    fn from(activity: hotkey_engine::SyncActivity) -> Self {
        use hotkey_engine::SyncActivity as EngineActivity;
        match activity {
            EngineActivity::CheckingMailboxes => Self::CheckingMailboxes,
            EngineActivity::CheckingForChanges => Self::CheckingForChanges,
            EngineActivity::DownloadingInbox => Self::DownloadingInbox,
            EngineActivity::ReconcilingMailbox => Self::ReconcilingMailbox,
            EngineActivity::DownloadingRecentHeaders => Self::DownloadingRecentHeaders,
            EngineActivity::DownloadingBodies => Self::DownloadingBodies,
            EngineActivity::DownloadingOlderMail => Self::DownloadingOlderMail,
            EngineActivity::WaitingForNextCheck => Self::WaitingForNextCheck,
            EngineActivity::DownloadsPaused => Self::DownloadsPaused,
        }
    }
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountStatus {
    id: u32,
    email: String,
    authentication: Authentication,
    connection: Connection,
    sync_failed: bool,
    sync_activity: Option<SyncActivity>,
    remote_revocation_pending: bool,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StatusSnapshot {
    /// Increases with every change; ignore a snapshot older than one already shown.
    revision: u32,
    accounts: Vec<AccountStatus>,
    new_account_attempt_active: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum RemoteRevocation {
    NotNeeded,
    Revoked,
    /// The provider could not be told; the grant may remain active there.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AccountError {
    AccountNotFound,
    IdentityMismatch,
    AuthorizationDenied,
    AuthorizationTimedOut,
    AuthorizationCancelled,
    ProviderUnavailable,
    ProviderFailed,
    CredentialStoreUnavailable,
    StorageUnavailable,
}

impl From<engine::Authentication> for Authentication {
    fn from(authentication: engine::Authentication) -> Self {
        match authentication {
            engine::Authentication::Disconnected => Self::Disconnected,
            engine::Authentication::Connecting => Self::Connecting,
            engine::Authentication::Authenticated => Self::Authenticated,
            engine::Authentication::ReconnectRequired => Self::ReconnectRequired,
            engine::Authentication::CredentialsUnavailable => Self::CredentialsUnavailable,
        }
    }
}

impl From<engine::Connection> for Connection {
    fn from(connection: engine::Connection) -> Self {
        match connection {
            engine::Connection::Checking => Self::Checking,
            engine::Connection::Online => Self::Online,
            engine::Connection::Offline => Self::Offline,
        }
    }
}

impl From<&engine::AccountStatus> for AccountStatus {
    fn from(status: &engine::AccountStatus) -> Self {
        Self {
            id: status.id.0,
            email: status.email.clone(),
            authentication: status.authentication.into(),
            connection: status.connection.into(),
            sync_failed: status.sync_failed,
            sync_activity: status.sync_activity.map(Into::into),
            remote_revocation_pending: status.remote_revocation_pending,
        }
    }
}

impl From<&EngineSnapshot> for StatusSnapshot {
    fn from(snapshot: &EngineSnapshot) -> Self {
        Self {
            // IPC numbers are 32-bit. Saturating would only stall stale-update
            // detection after four billion changes in one session.
            revision: u32::try_from(snapshot.revision).unwrap_or(u32::MAX),
            accounts: snapshot.accounts.iter().map(AccountStatus::from).collect(),
            new_account_attempt_active: snapshot.new_account_attempt_active,
        }
    }
}

impl From<EngineRevocation> for RemoteRevocation {
    fn from(revocation: EngineRevocation) -> Self {
        match revocation {
            EngineRevocation::NotNeeded => Self::NotNeeded,
            EngineRevocation::Revoked => Self::Revoked,
            EngineRevocation::Failed => Self::Failed,
        }
    }
}

impl From<LifecycleError> for AccountError {
    fn from(error: LifecycleError) -> Self {
        match error {
            LifecycleError::UnknownAccount => Self::AccountNotFound,
            LifecycleError::IdentityMismatch => Self::IdentityMismatch,
            LifecycleError::Denied => Self::AuthorizationDenied,
            LifecycleError::TimedOut => Self::AuthorizationTimedOut,
            LifecycleError::Cancelled => Self::AuthorizationCancelled,
            LifecycleError::ProviderUnavailable => Self::ProviderUnavailable,
            LifecycleError::ProviderFailed => Self::ProviderFailed,
            LifecycleError::CredentialStoreUnavailable => Self::CredentialStoreUnavailable,
            LifecycleError::StorageUnavailable => Self::StorageUnavailable,
        }
    }
}

/// The current status of every account.
#[tauri::command]
#[specta::specta]
pub async fn account_status(
    accounts: State<'_, AccountLifecycle>,
) -> Result<StatusSnapshot, AccountError> {
    Ok(StatusSnapshot::from(&accounts.status().snapshot()))
}

/// Sends the current snapshot, then every later change, until the frontend closes
/// the channel.
///
/// Only the latest snapshot is kept for a slow listener, so memory stays bounded.
/// A listener whose webview has gone away is dropped at its next change.
#[tauri::command]
#[specta::specta]
pub async fn watch_account_status(
    on_update: Channel<StatusSnapshot>,
    accounts: State<'_, AccountLifecycle>,
) -> Result<(), AccountError> {
    // Subscribing before sending guarantees no change falls between the first
    // snapshot and later updates.
    let mut receiver = accounts.status().subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let snapshot = StatusSnapshot::from(&*receiver.borrow_and_update());
            if on_update.send(snapshot).is_err() {
                break;
            }
            if receiver.changed().await.is_err() {
                break;
            }
        }
    });
    Ok(())
}

/// Connects a new account (`null`) or reconnects an existing one. Resolves only
/// once credentials and account metadata are both stored.
#[tauri::command]
#[specta::specta]
pub async fn connect_account(
    account_id: Option<u32>,
    accounts: State<'_, AccountLifecycle>,
) -> Result<u32, AccountError> {
    let connected = accounts.connect(account_id.map(AccountId)).await?;
    Ok(connected.0)
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_connect_account(
    account_id: Option<u32>,
    accounts: State<'_, AccountLifecycle>,
) -> Result<(), AccountError> {
    accounts.cancel_connect(account_id.map(AccountId));
    Ok(())
}

/// Stops provider access and deletes local credentials; mail and local work stay.
#[tauri::command]
#[specta::specta]
pub async fn disconnect_account(
    account_id: u32,
    accounts: State<'_, AccountLifecycle>,
) -> Result<RemoteRevocation, AccountError> {
    Ok(accounts.disconnect(AccountId(account_id)).await?.into())
}

/// Permanently removes the account. Destructive: the UI must confirm first.
#[tauri::command]
#[specta::specta]
pub async fn remove_account(
    account_id: u32,
    accounts: State<'_, AccountLifecycle>,
) -> Result<RemoteRevocation, AccountError> {
    Ok(accounts.remove(AccountId(account_id)).await?.into())
}
