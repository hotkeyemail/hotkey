use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::ClipboardGuard;
use crate::{ClipboardError, Pasteboard};

const DELAY: Duration = Duration::from_secs(60);

#[derive(Default)]
struct State {
    text: String,
    count: u64,
    fail_writes: bool,
}

#[derive(Default, Clone)]
struct FakePasteboard(Arc<Mutex<State>>);

impl FakePasteboard {
    fn text(&self) -> String {
        self.0.lock().expect("fake state").text.clone()
    }

    fn another_app_copies(&self, text: &str) {
        let mut state = self.0.lock().expect("fake state");
        state.text = text.to_owned();
        state.count += 1;
    }

    fn fail_writes(&self) {
        self.0.lock().expect("fake state").fail_writes = true;
    }
}

impl Pasteboard for FakePasteboard {
    fn write_text(&self, text: &str) -> Result<u64, ClipboardError> {
        let mut state = self.0.lock().expect("fake state");
        if state.fail_writes {
            return Err(ClipboardError::Unavailable);
        }
        state.text = text.to_owned();
        state.count += 1;
        Ok(state.count)
    }

    fn change_count(&self) -> u64 {
        self.0.lock().expect("fake state").count
    }

    fn clear(&self) {
        let mut state = self.0.lock().expect("fake state");
        state.text.clear();
        state.count += 1;
    }
}

async fn settle() {
    for _ in 0..3 {
        tokio::task::yield_now().await;
    }
}

async fn pass(time: Duration) {
    settle().await;
    tokio::time::advance(time).await;
    settle().await;
}

fn guard() -> (ClipboardGuard<FakePasteboard>, FakePasteboard) {
    let pasteboard = FakePasteboard::default();
    (ClipboardGuard::new(pasteboard.clone(), DELAY), pasteboard)
}

#[tokio::test(start_paused = true)]
async fn an_untouched_code_is_cleared_after_the_delay() {
    let (guard, pasteboard) = guard();
    guard.copy("482913").await.expect("copy");

    pass(DELAY - Duration::from_secs(1)).await;
    assert_eq!(pasteboard.text(), "482913");

    pass(Duration::from_secs(2)).await;
    assert_eq!(pasteboard.text(), "");
}

#[tokio::test(start_paused = true)]
async fn something_the_person_copied_later_is_never_cleared() {
    let (guard, pasteboard) = guard();
    guard.copy("482913").await.expect("copy");
    pass(Duration::from_secs(10)).await;
    pasteboard.another_app_copies("482913");

    pass(DELAY).await;

    assert_eq!(pasteboard.text(), "482913");
}

#[tokio::test(start_paused = true)]
async fn a_newer_guarded_copy_restarts_the_wait() {
    let (guard, pasteboard) = guard();
    guard.copy("111111").await.expect("copy");
    pass(Duration::from_secs(40)).await;
    guard.copy("222222").await.expect("copy");

    pass(Duration::from_secs(40)).await;
    assert_eq!(pasteboard.text(), "222222");

    pass(Duration::from_secs(25)).await;
    assert_eq!(pasteboard.text(), "");
}

#[tokio::test(start_paused = true)]
async fn releasing_clears_an_untouched_code_at_once_and_stops_waiting() {
    let (guard, pasteboard) = guard();
    guard.copy("482913").await.expect("copy");

    guard.release();
    assert_eq!(pasteboard.text(), "");

    pasteboard.another_app_copies("something else");
    pass(DELAY * 2).await;
    assert_eq!(pasteboard.text(), "something else");
}

#[tokio::test(start_paused = true)]
async fn releasing_leaves_a_later_copy_alone() {
    let (guard, pasteboard) = guard();
    guard.copy("482913").await.expect("copy");
    pasteboard.another_app_copies("kept");

    guard.release();

    assert_eq!(pasteboard.text(), "kept");
}

#[tokio::test(start_paused = true)]
async fn releasing_twice_or_without_a_copy_does_nothing() {
    let (guard, pasteboard) = guard();
    guard.release();
    pasteboard.another_app_copies("kept");

    guard.release();
    guard.copy("482913").await.expect("copy");
    guard.release();
    guard.release();

    assert_eq!(pasteboard.text(), "");
}

#[tokio::test(start_paused = true)]
async fn a_failed_write_reports_it_and_waits_for_nothing() {
    let (guard, pasteboard) = guard();
    pasteboard.fail_writes();

    assert_eq!(guard.copy("482913").await, Err(ClipboardError::Unavailable));

    pasteboard.another_app_copies("kept");
    guard.release();
    pass(DELAY * 2).await;
    assert_eq!(pasteboard.text(), "kept");
}
