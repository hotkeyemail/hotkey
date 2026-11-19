//! One provider, seen through the three lanes of its request budget.
use std::sync::Arc;

use crate::budget::Lane;
use crate::provider::MailProvider;

/// The provider's handles for each kind of work (see [`crate::budget`]).
///
/// A provider that does not distinguish lanes answers every handle with itself, so
/// the engine never has to ask whether lanes are supported.
pub(super) struct Lanes {
    /// Work the person is waiting for: pushing changes, sending, drafts, bodies they
    /// opened.
    pub(super) foreground: Arc<dyn MailProvider>,
    /// Keeping up with the provider: changes, counts, the first screen.
    pub(super) incremental: Arc<dyn MailProvider>,
    /// Downloading history.
    pub(super) backfill: Arc<dyn MailProvider>,
}

impl Lanes {
    pub(super) fn new(provider: &Arc<dyn MailProvider>) -> Self {
        let lane = |lane| {
            provider
                .with_lane(lane)
                .unwrap_or_else(|| Arc::clone(provider))
        };
        Self {
            foreground: lane(Lane::Foreground),
            incremental: lane(Lane::Incremental),
            backfill: lane(Lane::Backfill),
        }
    }
}
