//! The OS credential store seam.
//!
//! Secrets never enter SQLite, IPC or diagnostics. The store is synchronous because
//! OS credential APIs are, and may block (for example on a user prompt), so the async
//! wrapper runs every call on a blocking thread.
use std::{fmt, sync::Arc};

use hotkey_engine::{AccountId, account::CredentialPresence};
use zeroize::Zeroizing;

/// Credential bytes with no `Debug`, `Display` or `Clone`, so they are hard to leak
/// or duplicate by accident. The bytes are zeroed when the value is dropped.
pub struct Secret(Zeroizing<Vec<u8>>);

impl Secret {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(Zeroizing::new(bytes))
    }

    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

/// The store could not complete the request. Deliberately carries no detail: the
/// OS error text may name accounts or paths, and callers only need to know that
/// this is not a provider rejection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CredentialStoreError;

impl fmt::Display for CredentialStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("credential store is unavailable")
    }
}

impl std::error::Error for CredentialStoreError {}

/// Implemented by the OS credential store and by test doubles. Entries are keyed by
/// the application's account ID, never by email address.
pub trait CredentialStore: Send + Sync + 'static {
    /// # Errors
    /// Returns an error if the store cannot be read. A missing entry is `Ok(None)`.
    fn read(&self, account: AccountId) -> Result<Option<Secret>, CredentialStoreError>;

    /// Replaces any existing entry.
    ///
    /// # Errors
    /// Returns an error unless the secret is durably stored.
    fn write(&self, account: AccountId, secret: &Secret) -> Result<(), CredentialStoreError>;

    /// Deleting a missing entry succeeds.
    ///
    /// # Errors
    /// Returns an error if the store cannot be changed.
    fn delete(&self, account: AccountId) -> Result<(), CredentialStoreError>;
}

/// Async access to a [`CredentialStore`] that keeps blocking calls off async workers.
#[derive(Clone)]
pub struct Credentials {
    store: Arc<dyn CredentialStore>,
}

impl Credentials {
    pub fn new(store: Arc<dyn CredentialStore>) -> Self {
        Self { store }
    }

    /// Whether credentials exist, without exposing them. A failure to ask is
    /// reported as `Unavailable`, never as `Absent`.
    pub async fn presence(&self, account: AccountId) -> CredentialPresence {
        match self.read(account).await {
            Ok(Some(_)) => CredentialPresence::Present,
            Ok(None) => CredentialPresence::Absent,
            Err(CredentialStoreError) => CredentialPresence::Unavailable,
        }
    }

    pub async fn read(&self, account: AccountId) -> Result<Option<Secret>, CredentialStoreError> {
        let store = Arc::clone(&self.store);
        run_blocking(move || store.read(account)).await
    }

    pub async fn write(
        &self,
        account: AccountId,
        secret: Secret,
    ) -> Result<(), CredentialStoreError> {
        let store = Arc::clone(&self.store);
        run_blocking(move || store.write(account, &secret)).await
    }

    pub async fn delete(&self, account: AccountId) -> Result<(), CredentialStoreError> {
        let store = Arc::clone(&self.store);
        run_blocking(move || store.delete(account)).await
    }
}

async fn run_blocking<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, CredentialStoreError> + Send + 'static,
) -> Result<T, CredentialStoreError> {
    // A panic inside the store is a failure to complete, not a reason to crash.
    tokio::task::spawn_blocking(call)
        .await
        .unwrap_or(Err(CredentialStoreError))
}
