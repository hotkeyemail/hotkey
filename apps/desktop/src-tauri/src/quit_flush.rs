//! Lets the page save an unsaved draft before the window closes or the app quits.
//!
//! The composer's text lives in the page until `save_draft` acknowledges it, so Rust
//! cannot save it on its own. When a close or quit is requested and the page says it is
//! listening, Rust holds the request, tells the page ([`QuitRequested`]), and exits once
//! the page reports with `finish_quit`. The page failing to answer cannot trap the
//! person: the request is abandoned after [`PAGE_PATIENCE`] and the app exits anyway.
use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

use tauri::{AppHandle, State};
use tauri_specta::Event;

/// How long the page gets to save before the app exits regardless.
const PAGE_PATIENCE: Duration = Duration::from_secs(3);

/// The window is closing or the app is quitting. The page saves what it holds and then
/// calls `finish_quit`. It carries no message content.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct QuitRequested;

impl Event for QuitRequested {
    const NAME: &'static str = "quit-requested";
}

/// Identifies one wait, so the timeout of an abandoned wait cannot cut a later one short.
type Attempt = u64;

/// Whether the page is listening, and which request (if any) is waiting for it.
#[derive(Debug, Default)]
pub struct QuitFlush {
    page_listening: AtomicBool,
    attempts_started: AtomicU64,
    /// The attempt waiting for the page; `0` when none is.
    waiting_attempt: AtomicU64,
}

impl QuitFlush {
    fn set_page_listening(&self, listening: bool) {
        self.page_listening.store(listening, Ordering::Release);
    }

    /// Starts waiting for the page, unless it is not listening or a wait is already
    /// running. A second close or quit while waiting goes through at once, so repeating
    /// the gesture always works.
    fn begin_wait(&self) -> Option<Attempt> {
        if !self.page_listening.load(Ordering::Acquire) {
            return None;
        }
        let attempt = self.attempts_started.fetch_add(1, Ordering::AcqRel) + 1;
        self.waiting_attempt
            .compare_exchange(0, attempt, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| attempt)
    }

    fn is_waiting(&self, attempt: Attempt) -> bool {
        self.waiting_attempt.load(Ordering::Acquire) == attempt
    }

    /// The page could not save, so the request is dropped and the app stays open.
    fn cancel(&self) {
        self.waiting_attempt.store(0, Ordering::Release);
    }
}

/// Called for a close or quit request. Returns `true` when the request must be held
/// back (the caller prevents it) because the page was asked to save first.
pub fn hold_for_page(app: &AppHandle, state: &QuitFlush) -> bool {
    let Some(attempt) = state.begin_wait() else {
        return false;
    };
    if QuitRequested.emit(app).is_err() {
        // Nothing could tell the page, so waiting for it would only delay the exit.
        state.cancel();
        return false;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PAGE_PATIENCE).await;
        let still_waiting = {
            use tauri::Manager;
            app.try_state::<QuitFlush>()
                .is_some_and(|state| state.is_waiting(attempt))
        };
        if still_waiting {
            app.exit(0);
        }
    });
    true
}

/// The page says whether it is listening for [`QuitRequested`]. Without a listener
/// (during first-run setup, say) closing never waits.
#[tauri::command]
#[specta::specta]
pub fn set_quit_flush_ready(ready: bool, state: State<'_, QuitFlush>) {
    state.set_page_listening(ready);
}

/// The page finished saving. With `saved` the app exits; without it the text could not
/// be stored, so the app stays open and the composer shows why.
#[tauri::command]
#[specta::specta]
pub fn finish_quit(saved: bool, app: AppHandle, state: State<'_, QuitFlush>) {
    if saved {
        app.exit(0);
    } else {
        state.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_waits_without_a_listening_page() {
        let state = QuitFlush::default();
        assert_eq!(state.begin_wait(), None);
    }

    #[test]
    fn only_the_first_request_waits() {
        let state = QuitFlush::default();
        state.set_page_listening(true);
        let first = state.begin_wait().expect("the first request waits");
        assert!(state.is_waiting(first));
        assert_eq!(
            state.begin_wait(),
            None,
            "repeating the gesture must go through"
        );
        assert!(
            state.is_waiting(first),
            "a repeated request leaves the wait alone"
        );
    }

    #[test]
    fn a_page_that_could_not_save_keeps_the_app_open_for_the_next_attempt() {
        let state = QuitFlush::default();
        state.set_page_listening(true);
        let abandoned = state.begin_wait().expect("the first request waits");
        state.cancel();
        assert!(
            !state.is_waiting(abandoned),
            "the timeout must not exit the app"
        );
        let next = state.begin_wait().expect("the next attempt asks again");
        assert!(
            !state.is_waiting(abandoned),
            "the old timeout must not cut the new wait short"
        );
        assert!(state.is_waiting(next));
    }
}
