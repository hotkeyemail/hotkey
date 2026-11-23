//! Transport for account connection and status, over the account lifecycle.
//!
//! Commands return safe, typed results; secrets and provider diagnostics never
//! cross this boundary. Status is a snapshot followed by pushed updates, ordered by
//! `revision`.
use hotkey_engine::{
    AccountId,
    account::{self as engine, RemoteRevocation as EngineRevocation},
};
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{State, ipc::Channel};

use hotkey_mail::{
    AccountAppearance as MailAppearance, AccountColor as MailColor, AccountIcon as MailIcon,
    AccountPresentation, LifecycleError, MailRuntime, StatusSnapshot as EngineSnapshot,
};
use std::sync::Arc;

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

/// Declares an enum of storage keys with conversions to and from the mail crate's own.
macro_rules! keyed {
    ($(#[$meta:meta])* $name:ident <-> $mail:ident { $($variant:ident),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
        #[serde(rename_all = "camelCase")]
        pub enum $name {
            $($variant),+
        }

        impl From<$mail> for $name {
            fn from(value: $mail) -> Self {
                match value {
                    $($mail::$variant => Self::$variant),+
                }
            }
        }

        impl From<$name> for $mail {
            fn from(value: $name) -> Self {
                match value {
                    $($name::$variant => Self::$variant),+
                }
            }
        }
    };
}

keyed! {
    /// A swatch from the fixed account palette.
    AccountColor <-> MailColor {
        Red, Blue, Green, Orange, Purple, Teal, Pink, Yellow, Indigo, Gray,
    }
}

keyed! {
    /// The provider's logo, or one icon of the curated set.
    AccountIcon <-> MailIcon {
        Provider, Briefcase, Home, Heart, Star, User, Users, Building, Graduation, Shopping,
        Code, Game, Music, Camera, Plane, Car, Book, Coffee, Rocket, Shield, Globe, Wallet,
        Gift, Leaf, Bolt,
    }
}

/// How the person sees an account. The name is the person's own text: no `Debug`.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountAppearance {
    name: String,
    color: AccountColor,
    icon: AccountIcon,
}

impl From<&MailAppearance> for AccountAppearance {
    fn from(appearance: &MailAppearance) -> Self {
        Self {
            name: appearance.name().to_owned(),
            color: appearance.color().into(),
            icon: appearance.icon().into(),
        }
    }
}

/// The person's edit of an account's appearance. The name is their own text: no `Debug`.
#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountAppearanceRequest {
    name: String,
    color: AccountColor,
    icon: AccountIcon,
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
    /// Unix milliseconds of the last completed pass this session, as a string to
    /// preserve the integer; `null` before the first pass completes.
    last_synced_at: Option<String>,
    remote_revocation_pending: bool,
    appearance: AccountAppearance,
    /// Unix milliseconds of the first connection, as a string to preserve the integer;
    /// `null` for accounts connected before it was recorded.
    connected_at: Option<String>,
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
    /// The account name is empty, too long or has control characters.
    NameInvalid,
    /// Another account already has this name.
    NameTaken,
    /// The order did not list every connected account exactly once.
    OrderInvalid,
    UncertainMessages,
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

impl AccountStatus {
    fn new(status: &engine::AccountStatus, presentation: &AccountPresentation) -> Self {
        Self {
            appearance: (&presentation.appearance).into(),
            connected_at: presentation.connected_at.map(|moment| moment.to_string()),
            id: status.id.0,
            email: status.email.clone(),
            authentication: status.authentication.into(),
            connection: status.connection.into(),
            sync_failed: status.sync_failed,
            sync_activity: status.sync_activity.map(Into::into),
            last_synced_at: status.last_synced_at.map(|moment| moment.to_string()),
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
            // The hub publishes both lists in the same order, one entry per account.
            accounts: snapshot
                .accounts
                .iter()
                .zip(&snapshot.presentations)
                .map(|(status, presentation)| AccountStatus::new(status, presentation))
                .collect(),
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
            LifecycleError::NameInvalid => Self::NameInvalid,
            LifecycleError::NameTaken => Self::NameTaken,
            LifecycleError::UncertainMessages => Self::UncertainMessages,
            LifecycleError::OrderInvalid => Self::OrderInvalid,
        }
    }
}

/// The current status of every account.
#[tauri::command]
#[specta::specta]
pub async fn account_status(
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<StatusSnapshot, AccountError> {
    Ok(StatusSnapshot::from(&mail.accounts().status().snapshot()))
}

/// The running status listeners, so each can be stopped when its webview listener
/// goes away. A listener that outlived its page would keep a task and a channel
/// subscription alive for the whole session.
#[derive(Default)]
pub struct StatusWatchers {
    next_id: std::sync::atomic::AtomicU32,
    running: std::sync::Mutex<BTreeMap<u32, tauri::async_runtime::JoinHandle<()>>>,
}

impl StatusWatchers {
    fn start(&self, task: tauri::async_runtime::JoinHandle<()>) -> u32 {
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut running = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Listeners that ended on their own (a closed hub or a failed send) are
        // dropped here, so the table cannot grow across many page loads.
        running.retain(|_, task| !is_finished(task));
        running.insert(id, task);
        id
    }

    /// Stops the listener. Unknown or already finished listeners are ignored.
    fn stop(&self, id: u32) {
        let task = self
            .running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&id);
        if let Some(task) = task {
            task.abort();
        }
    }
}

fn is_finished(task: &tauri::async_runtime::JoinHandle<()>) -> bool {
    match task {
        tauri::async_runtime::JoinHandle::Tokio(handle) => handle.is_finished(),
    }
}

