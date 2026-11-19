//! Account identity, authentication state and interrupted-setup recovery rules.
//!
//! These are pure rules. Persistence, OS credential access and provider
//! authorization belong to adapters, which report facts (what was stored, whether a
//! credential exists) and apply the decisions made here.

use std::fmt;

use crate::AccountId;

const MAX_IDENTITY_PART_BYTES: usize = 512;

/// Why an account value was rejected. Carries no account data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountError {
    InvalidIdentity,
}

impl fmt::Display for AccountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidIdentity => "provider identity is empty or too long",
        })
    }
}

impl std::error::Error for AccountError {}

/// A provider-verified identity: who the issuer says this account is.
///
/// This, not the email address, decides whether two authorizations are the same
/// account. The issuer is an opaque string so provider-specific identifiers stay
/// inside provider adapters.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ExternalIdentity {
    issuer: String,
    subject: String,
}

impl ExternalIdentity {
    /// # Errors
    /// Returns `InvalidIdentity` if either part is empty or longer than 512 bytes.
    pub fn new(
        issuer: impl Into<String>,
        subject: impl Into<String>,
    ) -> Result<Self, AccountError> {
        let issuer = issuer.into();
        let subject = subject.into();
        let acceptable = |part: &str| !part.is_empty() && part.len() <= MAX_IDENTITY_PART_BYTES;
        if !acceptable(&issuer) || !acceptable(&subject) {
            return Err(AccountError::InvalidIdentity);
        }
        Ok(Self { issuer, subject })
    }

    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    pub fn subject(&self) -> &str {
        &self.subject
    }
}

// The subject identifies a person, so it stays out of diagnostics.
impl fmt::Debug for ExternalIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExternalIdentity")
            .field("issuer", &self.issuer)
            .field("subject", &"<redacted>")
            .finish()
    }
}

/// The authentication state that survives a restart.
///
/// `Pending` marks setup that was started but never acknowledged as connected.
/// Pending accounts are not shown to users; recovery finalizes or discards them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredAuthentication {
    Pending,
    Authenticated,
    ReconnectRequired,
    Disconnected,
}

/// What users see for authentication, including transient and derived states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authentication {
    Disconnected,
    Connecting,
    /// Usable credentials are available; the provider has not necessarily just
    /// validated them.
    Authenticated,
    /// The provider rejected the credentials, or they are gone.
    ReconnectRequired,
    /// The OS credential store could not be read. This is not a rejection by the
    /// provider, and reconnecting will not necessarily help.
    CredentialsUnavailable,
}

impl Authentication {
    /// Derives the displayed state. A connection attempt in progress hides the
    /// stored state; an unreadable credential store only affects accounts that
    /// would otherwise be authenticated.
    pub fn derive(
        stored: StoredAuthentication,
        attempt_in_progress: bool,
        credentials_unavailable: bool,
    ) -> Self {
        if attempt_in_progress {
            return Self::Connecting;
        }
        match stored {
            StoredAuthentication::Authenticated if credentials_unavailable => {
                Self::CredentialsUnavailable
            }
            StoredAuthentication::Authenticated => Self::Authenticated,
            StoredAuthentication::ReconnectRequired => Self::ReconnectRequired,
            // Pending setup is never shown, so treat it like the unconnected state.
            StoredAuthentication::Disconnected | StoredAuthentication::Pending => {
                Self::Disconnected
            }
        }
    }
}

/// Reachability learned from real provider requests and OS network changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    /// Startup or unknown. Never invented from timers.
    Checking,
    /// A recent provider request succeeded; this is not a guarantee about now.
    Online,
    Offline,
}

/// The status of one account as presented to users.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountStatus {
    pub id: AccountId,
    pub email: String,
    pub authentication: Authentication,
    pub connection: Connection,
    /// The current sync worker stopped after a permanent failure.
    pub sync_failed: bool,
    pub sync_activity: Option<crate::SyncActivity>,
    /// When a synchronization pass last completed in this session, in Unix
    /// milliseconds. `None` until the first pass completes.
    pub last_synced_at: Option<i64>,
    /// The provider has not confirmed that this account's credentials were revoked.
    pub remote_revocation_pending: bool,
}

// Email addresses stay out of diagnostics.
impl fmt::Debug for AccountStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountStatus")
            .field("id", &self.id)
            .field("email", &"<redacted>")
            .field("authentication", &self.authentication)
            .field("connection", &self.connection)
            .field("sync_failed", &self.sync_failed)
            .field("sync_activity", &self.sync_activity)
            .field("last_synced_at", &self.last_synced_at)
            .field("remote_revocation_pending", &self.remote_revocation_pending)
            .finish()
    }
}

/// What the OS credential store said about an account's credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialPresence {
    Present,
    Absent,
    /// The store could not be read. Nothing is known about the credentials.
    Unavailable,
}

/// The repair to apply after comparing stored state with the credential store.
///
/// SQLite and the OS credential store do not share a transaction, so interrupted
/// setup, disconnect or credential loss can leave them disagreeing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    /// Nothing to repair.
    Keep,
    /// Setup wrote credentials but was never acknowledged; complete it.
    FinalizeSetup,
    /// Setup never stored credentials; the unacknowledged record is removed.
    DiscardPendingSetup,
    /// Credentials the account should have are gone; the user must reconnect.
    RequireReconnect,
    /// A disconnected account still has credentials; delete them.
    DeleteStrayCredentials,
    /// The store cannot be read, so the account cannot be used right now. The
    /// stored state is left alone.
    CredentialsUnavailable,
}

