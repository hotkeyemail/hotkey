mod guard;
mod main_thread;
mod pasteboard;

pub use guard::ClipboardGuard;
pub use main_thread::{MainThread, MainThreadPasteboard, on_main_thread};
pub use pasteboard::{ClipboardError, Pasteboard, SystemPasteboard};

#[cfg(all(test, target_os = "macos"))]
mod native_tests;
