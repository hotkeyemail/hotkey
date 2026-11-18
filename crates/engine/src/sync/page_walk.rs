//! Guarding against a provider that never reaches the end of a listing.
use std::collections::BTreeSet;

use super::SyncFailure;
use crate::provider::ProviderError;

/// Tracks the page tokens one listing has returned. A token seen twice means the
/// provider is looping, so the walk fails instead of running forever.
#[derive(Default)]
pub(super) struct PageWalk {
    seen: BTreeSet<String>,
}

impl PageWalk {
    /// Records the token for the page after the current one.
    ///
    /// # Errors
    /// A repeated token fails the walk as a permanent provider failure.
    pub(super) fn advance(&mut self, next: &str) -> Result<(), SyncFailure> {
        if self.seen.insert(next.to_owned()) {
            Ok(())
        } else {
            Err(ProviderError::Failed.into())
        }
    }
}

/// For listings read one page per pass, where the walk's memory is the persisted
/// token: the page after `current` must differ from `current`.
pub(super) fn reject_stalled_page(
    current: Option<&str>,
    next: Option<&str>,
) -> Result<(), SyncFailure> {
    if next.is_some() && next == current {
        return Err(ProviderError::Failed.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_token_fails_the_walk() {
        let mut walk = PageWalk::default();
        assert!(walk.advance("a").is_ok());
        assert!(walk.advance("b").is_ok());
        assert_eq!(
            walk.advance("a"),
            Err(SyncFailure::Provider(ProviderError::Failed))
        );
    }

    #[test]
    fn a_persisted_page_may_only_move_forward() {
        assert!(reject_stalled_page(None, Some("a")).is_ok());
        assert!(reject_stalled_page(Some("a"), Some("b")).is_ok());
        assert!(reject_stalled_page(Some("a"), None).is_ok());
        assert!(reject_stalled_page(Some("a"), Some("a")).is_err());
    }
}
