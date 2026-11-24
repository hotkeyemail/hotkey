use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};
use std::time::Duration;

use super::{MainThread, MainThreadPasteboard};
use crate::{ClipboardError, Pasteboard};

type Task = Box<dyn FnOnce() + Send>;

struct LoopThread {
    id: ThreadId,
    tasks: Mutex<Option<Sender<Task>>>,
}

impl LoopThread {
    fn start() -> Arc<Self> {
        let (sender, receiver) = channel::<Task>();
        let (identity, learned) = channel();
        thread::spawn(move || {
            identity.send(thread::current().id()).expect("identity");
            while let Ok(task) = receiver.recv() {
                task();
            }
        });
        Arc::new(Self {
            id: learned.recv().expect("thread id"),
            tasks: Mutex::new(Some(sender)),
        })
    }

    fn stop(&self) {
        self.tasks.lock().expect("tasks").take();
    }
}

struct Main(Arc<LoopThread>);

impl MainThread for Main {
    fn is_current(&self) -> bool {
        thread::current().id() == self.0.id
    }

    fn run(&self, task: Task) {
        if let Some(sender) = self.0.tasks.lock().expect("tasks").as_ref() {
            let _ = sender.send(task);
        }
    }
}

struct AfterWriteEntry {
    main: Main,
    recording: RecordingPasteboard,
}

impl MainThread for AfterWriteEntry {
    fn is_current(&self) -> bool {
        false
    }

    fn run(&self, task: Task) {
        self.main.run(task);
        while !self.recording.write_has_entered() {
            thread::sleep(Duration::from_millis(1));
        }
    }
}

#[derive(Default, Clone)]
struct Stalled(Arc<Mutex<Vec<Task>>>);

impl Stalled {
    fn resume(&self) {
        let tasks: Vec<Task> = self.0.lock().expect("tasks").drain(..).collect();
        for task in tasks {
            task();
        }
    }
}

impl MainThread for Stalled {
    fn is_current(&self) -> bool {
        false
    }

    fn run(&self, task: Task) {
        self.0.lock().expect("tasks").push(task);
    }
}

#[derive(Default)]
struct Recording {
    threads: Mutex<Vec<ThreadId>>,
    write_takes: Mutex<Duration>,
    write_entered: AtomicBool,
}

#[derive(Clone, Default)]
struct RecordingPasteboard(Arc<Recording>);

impl RecordingPasteboard {
    fn threads(&self) -> Vec<ThreadId> {
        self.0.threads.lock().expect("threads").clone()
    }

    fn note(&self) {
        self.0
            .threads
            .lock()
            .expect("threads")
            .push(thread::current().id());
    }

    fn write_has_entered(&self) -> bool {
        self.0.write_entered.load(Ordering::SeqCst)
    }

    fn writes_take(&self, time: Duration) {
        *self.0.write_takes.lock().expect("takes") = time;
    }
}

impl Pasteboard for RecordingPasteboard {
    fn write_text(&self, _text: &str) -> Result<u64, ClipboardError> {
        self.0.write_entered.store(true, Ordering::SeqCst);
        self.note();
        thread::sleep(*self.0.write_takes.lock().expect("takes"));
        Ok(7)
    }

    fn clear_if_unchanged(&self, expected: u64) -> Option<bool> {
        self.note();
        Some(expected == 7)
    }
}

fn pasteboard() -> (
    MainThreadPasteboard<RecordingPasteboard, Main>,
    RecordingPasteboard,
    Arc<LoopThread>,
) {
    let recording = RecordingPasteboard::default();
    let loop_thread = LoopThread::start();
    let wrapped = MainThreadPasteboard::new(recording.clone(), Main(Arc::clone(&loop_thread)));
    (wrapped, recording, loop_thread)
}

#[test]
fn every_call_from_another_thread_runs_on_the_main_thread() {
    let (wrapped, recording, main) = pasteboard();

    assert_eq!(wrapped.write_text("482913"), Ok(7));
    assert_eq!(wrapped.clear_if_unchanged(7), Some(true));
    assert_eq!(wrapped.clear_if_unchanged(8), Some(false));

    assert_eq!(recording.threads(), vec![main.id; 3]);
}

#[test]
fn a_call_made_on_the_main_thread_runs_inline_without_waiting_for_itself() {
    let (wrapped, recording, main) = pasteboard();
    let wrapped = Arc::new(wrapped);
    let (done, finished) = channel();
    let from_main = Arc::clone(&wrapped);
    Main(Arc::clone(&main)).run(Box::new(move || {
        let _ = from_main.clear_if_unchanged(7);
        done.send(()).expect("done");
    }));

    finished
        .recv_timeout(Duration::from_secs(5))
        .expect("a call on the main thread must not deadlock");

    assert_eq!(recording.threads(), vec![main.id]);
}

#[test]
fn calls_made_at_the_same_time_all_reach_the_main_thread() {
    let (wrapped, recording, main) = pasteboard();
    let wrapped = Arc::new(wrapped);

    let callers: Vec<_> = (0..8)
        .map(|_| {
            let wrapped = Arc::clone(&wrapped);
            thread::spawn(move || {
                for _ in 0..25 {
                    let _ = wrapped.clear_if_unchanged(7);
                }
            })
        })
        .collect();
    for caller in callers {
        caller.join().expect("caller");
    }

    let threads = recording.threads();
    assert_eq!(threads.len(), 200);
    assert!(threads.iter().all(|id| *id == main.id));
}

#[test]
fn without_a_main_thread_a_write_fails_and_a_clear_reports_unavailable() {
    let (wrapped, recording, main) = pasteboard();
    main.stop();
    thread::sleep(Duration::from_millis(50));

    assert_eq!(
        wrapped.write_text("482913"),
        Err(ClipboardError::Unavailable)
    );
    assert_eq!(wrapped.clear_if_unchanged(7), None);

    assert!(recording.threads().is_empty());
}

#[test]
fn a_write_that_timed_out_never_runs_when_the_main_thread_resumes() {
    let recording = RecordingPasteboard::default();
    let stalled = Stalled::default();
    let wrapped = MainThreadPasteboard::with_timeout(
        recording.clone(),
        stalled.clone(),
        Duration::from_millis(50),
    );

    assert_eq!(
        wrapped.write_text("482913"),
        Err(ClipboardError::Unavailable)
    );
    stalled.resume();

    assert!(recording.threads().is_empty());
}

#[test]
fn a_clear_that_timed_out_never_runs_when_the_main_thread_resumes() {
    let recording = RecordingPasteboard::default();
    let stalled = Stalled::default();
    let wrapped = MainThreadPasteboard::with_timeout(
        recording.clone(),
        stalled.clone(),
        Duration::from_millis(50),
    );

    assert_eq!(wrapped.clear_if_unchanged(7), None);
    stalled.resume();

    assert!(recording.threads().is_empty());
}

#[test]
fn a_task_already_running_at_the_timeout_is_waited_for_so_its_result_is_not_lost() {
    let recording = RecordingPasteboard::default();
    recording.writes_take(Duration::from_millis(200));
    let loop_thread = LoopThread::start();
    let wrapped = MainThreadPasteboard::with_timeout(
        recording.clone(),
        AfterWriteEntry {
            main: Main(Arc::clone(&loop_thread)),
            recording: recording.clone(),
        },
        Duration::from_millis(50),
    );

    assert_eq!(wrapped.write_text("482913"), Ok(7));

    assert_eq!(recording.threads(), vec![loop_thread.id]);
}
