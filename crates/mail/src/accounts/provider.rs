//! The identity provider seam: browser authorization and credential revocation.
//!
//! Provider-specific protocol details (scopes, endpoints, token formats) live in
//! concrete adapters. The lifecycle only sees a verified identity and an opaque
//! credential.
use std::{fmt, future::Future, pin::Pin, sync::Arc, time::SystemTime};

use hotkey_engine::{account::ExternalIdentity, provider::ProviderError as MailError};

use super::credentials::Secret;

pub type ProviderFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Sanitized provider failures. None carries provider diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderError {
    /// The user declined or closed the authorization.
    Denied,
    /// No provider is configured, so authorization cannot start.
    Unavailable,
    /// The provider or network failed. Not a statement about the credentials.
    Failed,
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Denied => "authorization was declined",
            Self::Unavailable => "no account provider is configured",
            Self::Failed => "the account provider request failed",
        })
    }
}

impl std::error::Error for ProviderError {}

pub struct AuthorizationRequest {
    /// Email to preselect when reconnecting; a display hint only, never identity.
    pub login_hint: Option<String>,
}

/// The result of a completed authorization. The identity must be verified by the
/// adapter (for example by validating an identity token), not inferred from an
/// email address.
pub struct AuthorizedAccount {
    pub identity: ExternalIdentity,
    pub email: String,
    pub credentials: Secret,
}

/// Push notifications for one account: registering the provider's change hints and
/// the identity proof a relay needs to route them. Tokens are returned to the caller
/// that connects the relay and must not be logged or stored.
pub trait PushChannel: Send + Sync {
    /// A current identity token for the relay.
    fn id_token(&self) -> ProviderFuture<'_, Result<String, MailError>>;

    /// Registers or renews notifications and reports when the registration lapses.
    fn start(&self) -> ProviderFuture<'_, Result<SystemTime, MailError>>;

    /// Ends notifications for the account.
    fn stop(&self) -> ProviderFuture<'_, Result<(), MailError>>;
}

/// Implemented by concrete provider adapters and by test doubles.
pub trait IdentityProvider: Send + Sync + 'static {
    /// Creates the mail adapter for an authenticated account, when available.
    fn mail_provider(
        &self,
        _account: hotkey_engine::AccountId,
        _credentials: super::credentials::Credentials,
    ) -> Option<std::sync::Arc<dyn hotkey_engine::provider::MailProvider>> {
        None
    }

    /// Creates the push channel for an authenticated account, when the provider and
    /// the build configuration offer one.
    fn push_channel(
        &self,
        _account: hotkey_engine::AccountId,
        _credentials: super::credentials::Credentials,
    ) -> Option<Arc<dyn PushChannel>> {
        None
    }

    /// Runs the interactive authorization. The returned future may take minutes.
    ///
    /// Dropping the future must cancel the flow and release any listener it opened:
    /// the caller drops it on cancellation, timeout and disconnect.
    fn authorize(
        &self,
        request: AuthorizationRequest,
    ) -> ProviderFuture<'_, Result<AuthorizedAccount, ProviderError>>;

    /// Asks the provider to revoke credentials.
    fn revoke<'a>(
        &'a self,
        credentials: &'a Secret,
    ) -> ProviderFuture<'a, Result<(), ProviderError>>;
}

/// Stands in until a provider adapter is approved and implemented.
pub struct UnavailableProvider;

impl IdentityProvider for UnavailableProvider {
    fn authorize(
        &self,
        _request: AuthorizationRequest,
    ) -> ProviderFuture<'_, Result<AuthorizedAccount, ProviderError>> {
        Box::pin(async { Err(ProviderError::Unavailable) })
    }

    fn revoke<'a>(
        &'a self,
        _credentials: &'a Secret,
    ) -> ProviderFuture<'a, Result<(), ProviderError>> {
        Box::pin(async { Err(ProviderError::Unavailable) })
    }
}
