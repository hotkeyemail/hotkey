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
    pending: Mutex<Option<Pending>>,
}

impl<P: Pasteboard> ClipboardGuard<P> {
    pub fn new(pasteboard: P, delay: Duration) -> Self {
        Self {
            pasteboard: Arc::new(pasteboard),
            delay,
            pending: Mutex::new(None),
        }
    }

    pub async fn copy(&self, text: &str) -> Result<(), ClipboardError> {
        let count = self.pasteboard.write_text(text)?;
        let pasteboard = Arc::clone(&self.pasteboard);
        let delay = self.delay;
        let task = tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            if pasteboard.change_count() == count {
                pasteboard.clear();
            }
        });
        let replaced = self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(Pending { count, task });
        if let Some(previous) = replaced {
            previous.task.abort();
        }
        Ok(())
    }

    pub fn release(&self) {
        let pending = self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(pending) = pending {
            pending.task.abort();
            if self.pasteboard.change_count() == pending.count {
                self.pasteboard.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests;
