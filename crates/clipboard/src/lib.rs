mod guard;
mod pasteboard;

pub use guard::ClipboardGuard;
pub use pasteboard::{ClipboardError, Pasteboard, SystemPasteboard};