/// Sends the current snapshot, then every later change, until the frontend stops it
/// with [`unwatch_account_status`] or the webview goes away. Returns the listener's
/// ID for that call.
///
/// Only the latest snapshot is kept for a slow listener, so memory stays bounded.
/// A listener whose webview has gone away is dropped at its next change.
#[tauri::command]
#[specta::specta]
pub async fn watch_account_status(
    on_update: Channel<StatusSnapshot>,
    mail: State<'_, Arc<MailRuntime>>,
    watchers: State<'_, StatusWatchers>,
) -> Result<u32, AccountError> {
    // Subscribing before sending guarantees no change falls between the first
    // snapshot and later updates.
    let mut receiver = mail.accounts().status().subscribe();
    let task = tauri::async_runtime::spawn(async move {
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
    Ok(watchers.start(task))
}

/// Stops a listener started by [`watch_account_status`].
#[tauri::command]
#[specta::specta]
pub async fn unwatch_account_status(
    listener_id: u32,
    watchers: State<'_, StatusWatchers>,
) -> Result<(), AccountError> {
    watchers.stop(listener_id);
    Ok(())
}

/// Connects a new account (`null`) or reconnects an existing one. Resolves only
/// once credentials and account metadata are both stored.
#[tauri::command]
#[specta::specta]
pub async fn connect_account(
    account_id: Option<u32>,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<u32, AccountError> {
    let connected = mail.accounts().connect(account_id.map(AccountId)).await?;
    Ok(connected.0)
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_connect_account(
    account_id: Option<u32>,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<(), AccountError> {
    mail.accounts().cancel_connect(account_id.map(AccountId));
    Ok(())
}

/// Stops provider access and deletes local credentials; mail and local work stay.
#[tauri::command]
#[specta::specta]
pub async fn disconnect_account(
    account_id: u32,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<RemoteRevocation, AccountError> {
    Ok(mail
        .accounts()
        .disconnect(AccountId(account_id))
        .await?
        .into())
}

/// Permanently removes the account. Destructive: the UI must confirm first.
#[tauri::command]
#[specta::specta]
pub async fn remove_account(
    account_id: u32,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<RemoteRevocation, AccountError> {
    Ok(mail.accounts().remove(AccountId(account_id)).await?.into())
}

/// Replaces an account's name, color and icon.
#[tauri::command]
#[specta::specta]
pub async fn set_account_appearance(
    account_id: u32,
    appearance: AccountAppearanceRequest,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<(), AccountError> {
    let appearance = MailAppearance::new(
        &appearance.name,
        appearance.color.into(),
        appearance.icon.into(),
    )
    .map_err(|_| AccountError::NameInvalid)?;
    mail.accounts()
        .set_appearance(AccountId(account_id), &appearance)
        .await?;
    Ok(())
}

/// Stores the person's order of accounts: every connected account once, first first.
#[tauri::command]
#[specta::specta]
pub async fn reorder_accounts(
    order: Vec<u32>,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<(), AccountError> {
    let order: Vec<AccountId> = order.into_iter().map(AccountId).collect();
    mail.accounts().reorder(&order).await?;
    Ok(())
}

/// Local work that removing an account would destroy.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UnsentWork {
    /// Organizing changes the provider has not confirmed.
    pending_operations: u32,
    /// Messages not yet sent: waiting, sending, refused or uncertain.
    unsent_messages: u32,
    /// Drafts the provider does not hold as last written.
    unsynced_drafts: u32,
}

/// What removing the account would lose, for the confirmation. Reads the local
/// database only. Fails with `sourceUnavailable` when the mail cannot be opened,
/// in which case the loss is unknown and the interface must say so.
#[tauri::command]
#[specta::specta]
pub async fn unsent_work(
    account_id: u32,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<UnsentWork, crate::commands::CommandError> {
    let engine = mail.engine();
    let work = engine.unsent_work(AccountId(account_id)).await?;
    Ok(UnsentWork {
        pending_operations: work.pending_operations,
        unsent_messages: work.unsent_messages,
        unsynced_drafts: work.unsynced_drafts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hotkey_mail::StatusSnapshot as HubSnapshot;

    /// A stand-in for a listener: it holds a subscription the way the real one does.
    fn listener_holding(
        receiver: tokio::sync::watch::Receiver<HubSnapshot>,
    ) -> tauri::async_runtime::JoinHandle<()> {
        tauri::async_runtime::spawn(async move {
            let _subscription = receiver;
            std::future::pending::<()>().await;
        })
    }

    #[tokio::test]
    async fn stopping_a_listener_releases_its_subscription() {
        let (hub, _) = tokio::sync::watch::channel(HubSnapshot {
            revision: 0,
            accounts: Vec::new(),
            presentations: Vec::new(),
            new_account_attempt_active: false,
        });
        let watchers = StatusWatchers::default();
        let listener = watchers.start(listener_holding(hub.subscribe()));
        let other = watchers.start(listener_holding(hub.subscribe()));
        assert_ne!(listener, other);
        assert_eq!(hub.receiver_count(), 2);

        watchers.stop(listener);
        // Aborting is asynchronous: wait until the task has dropped its receiver.
        for _ in 0..100 {
            if hub.receiver_count() == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }

        assert_eq!(hub.receiver_count(), 1, "only the other listener remains");
        // Stopping twice, or an unknown listener, is harmless.
        watchers.stop(listener);
        watchers.stop(u32::MAX);
        watchers.stop(other);
    }
}
