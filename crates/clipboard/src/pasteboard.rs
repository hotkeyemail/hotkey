use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardError {
    Unavailable,
}

impl fmt::Display for ClipboardError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the clipboard is unavailable")
    }
}

impl std::error::Error for ClipboardError {}

pub trait Pasteboard: Send + Sync + 'static {
    fn write_text(&self, text: &str) -> Result<u64, ClipboardError>;
    fn change_count(&self) -> u64;
    fn clear(&self);
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemPasteboard;

#[cfg(target_os = "macos")]
mod macos {
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::NSString;

    use super::{ClipboardError, Pasteboard, SystemPasteboard};

    const PLAIN_TEXT_TYPE: &str = "public.utf8-plain-text";

    fn count(pasteboard: &NSPasteboard) -> u64 {
        u64::try_from(pasteboard.changeCount()).unwrap_or(0)
    }

    impl Pasteboard for SystemPasteboard {
        fn write_text(&self, text: &str) -> Result<u64, ClipboardError> {
            let pasteboard = NSPasteboard::generalPasteboard();
            pasteboard.clearContents();
            let written = pasteboard.setString_forType(
                &NSString::from_str(text),
                &NSString::from_str(PLAIN_TEXT_TYPE),
            );
            if written {
                Ok(count(&pasteboard))
            } else {
                Err(ClipboardError::Unavailable)
            }
        }

        fn change_count(&self) -> u64 {
            count(&NSPasteboard::generalPasteboard())
        }

        fn clear(&self) {
            NSPasteboard::generalPasteboard().clearContents();
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod unsupported {
    use super::{ClipboardError, Pasteboard, SystemPasteboard};

    impl Pasteboard for SystemPasteboard {
        fn write_text(&self, _text: &str) -> Result<u64, ClipboardError> {
            Err(ClipboardError::Unavailable)
        }

        fn change_count(&self) -> u64 {
            0
        }

        fn clear(&self) {}
    }
}
