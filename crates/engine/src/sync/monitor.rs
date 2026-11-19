//! Watches an account's notification channel and falls back to polling when it
//! fails (docs/email-engine-design.md, "Channel selection and fallback").
//!
//! A channel is demoted when it closes, when opening it fails, or when it stays
//! silent for [`MISSED_INTERVALS`] of the heartbeat it promised, which also catches
//! a channel that fails without saying so. Demotion runs a check at once and
//! restores the normal poll interval; the monitor then asks for a new channel with
//! backoff. While a channel is healthy the worker polls only as a safety net.
//!
//! A channel that heartbeats but never reports a hint cannot be told apart from a
//! quiet mailbox here; the safety poll covers it.
use std::future::Future;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::{Instant, sleep, sleep_until, timeout};

use super::worker::backoff;
use crate::ChannelMode;
use crate::notification::{ChannelSignal, NotificationChannel};
use crate::provider::ProviderError;

/// How many heartbeat intervals may pass without a signal before the channel is
/// considered failed.
pub(super) const MISSED_INTERVALS: u32 = 3;

/// How long opening a channel may take before it counts as a failure.
const OPEN_TIMEOUT: Duration = Duration::from_secs(30);

/// When a channel counts as silent. Pure: the caller supplies the time.
#[derive(Debug, Clone, Copy)]
pub(super) struct Liveness {
    limit: Duration,
    last_heard: Instant,
}

impl Liveness {
    pub(super) fn new(heartbeat_interval: Duration, now: Instant) -> Self {
        Self {
            limit: heartbeat_interval.saturating_mul(MISSED_INTERVALS),
            last_heard: now,
        }
    }

    /// Any signal, hint or heartbeat, shows the channel is alive.
    pub(super) fn heard(&mut self, now: Instant) {
        self.last_heard = now;
    }

    /// When the channel becomes overdue if nothing more is heard.
    pub(super) fn deadline(&self) -> Instant {
        self.last_heard + self.limit
    }

    pub(super) fn is_overdue(&self, now: Instant) -> bool {
        now >= self.deadline()
    }
}

/// Why a channel was given up on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Demoted {
    Closed,
    Silent,
}

/// Watches one channel until it fails. `heard_hint` runs for every hint. Returns
/// why it ended and whether the channel ever proved itself alive.
async fn watch_channel(
    channel: &mut dyn NotificationChannel,
    heard_hint: &(dyn Fn() + Sync),
) -> (Demoted, bool) {
    let mut liveness = Liveness::new(channel.heartbeat_interval(), Instant::now());
    let mut proven = false;
    loop {
        tokio::select! {
            signal = channel.next_signal() => {
                match signal {
                    ChannelSignal::Hint => {
                        liveness.heard(Instant::now());
                        proven = true;
                        heard_hint();
                    }
                    ChannelSignal::Heartbeat => {
                        liveness.heard(Instant::now());
                        proven = true;
                    }
                    ChannelSignal::Closed => return (Demoted::Closed, proven),
                }
            }
            () = sleep_until(liveness.deadline()) => {
                if liveness.is_overdue(Instant::now()) {
                    return (Demoted::Silent, proven);
                }
            }
        }
    }
}

/// Keeps the account on a healthy channel when it can and on polling when it
/// cannot, until dropped or aborted. `open` asks the provider for a channel;
/// `poll_now` asks the worker for an immediate incremental check.
///
/// Returns when the provider has no channels at all.
pub(super) async fn run<Open, Opening>(
    mut open: Open,
    mode: watch::Sender<ChannelMode>,
    poll_now: impl Fn() + Sync,
    max_backoff: Duration,
) where
    Open: FnMut() -> Opening,
    Opening: Future<Output = Result<Option<Box<dyn NotificationChannel>>, ProviderError>>,
{
    let mut failures = 0_u32;
    loop {
        let opened = timeout(OPEN_TIMEOUT, open()).await;
        match opened {
            Ok(Ok(None)) => {
                set_mode(&mode, ChannelMode::Polling);
                return;
            }
            Ok(Ok(Some(mut channel))) => {
                set_mode(&mode, ChannelMode::Notified);
                let (_, proven) = watch_channel(channel.as_mut(), &poll_now).await;
                // A channel that worked before it failed earns a fresh start.
                failures = if proven {
                    1
                } else {
                    failures.saturating_add(1)
                };
            }
            Ok(Err(_)) | Err(_) => failures = failures.saturating_add(1),
        }
        // Demoted: poll right away, then at the normal interval, and try again later.
        set_mode(&mode, ChannelMode::Polling);
        poll_now();
        sleep(backoff(failures, max_backoff)).await;
    }
}

