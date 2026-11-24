//! Turns a click on an alert into a request for the page to open its target.
use super::content::OpenTarget;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

/// The person clicked an alert. The page navigates to the target. No message content
/// crosses this event: only the identifiers of the conversation to open.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct NotificationOpened {
    pub target: OpenTarget,
}

impl Event for NotificationOpened {
    const NAME: &'static str = "notification-opened";
}

/// The key the target travels under, in the alert's own payload.
pub(super) const TARGET_KEY: &str = "target";

/// Reads the target back from what the OS reported. Anything unreadable opens the Inbox of
/// every account, which is always a safe place to land.
pub(super) fn target_of(
    extra: &std::collections::HashMap<String, serde_json::Value>,
) -> OpenTarget {
    extra
        .get(TARGET_KEY)
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or(OpenTarget::Inbox)
}

/// Brings the main window forward and asks the page to open the target.
pub(super) fn open(app: &AppHandle, target: OpenTarget) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    let _ = NotificationOpened { target }.emit(app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn a_stored_target_is_read_back_and_anything_else_opens_the_inbox() {
        let conversation = OpenTarget::Conversation {
            account_id: 3,
            thread_id: 8,
        };
        let stored = HashMap::from([(
            TARGET_KEY.to_owned(),
            serde_json::to_value(conversation).expect("serializes"),
        )]);
        assert_eq!(target_of(&stored), conversation);
        let account_inbox = OpenTarget::AccountInbox { account_id: 3 };
        let stored_account = HashMap::from([(
            TARGET_KEY.to_owned(),
            serde_json::to_value(account_inbox).expect("serializes"),
        )]);
        assert_eq!(target_of(&stored_account), account_inbox);
        assert_eq!(target_of(&HashMap::new()), OpenTarget::Inbox);
        let garbled = HashMap::from([(TARGET_KEY.to_owned(), serde_json::json!({"kind": 7}))]);
        assert_eq!(target_of(&garbled), OpenTarget::Inbox);
    }
}
