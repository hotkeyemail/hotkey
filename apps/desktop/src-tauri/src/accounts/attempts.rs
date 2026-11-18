//! Active connection attempts: at most one per target, each cancellable.
//!
//! Removing an attempt from the registry is what cancels it. The driver sees its
//! cancellation signal fire and any late result fails the `is_current` check, so a
//! callback that arrives after cancel, timeout or disconnect cannot connect anything.
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use hotkey_engine::AccountId;
use tokio::sync::{oneshot, watch};

use super::{LifecycleError, status::StatusHub};

/// What an attempt connects. Only one attempt for a new, not-yet-identified account
/// can run at a time; repeated starts join it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AttemptTarget {
    Existing(AccountId),
    New,
}

pub type AttemptOutcome = Result<AccountId, LifecycleError>;

struct ActiveAttempt {
    generation: u64,
    // Held so the driver's receiver resolves when this entry is removed.
    _cancel: oneshot::Sender<()>,
    outcome: watch::Sender<Option<AttemptOutcome>>,
}

#[derive(Default)]
struct Registry {
    next_generation: u64,
    active: BTreeMap<AttemptTarget, ActiveAttempt>,
}

pub struct Attempts {
    registry: Mutex<Registry>,
    status: Arc<StatusHub>,
}

/// The role a caller gets when starting an attempt.
pub enum Participation {
    /// No attempt was running: this caller performs it.
    Driver(AttemptGuard),
    /// An attempt is already running: wait for its outcome.
    Follower(watch::Receiver<Option<AttemptOutcome>>),
}

impl Attempts {
    pub fn new(status: Arc<StatusHub>) -> Arc<Self> {
        Arc::new(Self {
            registry: Mutex::new(Registry::default()),
            status,
        })
    }

    pub fn begin(self: &Arc<Self>, target: AttemptTarget) -> Participation {
        let mut registry = self.lock();
        if let Some(active) = registry.active.get(&target) {
            return Participation::Follower(active.outcome.subscribe());
        }
        let generation = registry.next_generation;
        registry.next_generation += 1;
        let (cancel_sender, cancelled) = oneshot::channel();
        let (outcome, _) = watch::channel(None);
        registry.active.insert(
            target,
            ActiveAttempt {
                generation,
                _cancel: cancel_sender,
                outcome,
            },
        );
        self.status.set_attempt_in_progress(target, true);
        Participation::Driver(AttemptGuard {
            attempts: Arc::clone(self),
            target,
            generation,
            cancelled,
        })
    }

    /// Cancels the running attempt, if any. Its driver and followers observe
    /// `Cancelled`.
    pub fn cancel(&self, target: AttemptTarget) {
        // Dropping the entry fires the driver's cancellation and closes followers.
        drop(self.remove(target, None));
    }

    /// Removes the attempt, but only if it is the one identified by `generation`
    /// (or any attempt, when `generation` is `None`).
    fn remove(&self, target: AttemptTarget, generation: Option<u64>) -> Option<ActiveAttempt> {
        let mut registry = self.lock();
        let matches = registry
            .active
            .get(&target)
            .is_some_and(|active| generation.is_none_or(|expected| active.generation == expected));
        if !matches {
            return None;
        }
        let removed = registry.active.remove(&target);
        self.status.set_attempt_in_progress(target, false);
        removed
    }

    fn lock(&self) -> MutexGuard<'_, Registry> {
        // The registry is consistent between statements, so a poisoned lock is safe.
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Held by the caller driving an attempt. Dropping it without finishing (for
/// example when the calling command is itself cancelled) ends the attempt.
pub struct AttemptGuard {
    attempts: Arc<Attempts>,
    target: AttemptTarget,
    generation: u64,
    cancelled: oneshot::Receiver<()>,
}

impl AttemptGuard {
    /// False once the attempt was cancelled, replaced or finished. Check this
    /// before applying any result that arrived from the provider.
    pub fn is_current(&self) -> bool {
        self.attempts
            .lock()
            .active
            .get(&self.target)
            .is_some_and(|active| active.generation == self.generation)
    }

    /// Resolves when the attempt is cancelled.
    pub async fn cancelled(&mut self) {
        // The registry never sends on this channel; it resolves because the sender
        // was dropped, which is the cancellation.
        let _ = (&mut self.cancelled).await;
    }

    /// Publishes the outcome to followers and ends the attempt.
    pub fn finish(self, outcome: AttemptOutcome) {
        if let Some(active) = self.attempts.remove(self.target, Some(self.generation)) {
            active.outcome.send_replace(Some(outcome));
        }
    }
}

impl Drop for AttemptGuard {
    fn drop(&mut self) {
        drop(self.attempts.remove(self.target, Some(self.generation)));
    }
}
