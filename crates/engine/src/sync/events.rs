//! What synchronization reports: coverage, activity, events and failures. None of
//! it carries message content or provider diagnostics.
use std::sync::Arc;

use crate::provider::ProviderError;
use crate::{AccountId, Error};

/// Which parts of the account's history are available locally, from least to most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SyncCoverage {
    NotStarted,
    RecentHeaders,
    History,
    Complete,
}

/// The work an account is doing or waiting to do. Contains no provider data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncActivity {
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

/// What the worker reports during and after each pass. Carries no provider diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncEvent {
    Activity(SyncActivity),
    /// A pass completed; older history may still be backfilling.
    Synchronized,
    /// A temporary failure; the worker retries after a delay.
    Retrying,
    /// The provider rejected the credentials. The worker has stopped; the account
    /// must reconnect before synchronization starts again.
    AuthorizationRejected,
    /// A failure retrying will not fix, or local storage failed. The worker has
    /// stopped.
    Failed,
}

/// Receives the worker's events, for example to update the account status.
pub type SyncObserver = Arc<dyn Fn(AccountId, SyncEvent) + Send + Sync>;

/// Why a pass stopped early. Everything stored before the failure stays stored;
/// the next pass continues from there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncFailure {
    Provider(ProviderError),
    Storage,
    /// The requested page size is zero and cannot make progress.
    InvalidSettings,
}

impl std::fmt::Display for SyncFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Provider(error) => error.fmt(f),
            Self::Storage => f.write_str("local mail storage is unavailable"),
            Self::InvalidSettings => f.write_str("invalid synchronization settings"),
        }
    }
}

impl std::error::Error for SyncFailure {}

impl From<ProviderError> for SyncFailure {
    fn from(error: ProviderError) -> Self {
        Self::Provider(error)
    }
}

impl From<crate::store::StoreError> for SyncFailure {
    fn from(_: crate::store::StoreError) -> Self {
        Self::Storage
    }
}

impl From<Error> for SyncFailure {
    fn from(_: Error) -> Self {
        Self::Storage
    }
}

#[cfg(test)]
mod tests {
    use super::SyncCoverage;

    #[test]
    fn coverage_orders_from_the_least_mail_to_the_most() {
        assert!(SyncCoverage::NotStarted < SyncCoverage::RecentHeaders);
        assert!(SyncCoverage::RecentHeaders < SyncCoverage::History);
        assert!(SyncCoverage::History < SyncCoverage::Complete);
    }
}
