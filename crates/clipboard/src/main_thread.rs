use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use crate::{ClipboardError, Pasteboard};

const HOP_TIMEOUT: Duration = Duration::from_secs(2);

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
}

impl<P: Pasteboard, M: MainThread> MainThreadPasteboard<P, M> {
    pub fn new(inner: P, main: M) -> Self {
        Self {
            inner: Arc::new(inner),
            main,
        }
    }

    fn on_main<R: Send + 'static>(&self, work: impl FnOnce(&P) -> R + Send + 'static) -> Option<R> {
        if self.main.is_current() {
            return Some(work(&self.inner));
        }
        let (sender, receiver) = mpsc::channel();
        let inner = Arc::clone(&self.inner);
        self.main.run(Box::new(move || {
            let _ = sender.send(work(&inner));
        }));
        receiver.recv_timeout(HOP_TIMEOUT).ok()
    }
}

impl<P: Pasteboard, M: MainThread> Pasteboard for MainThreadPasteboard<P, M> {
    fn write_text(&self, text: &str) -> Result<u64, ClipboardError> {
        let text = text.to_owned();
        self.on_main(move |inner| inner.write_text(&text))
            .unwrap_or(Err(ClipboardError::Unavailable))
    }

    fn change_count(&self) -> u64 {
        self.on_main(|inner| inner.change_count())
            .unwrap_or(u64::MAX)
    }

    fn clear(&self) {
        self.on_main(|inner| inner.clear());
    }
}

#[cfg(test)]
mod tests;
