use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::task::JoinHandle;

use crate::{ClipboardError, Pasteboard};

struct Pending {
    count: u64,
    task: JoinHandle<()>,
}

pub struct ClipboardGuard<P: Pasteboard> {
    pasteboard: Arc<P>,
    delay: Duration,
    pending: Arc<Mutex<Option<Pending>>>,
}

impl<P: Pasteboard> ClipboardGuard<P> {
    pub fn new(pasteboard: P, delay: Duration) -> Self {
        Self {
            pasteboard: Arc::new(pasteboard),
            delay,
            pending: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn copy(&self, text: &str) -> Result<(), ClipboardError> {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let count = self.pasteboard.write_text(text)?;
        let pasteboard = Arc::clone(&self.pasteboard);
        let state = Arc::clone(&self.pending);
        let delay = self.delay;
        let task = tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            let mut pending = state.lock().unwrap_or_else(PoisonError::into_inner);
            if pending
                .as_ref()
                .is_some_and(|current| current.count == count)
                && pasteboard.change_count() == count
            {
                pasteboard.clear();
                *pending = None;
            }
        });
        if let Some(previous) = pending.replace(Pending { count, task }) {
            previous.task.abort();
        }
        Ok(())
    }

    pub fn release(&self) {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(current) = pending.take() {
            current.task.abort();
            if self.pasteboard.change_count() == current.count {
                self.pasteboard.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests;
