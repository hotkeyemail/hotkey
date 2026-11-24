use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};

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

#[derive(Default)]
struct Recording {
    threads: Mutex<Vec<ThreadId>>,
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
}

impl Pasteboard for RecordingPasteboard {
    fn write_text(&self, _text: &str) -> Result<u64, ClipboardError> {
        self.note();
        Ok(7)
    }

    fn change_count(&self) -> u64 {
        self.note();
        7
    }

    fn clear(&self) {
        self.note();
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
    assert_eq!(wrapped.change_count(), 7);
    wrapped.clear();

    assert_eq!(recording.threads(), vec![main.id; 3]);
}

#[test]
fn a_call_made_on_the_main_thread_runs_inline_without_waiting_for_itself() {
    let (wrapped, recording, main) = pasteboard();
    let wrapped = Arc::new(wrapped);
    let (done, finished) = channel();
    let from_main = Arc::clone(&wrapped);
    Main(Arc::clone(&main)).run(Box::new(move || {
        from_main.clear();
        done.send(()).expect("done");
    }));

    finished
        .recv_timeout(std::time::Duration::from_secs(5))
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
                    let _ = wrapped.change_count();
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
fn without_a_main_thread_a_write_fails_and_nothing_is_cleared_by_mistake() {
    let (wrapped, recording, main) = pasteboard();
    main.stop();
    thread::sleep(std::time::Duration::from_millis(50));

    assert_eq!(
        wrapped.write_text("482913"),
        Err(ClipboardError::Unavailable)
    );
    assert_eq!(wrapped.change_count(), u64::MAX);
    wrapped.clear();

    assert!(recording.threads().is_empty());
}
