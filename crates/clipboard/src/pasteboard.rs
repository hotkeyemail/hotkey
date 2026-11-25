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
    fn clear_if_unchanged(&self, expected: u64) -> Option<bool>;
}

#[derive(Debug, Default, Clone)]
pub struct SystemPasteboard {
    #[cfg_attr(
        not(target_os = "macos"),
        expect(dead_code, reason = "only the macOS pasteboard backend uses the name")
    )]
    name: Option<String>,
}

impl SystemPasteboard {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2::rc::Retained;
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::NSString;

    use super::{ClipboardError, Pasteboard, SystemPasteboard};

    const PLAIN_TEXT_TYPE: &str = "public.utf8-plain-text";

    pub(super) fn count(pasteboard: &NSPasteboard) -> u64 {
        u64::try_from(pasteboard.changeCount()).unwrap_or(0)
    }

    pub(super) fn take_ownership(
        pasteboard: &NSPasteboard,
        text: &str,
    ) -> Result<u64, ClipboardError> {
        let ownership = pasteboard.clearContents();
        let written = pasteboard.setString_forType(
            &NSString::from_str(text),
            &NSString::from_str(PLAIN_TEXT_TYPE),
        );
        if written {
            Ok(u64::try_from(ownership).unwrap_or(0))
        } else {
            Err(ClipboardError::Unavailable)
        }
    }

    impl SystemPasteboard {
        fn pasteboard(&self) -> Retained<NSPasteboard> {
            match &self.name {
                Some(name) => NSPasteboard::pasteboardWithName(&NSString::from_str(name)),
                None => NSPasteboard::generalPasteboard(),
            }
        }
    }

    impl Pasteboard for SystemPasteboard {
        fn write_text(&self, text: &str) -> Result<u64, ClipboardError> {
            take_ownership(&self.pasteboard(), text)
        }

        fn clear_if_unchanged(&self, expected: u64) -> Option<bool> {
            let pasteboard = self.pasteboard();
            if count(&pasteboard) == expected {
                pasteboard.clearContents();
                Some(true)
            } else {
                Some(false)
            }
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

        fn clear_if_unchanged(&self, _expected: u64) -> Option<bool> {
            None
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod macos_tests {
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::NSString;

    use super::macos::{count, take_ownership};

    const PLAIN_TEXT_TYPE: &str = "public.utf8-plain-text";

    #[test]
    fn writing_after_taking_ownership_does_not_change_the_ownership_count() {
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();

        let token = take_ownership(&pasteboard, "482913").expect("write");

        assert_eq!(count(&pasteboard), token);
        let stored = pasteboard.stringForType(&NSString::from_str(PLAIN_TEXT_TYPE));
        assert_eq!(
            stored.map(|text| text.to_string()),
            Some("482913".to_owned())
        );
    }

    #[test]
    fn another_owner_changes_the_count_so_the_token_no_longer_matches() {
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        let token = take_ownership(&pasteboard, "482913").expect("write");

        pasteboard.clearContents();

        assert_ne!(count(&pasteboard), token);
    }

    #[test]
    fn each_write_has_its_own_token() {
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();

        let first = take_ownership(&pasteboard, "111111").expect("write");
        let second = take_ownership(&pasteboard, "222222").expect("write");

        assert_ne!(first, second);
        assert_eq!(count(&pasteboard), second);
    }
}