/// Decides the repair for one account. Unreadable credentials never change
/// stored state: only a definite answer from the store may do that.
pub fn recover(stored: StoredAuthentication, credentials: CredentialPresence) -> Recovery {
    use CredentialPresence::{Absent, Present, Unavailable};
    use StoredAuthentication::{Authenticated, Disconnected, Pending, ReconnectRequired};

    match (stored, credentials) {
        (Pending, Present) => Recovery::FinalizeSetup,
        (Pending, Absent) => Recovery::DiscardPendingSetup,
        (Pending, Unavailable) => Recovery::Keep,
        (Authenticated, Present) => Recovery::Keep,
        (Authenticated, Absent) => Recovery::RequireReconnect,
        (Authenticated, Unavailable) => Recovery::CredentialsUnavailable,
        // Leftover credentials may predate a later rejection, so do not trust them.
        (ReconnectRequired, _) => Recovery::Keep,
        (Disconnected, Present) => Recovery::DeleteStrayCredentials,
        (Disconnected, Absent | Unavailable) => Recovery::Keep,
    }
}

/// The outcome of asking a provider to revoke credentials during disconnect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteRevocation {
    /// There were no credentials to revoke.
    NotNeeded,
    Revoked,
    /// The provider could not be told. Local credentials are gone, but the grant
    /// may remain active at the provider.
    Failed,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_rejects_empty_and_oversized_parts() {
        assert!(ExternalIdentity::new("", "subject").is_err());
        assert!(ExternalIdentity::new("issuer", "").is_err());
        let oversized = "x".repeat(MAX_IDENTITY_PART_BYTES + 1);
        assert!(ExternalIdentity::new("issuer", oversized).is_err());
        assert!(ExternalIdentity::new("issuer", "subject").is_ok());
    }

    #[test]
    fn identities_match_on_issuer_and_subject_together() -> Result<(), AccountError> {
        let google = ExternalIdentity::new("google", "42")?;
        assert_eq!(google, ExternalIdentity::new("google", "42")?);
        assert_ne!(google, ExternalIdentity::new("google", "43")?);
        assert_ne!(google, ExternalIdentity::new("other", "42")?);
        Ok(())
    }

    #[test]
    fn diagnostics_redact_identity_subject_and_email() -> Result<(), AccountError> {
        let identity = ExternalIdentity::new("google", "secret-subject")?;
        assert!(!format!("{identity:?}").contains("secret-subject"));
        let status = AccountStatus {
            id: AccountId(1),
            email: "person@example.invalid".into(),
            authentication: Authentication::Authenticated,
            connection: Connection::Checking,
            sync_failed: false,
            sync_activity: None,
            last_synced_at: None,
            remote_revocation_pending: false,
        };
        assert!(!format!("{status:?}").contains("person@example.invalid"));
        Ok(())
    }

    #[test]
    fn an_attempt_in_progress_hides_stored_state() {
        for stored in [
            StoredAuthentication::Authenticated,
            StoredAuthentication::ReconnectRequired,
            StoredAuthentication::Disconnected,
        ] {
            assert_eq!(
                Authentication::derive(stored, true, false),
                Authentication::Connecting
            );
        }
    }

    #[test]
    fn unreadable_credentials_only_affect_authenticated_accounts() {
        assert_eq!(
            Authentication::derive(StoredAuthentication::Authenticated, false, true),
            Authentication::CredentialsUnavailable
        );
        assert_eq!(
            Authentication::derive(StoredAuthentication::ReconnectRequired, false, true),
            Authentication::ReconnectRequired
        );
        assert_eq!(
            Authentication::derive(StoredAuthentication::Disconnected, false, true),
            Authentication::Disconnected
        );
    }

    #[test]
    fn recovery_repairs_each_disagreement_between_database_and_credential_store() {
        use CredentialPresence::{Absent, Present, Unavailable};
        use StoredAuthentication::{Authenticated, Disconnected, Pending, ReconnectRequired};

        let cases = [
            (Pending, Present, Recovery::FinalizeSetup),
            (Pending, Absent, Recovery::DiscardPendingSetup),
            (Pending, Unavailable, Recovery::Keep),
            (Authenticated, Present, Recovery::Keep),
            (Authenticated, Absent, Recovery::RequireReconnect),
            (Authenticated, Unavailable, Recovery::CredentialsUnavailable),
            (ReconnectRequired, Present, Recovery::Keep),
            (ReconnectRequired, Absent, Recovery::Keep),
            (ReconnectRequired, Unavailable, Recovery::Keep),
            (Disconnected, Present, Recovery::DeleteStrayCredentials),
            (Disconnected, Absent, Recovery::Keep),
            (Disconnected, Unavailable, Recovery::Keep),
        ];
        for (stored, presence, expected) in cases {
            assert_eq!(
                recover(stored, presence),
                expected,
                "{stored:?} {presence:?}"
            );
        }
    }

    #[test]
    fn an_unreadable_store_never_changes_stored_state() {
        for stored in [
            StoredAuthentication::Pending,
            StoredAuthentication::Authenticated,
            StoredAuthentication::ReconnectRequired,
            StoredAuthentication::Disconnected,
        ] {
            let decision = recover(stored, CredentialPresence::Unavailable);
            assert!(
                matches!(decision, Recovery::Keep | Recovery::CredentialsUnavailable),
                "{stored:?} -> {decision:?}"
            );
        }
    }
}
