use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::task::JoinHandle;

use crate::{ClipboardError, Pasteboard};

const CLEAR_ATTEMPTS: u32 = 5;
const CLEAR_RETRY: Duration = Duration::from_secs(2);

struct Pending {
    count: u64,
    task: JoinHandle<()>,
}

fn is_current(state: &Mutex<Option<Pending>>, count: u64) -> bool {
    state
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|current| current.count == count)
}

fn forget(state: &Mutex<Option<Pending>>, count: u64) {
    let mut pending = state.lock().unwrap_or_else(PoisonError::into_inner);
    if pending
        .as_ref()
        .is_some_and(|current| current.count == count)
    {
        *pending = None;
    }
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
            for _ in 0..CLEAR_ATTEMPTS {
                if !is_current(&state, count) {
                    return;
                }
                if pasteboard.clear_if_unchanged(count).is_some() {
                    forget(&state, count);
                    return;
                }
                tokio::time::sleep(CLEAR_RETRY).await;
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
            let _ = self.pasteboard.clear_if_unchanged(current.count);
        }
    }
}

#[cfg(test)]
mod tests;
