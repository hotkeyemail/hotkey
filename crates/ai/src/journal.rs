use std::collections::VecDeque;
use std::sync::Mutex;

use crate::error::AiError;

const CAPACITY: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub task: &'static str,
    pub task_version: u32,
    pub started_at_ms: u64,
    pub duration_ms: u64,
    pub input_chars: usize,
    pub sent_chars: usize,
    pub outcome: Result<String, AiError>,
}

impl Run {
    #[must_use]
    pub fn truncated(&self) -> bool {
        self.sent_chars < self.input_chars
    }
}

#[derive(Default)]
pub(crate) struct Journal(Mutex<VecDeque<Run>>);

impl Journal {
    pub(crate) fn record(&self, run: Run) {
        if let Ok(mut runs) = self.0.lock() {
            if runs.len() == CAPACITY {
                runs.pop_back();
            }
            runs.push_front(run);
        }
    }

    pub(crate) fn recent(&self) -> Vec<Run> {
        self.0
            .lock()
            .map(|runs| runs.iter().cloned().collect())
            .unwrap_or_default()
    }
}