fn set_mode(mode: &watch::Sender<ChannelMode>, next: ChannelMode) {
    mode.send_if_modified(|current| {
        if *current == next {
            return false;
        }
        *current = next;
        true
    });
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;
    use crate::notification::ChannelFuture;

    const HEARTBEAT: Duration = Duration::from_secs(30);

    /// Signals in order, each after a delay, then silence.
    struct Script(VecDeque<(Duration, ChannelSignal)>);

    /// A channel that plays a script and then fails silently: it never reports
    /// anything again and never closes.
    struct Fake(Script);

    impl NotificationChannel for Fake {
        fn heartbeat_interval(&self) -> Duration {
            HEARTBEAT
        }

        fn next_signal(&mut self) -> ChannelFuture<'_, ChannelSignal> {
            let queue = &mut (self.0).0;
            Box::pin(async move {
                match queue.pop_front() {
                    Some((delay, signal)) => {
                        sleep(delay).await;
                        signal
                    }
                    None => std::future::pending().await,
                }
            })
        }
    }

    struct Harness {
        mode: watch::Receiver<ChannelMode>,
        polls: Arc<AtomicU32>,
        opened: Arc<AtomicU32>,
        task: tokio::task::JoinHandle<()>,
    }

    /// Runs the monitor with the channels `scripts` describes, in the order opened;
    /// opening beyond them reports that the provider has none.
    fn start(scripts: Vec<Option<Script>>) -> Harness {
        let scripts = Arc::new(Mutex::new(VecDeque::from(scripts)));
        let (mode_sender, mode) = watch::channel(ChannelMode::Polling);
        let polls = Arc::new(AtomicU32::new(0));
        let opened = Arc::new(AtomicU32::new(0));
        let (counted, opens) = (Arc::clone(&polls), Arc::clone(&opened));
        let task = tokio::spawn(run(
            move || {
                opens.fetch_add(1, Ordering::SeqCst);
                let next = scripts
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .pop_front()
                    .flatten();
                async move {
                    Ok(next.map(|script| Box::new(Fake(script)) as Box<dyn NotificationChannel>))
                }
            },
            mode_sender,
            move || {
                counted.fetch_add(1, Ordering::SeqCst);
            },
            Duration::from_secs(300),
        ));
        Harness {
            mode,
            polls,
            opened,
            task,
        }
    }

    /// Lets the paused clock run for `by`, in steps so spawned tasks get to run.
    async fn pass(by: Duration) {
        let step = Duration::from_secs(1);
        let mut elapsed = Duration::ZERO;
        while elapsed < by {
            tokio::time::advance(step).await;
            tokio::task::yield_now().await;
            elapsed += step;
        }
    }

    #[test]
    fn liveness_is_overdue_after_several_missed_intervals() {
        let start = Instant::now();
        let mut liveness = Liveness::new(HEARTBEAT, start);
        assert!(!liveness.is_overdue(start + HEARTBEAT * 2));
        assert!(liveness.is_overdue(start + HEARTBEAT * MISSED_INTERVALS));
        liveness.heard(start + HEARTBEAT * 2);
        assert!(!liveness.is_overdue(start + HEARTBEAT * MISSED_INTERVALS));
        assert!(liveness.is_overdue(start + HEARTBEAT * (MISSED_INTERVALS + 2)));
    }

    #[tokio::test(start_paused = true)]
    async fn a_channel_that_fails_silently_is_replaced_by_polling() {
        // Alive for a while, then it stops without closing.
        let silent = Script(VecDeque::from([
            (HEARTBEAT, ChannelSignal::Heartbeat),
            (HEARTBEAT, ChannelSignal::Hint),
        ]));
        let harness = start(vec![Some(silent), None]);
        pass(Duration::from_secs(1)).await;
        assert_eq!(*harness.mode.borrow(), ChannelMode::Notified);

        // The hint at 60s reached the worker; the channel then goes quiet.
        pass(Duration::from_secs(65)).await;
        assert_eq!(harness.polls.load(Ordering::SeqCst), 1);
        assert_eq!(*harness.mode.borrow(), ChannelMode::Notified);

        // Three missed intervals after the last signal it is declared failed, the
        // worker is told to poll now, and the mode falls back to polling.
        pass(HEARTBEAT * MISSED_INTERVALS).await;
        assert_eq!(*harness.mode.borrow(), ChannelMode::Polling);
        assert_eq!(harness.polls.load(Ordering::SeqCst), 2);

        // The provider offers no replacement, so polling stays and the monitor ends.
        pass(Duration::from_secs(60)).await;
        assert_eq!(*harness.mode.borrow(), ChannelMode::Polling);
        assert!(harness.task.is_finished());
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_channel_is_replaced_once_the_provider_offers_another() {
        let dead = Script(VecDeque::new());
        let healthy = Script(VecDeque::from([
            (HEARTBEAT, ChannelSignal::Heartbeat),
            (HEARTBEAT, ChannelSignal::Heartbeat),
            (HEARTBEAT, ChannelSignal::Heartbeat),
            (HEARTBEAT, ChannelSignal::Heartbeat),
        ]));
        let harness = start(vec![Some(dead), Some(healthy)]);
        pass(HEARTBEAT * MISSED_INTERVALS + Duration::from_secs(1)).await;
        assert_eq!(*harness.mode.borrow(), ChannelMode::Polling);
        assert_eq!(harness.polls.load(Ordering::SeqCst), 1);
        assert_eq!(harness.opened.load(Ordering::SeqCst), 1);

        // After the retry backoff a new channel opens and is trusted again.
        pass(Duration::from_secs(10)).await;
        assert_eq!(harness.opened.load(Ordering::SeqCst), 2);
        assert_eq!(*harness.mode.borrow(), ChannelMode::Notified);
        harness.task.abort();
    }

    #[tokio::test(start_paused = true)]
    async fn a_closed_channel_is_demoted_at_once() {
        let closing = Script(VecDeque::from([(HEARTBEAT, ChannelSignal::Closed)]));
        let harness = start(vec![Some(closing), None]);
        pass(HEARTBEAT + Duration::from_secs(1)).await;
        assert_eq!(*harness.mode.borrow(), ChannelMode::Polling);
        assert_eq!(harness.polls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_provider_without_channels_just_polls() {
        let harness = start(vec![None]);
        pass(Duration::from_secs(1)).await;
        assert_eq!(*harness.mode.borrow(), ChannelMode::Polling);
        assert_eq!(harness.polls.load(Ordering::SeqCst), 0);
        assert!(harness.task.is_finished());
    }

    #[tokio::test(start_paused = true)]
    async fn a_failing_open_backs_off_instead_of_spinning() {
        let attempts = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&attempts);
        let (mode, _receiver) = watch::channel(ChannelMode::Polling);
        let task = tokio::spawn(run(
            move || {
                counted.fetch_add(1, Ordering::SeqCst);
                async { Err(ProviderError::Temporary) }
            },
            mode,
            || {},
            Duration::from_secs(300),
        ));
        pass(Duration::from_secs(60)).await;
        // Backoff doubles from 5 seconds: far fewer attempts than seconds.
        let attempts = attempts.load(Ordering::SeqCst);
        assert!((3..=6).contains(&attempts), "{attempts} attempts");
        task.abort();
    }
}
