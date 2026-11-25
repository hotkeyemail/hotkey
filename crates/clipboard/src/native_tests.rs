use std::sync::Arc;
use std::time::Duration;

use objc2_app_kit::NSPasteboard;
use objc2_foundation::NSString;

use crate::{ClipboardGuard, SystemPasteboard};

const PLAIN_TEXT_TYPE: &str = "public.utf8-plain-text";
const DELAY: Duration = Duration::from_millis(150);

fn private_pasteboard_name() -> String {
    NSPasteboard::pasteboardWithUniqueName().name().to_string()
}

fn text_of(name: &str) -> Option<String> {
    NSPasteboard::pasteboardWithName(&NSString::from_str(name))
        .stringForType(&NSString::from_str(PLAIN_TEXT_TYPE))
        .map(|text| text.to_string())
}

fn another_app_copies(name: &str, text: &str) {
    let pasteboard = NSPasteboard::pasteboardWithName(&NSString::from_str(name));
    pasteboard.clearContents();
    pasteboard.setString_forType(
        &NSString::from_str(text),
        &NSString::from_str(PLAIN_TEXT_TYPE),
    );
}

#[tokio::test]
async fn a_copied_code_is_cleared_from_the_real_pasteboard_after_the_delay() {
    let name = private_pasteboard_name();
    let guard = ClipboardGuard::new(SystemPasteboard::named(&name), DELAY);

    guard.copy("482913").await.expect("copy");
    assert_eq!(text_of(&name), Some("482913".to_owned()));

    tokio::time::sleep(DELAY * 4).await;
    assert_eq!(text_of(&name), None);
}

#[tokio::test]
async fn something_another_app_copied_is_left_on_the_real_pasteboard() {
    let name = private_pasteboard_name();
    let guard = ClipboardGuard::new(SystemPasteboard::named(&name), DELAY);
    guard.copy("482913").await.expect("copy");

    another_app_copies(&name, "mine");
    tokio::time::sleep(DELAY * 4).await;

    assert_eq!(text_of(&name), Some("mine".to_owned()));
}

#[tokio::test]
async fn releasing_clears_the_real_pasteboard_at_once_when_nothing_else_was_copied() {
    let name = private_pasteboard_name();
    let guard = ClipboardGuard::new(SystemPasteboard::named(&name), Duration::from_secs(60));
    guard.copy("482913").await.expect("copy");

    guard.release();

    assert_eq!(text_of(&name), None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_threads_copying_at_once_leave_the_real_pasteboard_cleared_without_a_crash() {
    let name = private_pasteboard_name();
    let guard = Arc::new(ClipboardGuard::new(SystemPasteboard::named(&name), DELAY));

    let copiers: Vec<_> = (0..8)
        .map(|worker| {
            let guard = Arc::clone(&guard);
            tokio::spawn(async move {
                for round in 0..20 {
                    guard
                        .copy(&format!("{worker}-{round}"))
                        .await
                        .expect("copy");
                }
            })
        })
        .collect();
    for copier in copiers {
        copier.await.expect("copier");
    }
    assert!(text_of(&name).is_some());

    tokio::time::sleep(DELAY * 6).await;
    assert_eq!(text_of(&name), None);
}
