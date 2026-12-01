//! Opens a complete Hotkey mail session for desktop and headless clients.
//!
//! Use [`MailRuntime`] to recover accounts and start synchronization, then call
//! the typed [`engine`] commands and subscribe to their change notifications.
//! The host owns interaction, credential configuration, and process shutdown.

mod accounts;
mod appearance;
mod persistence;

#[cfg(unix)]
pub use accounts::DevelopmentCredentialStore;
pub use accounts::{
    AccountLifecycle, AccountPresentation, AuthorizationRequest, AuthorizedAccount,
    CredentialStore, CredentialStoreError, Credentials, GoogleProvider, IdentityProvider,
    KeychainCredentialStore, LifecycleConfig, LifecycleError, ProviderError, ProviderFuture,
    PushChannel, Secret, StatusHub, StatusSnapshot, UnavailableProvider,
    relay_url_from_environment,
};
pub use appearance::{
    AccountAppearance, AccountColor, AccountIcon, AppearanceError, MAX_NAME_CHARS, ProviderKind,
};
pub use hotkey_engine as engine;

use std::{
    fmt,
    fs::{File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use engine::Engine;
use persistence::Persistence;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupError {
    /// Another Hotkey runtime owns this directory.
    AlreadyOpen,
    /// The directory or its database could not be opened or recovered.
    StorageUnavailable,
}

impl fmt::Display for StartupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::AlreadyOpen => "this Hotkey profile is already open",
            Self::StorageUnavailable => "local account storage is unavailable",
        })
    }
}

impl std::error::Error for StartupError {}

/// Owns a profile's account lifecycle, mail stores and synchronization workers.
///
/// Only one runtime can open a profile at a time. An application uses one instance
/// for all its windows or clients. Stop accepting commands and await [`Self::shutdown`]
/// before dropping the runtime to hand the profile to another process.
pub struct MailRuntime {
    accounts: AccountLifecycle,
    engine: Arc<Engine>,
    // Release the lease after dropping account metadata and mail handles.
    _lease: File,
}

impl MailRuntime {
    /// Recovers account metadata and local mail using the provided credential and
    /// identity adapters. With `config.start_workers`, authenticated accounts sync
    /// in the background. The store must be the one associated with this profile.
    ///
    /// # Errors
    /// Returns [`StartupError::AlreadyOpen`] if the profile is in use and
    /// [`StartupError::StorageUnavailable`] if storage setup or recovery fails.
    pub async fn open(
        directory: PathBuf,
        credentials: Arc<dyn CredentialStore>,
        provider: Arc<dyn IdentityProvider>,
        config: LifecycleConfig,
    ) -> Result<Self, StartupError> {
        let lease_directory = directory.clone();
        let lease = tokio::task::spawn_blocking(move || lock_profile(&lease_directory))
            .await
            .map_err(|_| StartupError::StorageUnavailable)??;
        let persistence = Arc::new(
            Persistence::open(&directory)
                .await
                .map_err(|_| StartupError::StorageUnavailable)?,
        );
        let engine = Arc::new(Engine::new(directory.join("accounts")));
        let accounts = AccountLifecycle::start(
            persistence,
            Arc::clone(&engine),
            Credentials::new(credentials),
            provider,
            config,
        )
        .await
        .map_err(|_| StartupError::StorageUnavailable)?;
        Ok(Self {
            accounts,
            engine,
            _lease: lease,
        })
    }

    /// Account setup, removal, and observable authentication and sync status.
    pub fn accounts(&self) -> &AccountLifecycle {
        &self.accounts
    }

    /// Typed mail commands, queries, and change notifications for this profile.
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Stops workers and closes their mail databases. Keep the runtime alive
    /// until shutdown finishes so its profile remains exclusively owned.
    pub async fn shutdown(&self, grace: Duration) {
        self.accounts.shutdown(grace).await;
    }
}

fn lock_profile(directory: &Path) -> Result<File, StartupError> {
    std::fs::create_dir_all(directory).map_err(|_| StartupError::StorageUnavailable)?;
    // Keep the file on disk. Removing it could let two processes lock different
    // files under the same name.
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join(".hotkey.lock"))
        .map_err(|_| StartupError::StorageUnavailable)?;
    lock.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => StartupError::AlreadyOpen,
        TryLockError::Error(_) => StartupError::StorageUnavailable,
    })?;
    Ok(lock)
}
