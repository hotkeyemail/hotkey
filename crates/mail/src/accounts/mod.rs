//! Account lifecycle, status observation and the seams it depends on.
//!
//! The engine owns the account rules (identity, state, recovery decisions). This
//! module coordinates the pieces that cannot share a transaction: SQLite metadata,
//! OS credentials and the identity provider. It exposes three things:
//!
//! - [`AccountLifecycle`]: connect, reconnect, cancel, disconnect and remove, plus
//!   startup recovery from interrupted work.
//! - `StatusHub`: a snapshot of every account's status with pushed updates.
//! - The `CredentialStore` and `IdentityProvider` seams, which vary between the
//!   OS, real providers and tests.
mod attempts;
mod credentials;
#[cfg(unix)]
mod development_store;
mod google;
mod keychain;
mod lifecycle;
mod provider;
mod status;
#[cfg(test)]
mod tests;

use std::fmt;

pub use credentials::{CredentialStore, CredentialStoreError, Credentials, Secret};
#[cfg(unix)]
pub use development_store::DevelopmentCredentialStore;
pub use google::GoogleProvider;
pub use keychain::KeychainCredentialStore;
pub use lifecycle::{AccountLifecycle, LifecycleConfig};
pub use provider::{
    AuthorizationRequest, AuthorizedAccount, IdentityProvider, ProviderError, ProviderFuture,
    UnavailableProvider,
};
pub use status::{StatusHub, StatusSnapshot};

/// Sanitized account-operation failures, safe to show and to send over IPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleError {
    UnknownAccount,
    /// The authorized account is not the account being reconnected. The original
    /// account is unchanged and the new credentials were not stored.
    IdentityMismatch,
    /// The user declined or closed the authorization.
    Denied,
    TimedOut,
    /// The attempt was cancelled, or its account was disconnected or removed.
    Cancelled,
    /// No identity provider is available.
    ProviderUnavailable,
    ProviderFailed,
    /// The OS credential store failed. This is not a provider rejection.
    CredentialStoreUnavailable,
    StorageUnavailable,
}

impl fmt::Display for LifecycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownAccount => "account not found",
            Self::IdentityMismatch => "the authorized account is not the account being reconnected",
            Self::Denied => "authorization was declined",
            Self::TimedOut => "authorization timed out",
            Self::Cancelled => "authorization was cancelled",
            Self::ProviderUnavailable => "no account provider is available",
            Self::ProviderFailed => "the account provider could not be reached",
            Self::CredentialStoreUnavailable => "the system credential store is unavailable",
            Self::StorageUnavailable => "local account storage is unavailable",
        })
    }
}

impl std::error::Error for LifecycleError {}

impl From<crate::persistence::StorageError> for LifecycleError {
    fn from(error: crate::persistence::StorageError) -> Self {
        match error {
            crate::persistence::StorageError::NotFound => Self::UnknownAccount,
            crate::persistence::StorageError::Unavailable(_)
            | crate::persistence::StorageError::Corrupt
            | crate::persistence::StorageError::DuplicateIdentity => Self::StorageUnavailable,
        }
    }
}

impl From<credentials::CredentialStoreError> for LifecycleError {
    fn from(_: credentials::CredentialStoreError) -> Self {
        Self::CredentialStoreUnavailable
    }
}

impl From<ProviderError> for LifecycleError {
    fn from(error: ProviderError) -> Self {
        match error {
            ProviderError::Denied => Self::Denied,
            ProviderError::Unavailable => Self::ProviderUnavailable,
            ProviderError::Failed => Self::ProviderFailed,
        }
    }
}
