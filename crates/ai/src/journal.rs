use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::error::AiError;

const CAPACITY: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunDetail {
    pub instructions: String,
    pub schema: String,
    pub input: String,
    pub response: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub sequence: u32,
    pub task: &'static str,
    pub task_version: u32,
    pub started_at_ms: u64,
    pub duration_ms: u64,
    pub input_chars: usize,
    pub sent_chars: usize,
    pub outcome: Result<String, AiError>,
    pub detail: Option<RunDetail>,
}

impl Run {
    #[must_use]
    pub fn truncated(&self) -> bool {
        self.sent_chars < self.input_chars
    }
}

#[derive(Default)]
pub(crate) struct Journal {
    runs: Mutex<VecDeque<Run>>,
    next_sequence: AtomicU32,
}

impl Journal {
    pub(crate) fn record(&self, mut run: Run) {
        run.sequence = self.next_sequence.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut runs) = self.runs.lock() {
            if runs.len() == CAPACITY {
                runs.pop_back();
            }
            runs.push_front(run);
        }
    }

    pub(crate) fn recent(&self) -> Vec<Run> {
        self.runs
            .lock()
            .map(|runs| runs.iter().cloned().collect())
            .unwrap_or_default()
    }
}
