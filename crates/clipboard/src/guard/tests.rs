use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{CLEAR_ATTEMPTS, CLEAR_RETRY, ClipboardGuard};
use crate::{ClipboardError, Pasteboard};

const DELAY: Duration = Duration::from_secs(60);

#[derive(Default)]
struct State {
    text: String,
    count: u64,
    fail_writes: bool,
}

#[derive(Default, Clone)]
struct FakePasteboard(Arc<Mutex<State>>, Arc<Hold>);

#[derive(Default)]
struct Hold {
    first_write: AtomicBool,
    released: AtomicBool,
    next_count_read: AtomicBool,
    inside_count_read: AtomicBool,
    count_read_released: AtomicBool,
    unavailable_clears: AtomicU32,
}

impl FakePasteboard {
    fn text(&self) -> String {
        self.0.lock().expect("fake state").text.clone()
    }

    fn another_app_copies(&self, text: &str) {
        let mut state = self.0.lock().expect("fake state");
        state.text = text.to_owned();
        state.count += 1;
    }

    fn hold_first_write(&self) {
        self.1.first_write.store(true, Ordering::SeqCst);
    }

    fn release_held_write(&self) {
        self.1.released.store(true, Ordering::SeqCst);
    }

    fn hold_next_count_read(&self) {
        self.1.next_count_read.store(true, Ordering::SeqCst);
    }

    fn inside_count_read(&self) -> bool {
        self.1.inside_count_read.load(Ordering::SeqCst)
    }

    fn release_count_read(&self) {
        self.1.count_read_released.store(true, Ordering::SeqCst);
    }

    fn count(&self) -> u64 {
        self.0.lock().expect("fake state").count
    }

    fn unavailable_for(&self, attempts: u32) {
        self.1.unavailable_clears.store(attempts, Ordering::SeqCst);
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
        let count = state.count;
        drop(state);
        if self.1.first_write.swap(false, Ordering::SeqCst) {
            while !self.1.released.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        Ok(count)
    }

    fn clear_if_unchanged(&self, expected: u64) -> Option<bool> {
        if self
            .1
            .unavailable_clears
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .is_ok()
        {
            return None;
        }
        if self.1.next_count_read.swap(false, Ordering::SeqCst) {
            self.1.inside_count_read.store(true, Ordering::SeqCst);
            while !self.1.count_read_released.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        let mut state = self.0.lock().expect("fake state");
        if state.count == expected {
            state.text.clear();
            state.count += 1;
            Some(true)
        } else {
            Some(false)
        }
    }
}

struct ReleaseGates(FakePasteboard);

impl Drop for ReleaseGates {
    fn drop(&mut self) {
        self.0.release_held_write();
        self.0.release_count_read();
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

fn until(condition: impl Fn() -> bool) {
    wait_up_to(3000, condition);
}

fn wait_up_to(milliseconds: u32, condition: impl Fn() -> bool) {
    for _ in 0..milliseconds {
        if condition() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_that_finishes_late_cannot_cancel_the_clear_of_a_newer_one() {
    let pasteboard = FakePasteboard::default();
    pasteboard.hold_first_write();
    let _gates = ReleaseGates(pasteboard.clone());
    let guard = Arc::new(ClipboardGuard::new(
        pasteboard.clone(),
        Duration::from_millis(60),
    ));
    let first = {
        let guard = Arc::clone(&guard);
        tokio::spawn(async move { guard.copy("first").await.expect("copy") })
    };
    until(|| pasteboard.count() == 1);
    let second = {
        let guard = Arc::clone(&guard);
        tokio::spawn(async move { guard.copy("second").await.expect("copy") })
    };
    wait_up_to(100, || pasteboard.count() == 2);
    pasteboard.release_held_write();
    first.await.expect("task");
    second.await.expect("task");

    tokio::time::sleep(Duration::from_millis(400)).await;

    assert_eq!(pasteboard.text(), "");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_made_while_a_clear_is_queued_is_never_erased() {
    let pasteboard = FakePasteboard::default();
    let guard = Arc::new(ClipboardGuard::new(
        pasteboard.clone(),
        Duration::from_millis(300),
    ));
    guard.copy("first").await.expect("copy");
    pasteboard.hold_next_count_read();
    let _gates = ReleaseGates(pasteboard.clone());
    until(|| pasteboard.inside_count_read());
    let second = {
        let guard = Arc::clone(&guard);
        tokio::spawn(async move { guard.copy("second").await.expect("copy") })
    };
    std::thread::sleep(Duration::from_millis(40));
    pasteboard.release_count_read();
    second.await.expect("task");
    std::thread::sleep(Duration::from_millis(60));

    assert_eq!(pasteboard.text(), "second");
}

#[tokio::test(start_paused = true)]
async fn a_clipboard_that_is_briefly_unavailable_is_retried_until_the_code_is_cleared() {
    let (guard, pasteboard) = guard();
    pasteboard.unavailable_for(2);
    guard.copy("482913").await.expect("copy");

    pass(DELAY).await;
    assert_eq!(pasteboard.text(), "482913");
    pass(CLEAR_RETRY).await;
    assert_eq!(pasteboard.text(), "482913");
    pass(CLEAR_RETRY).await;

    assert_eq!(pasteboard.text(), "");
}

#[tokio::test(start_paused = true)]
async fn a_clipboard_that_stays_unavailable_is_given_up_on_after_the_attempts() {
    let (guard, pasteboard) = guard();
    pasteboard.unavailable_for(1000);
    guard.copy("482913").await.expect("copy");

    pass(DELAY).await;
    for _ in 0..CLEAR_ATTEMPTS {
        pass(CLEAR_RETRY).await;
    }
    pass(CLEAR_RETRY * 10).await;

    assert_eq!(pasteboard.text(), "482913");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quitting_does_not_wait_for_a_clear_that_is_in_flight() {
    let pasteboard = FakePasteboard::default();
    let guard = Arc::new(ClipboardGuard::new(
        pasteboard.clone(),
        Duration::from_millis(100),
    ));
    guard.copy("482913").await.expect("copy");
    pasteboard.hold_next_count_read();
    let _gates = ReleaseGates(pasteboard.clone());
    until(|| pasteboard.inside_count_read());

    let (done, finished) = std::sync::mpsc::channel();
    let quitting = Arc::clone(&guard);
    std::thread::spawn(move || {
        quitting.release();
        let _ = done.send(());
    });

    finished
        .recv_timeout(Duration::from_secs(2))
        .expect("release must not wait for the clear in flight");
    assert_eq!(pasteboard.text(), "");
    pasteboard.release_count_read();
}
