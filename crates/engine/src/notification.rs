//! The contract of a change-notification channel (docs/email-engine-design.md,
//! "Change notifications"). A channel carries hints only: "something changed". A
//! hint makes the worker run an incremental check; its content is never trusted
//! as mail state. Providers may drop or delay hints, so polling always remains.
//!
//! The engine, not the adapter, watches a channel's health: [`crate::sync`] demotes
//! it to polling when it closes or goes quiet for longer than it promised, and asks
//! the provider for a new one with backoff.
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// What a channel reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelSignal {
    /// Something changed on the provider. Carries no mail data.
    Hint,
    /// The channel is alive and has nothing to say.
    Heartbeat,
    /// The channel ended: the stream disconnected or the watch could not be kept.
    Closed,
}

/// The future a channel returns, boxed so channels can be trait objects.
pub type ChannelFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A live notification stream for one account.
pub trait NotificationChannel: Send {
    /// The longest this channel promises to stay silent while it works: a heartbeat
    /// or a hint arrives at least this often. The engine treats several missed
    /// intervals as a failure, including a channel that fails without saying so.
    fn heartbeat_interval(&self) -> Duration;

    /// Waits for the next signal. Must be cancel-safe: dropping the future loses no
    /// signal.
    fn next_signal(&mut self) -> ChannelFuture<'_, ChannelSignal>;
}

/// How an account learns about new mail right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelMode {
    /// A healthy channel delivers hints; polling only backs it up, slowly.
    Notified,
    /// No channel, or it failed: the worker polls at the normal interval.
    Polling,
}
