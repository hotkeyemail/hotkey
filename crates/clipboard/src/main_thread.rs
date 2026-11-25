use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use crate::{ClipboardError, Pasteboard};

const HOP_TIMEOUT: Duration = Duration::from_secs(2);
const QUEUED: u8 = 0;
const RUNNING: u8 = 1;
const CANCELLED: u8 = 2;

pub trait MainThread: Send + Sync + 'static {
    fn is_current(&self) -> bool;
    fn run(&self, task: Box<dyn FnOnce() + Send>);
}

#[cfg(target_os = "macos")]
pub fn on_main_thread() -> bool {
    objc2::MainThreadMarker::new().is_some()
}

#[cfg(not(target_os = "macos"))]
pub fn on_main_thread() -> bool {
    true
}

pub struct MainThreadPasteboard<P: Pasteboard, M: MainThread> {
    inner: Arc<P>,
    main: M,
    timeout: Duration,
}

impl<P: Pasteboard, M: MainThread> MainThreadPasteboard<P, M> {
    pub fn new(inner: P, main: M) -> Self {
        Self::with_timeout(inner, main, HOP_TIMEOUT)
    }

    pub fn with_timeout(inner: P, main: M, timeout: Duration) -> Self {
        Self {
            inner: Arc::new(inner),
            main,
            timeout,
        }
    }

    fn on_main<R: Send + 'static>(&self, work: impl FnOnce(&P) -> R + Send + 'static) -> Option<R> {
        if self.main.is_current() {
            return Some(work(&self.inner));
        }
        let state = Arc::new(AtomicU8::new(QUEUED));
        let (sender, receiver) = mpsc::channel();
        let inner = Arc::clone(&self.inner);
        let task_state = Arc::clone(&state);
        self.main.run(Box::new(move || {
            if task_state
                .compare_exchange(QUEUED, RUNNING, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                let _ = sender.send(work(&inner));
            }
        }));
        match receiver.recv_timeout(self.timeout) {
            Ok(result) => Some(result),
            Err(RecvTimeoutError::Timeout) => {
                let cancelled = state
                    .compare_exchange(QUEUED, CANCELLED, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok();
                if cancelled {
                    None
                } else {
                    receiver.recv().ok()
                }
            }
            Err(RecvTimeoutError::Disconnected) => None,
        }
    }
}

impl<P: Pasteboard, M: MainThread> Pasteboard for MainThreadPasteboard<P, M> {
    fn write_text(&self, text: &str) -> Result<u64, ClipboardError> {
        let text = text.to_owned();
        self.on_main(move |inner| inner.write_text(&text))
            .unwrap_or(Err(ClipboardError::Unavailable))
    }

    fn clear_if_unchanged(&self, expected: u64) -> Option<bool> {
        self.on_main(move |inner| inner.clear_if_unchanged(expected))
            .flatten()
    }
}

#[cfg(test)]
mod tests;
