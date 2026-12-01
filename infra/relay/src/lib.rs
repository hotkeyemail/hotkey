//! In-memory routing for the optional Gmail notification relay.
//!
//! Transport and identity verification must authenticate a mailbox before
//! registering a session. Mailbox values must never be logged.

use serde::Deserialize;
use std::collections::HashMap;
use tokio::sync::mpsc::{Sender, error::TrySendError};

const MAX_NOTIFICATION_BYTES: usize = 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GmailNotification {
    email_address: String,
}

/// A mailbox obtained from a verified identity or a trusted notification.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct Mailbox(String);

impl Mailbox {
    /// Normalizes an ASCII mailbox address for matching, without interpreting aliases.
    pub fn parse(value: &str) -> Option<Self> {
        if value.is_empty()
            || value.len() > 320
            || !value.is_ascii()
            || value
                .bytes()
                .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
        {
            return None;
        }
        let (local, domain) = value.split_once('@')?;
        if local.is_empty() || domain.is_empty() || domain.contains('@') {
            return None;
        }
        Some(Self(value.to_ascii_lowercase()))
    }

    /// Reads the mailbox from the decoded data of a Gmail Pub/Sub message,
    /// discarding every other field. The caller must trust the subscription.
    /// Returns `None` for oversized or malformed data.
    pub fn from_gmail_notification(data: &[u8]) -> Option<Self> {
        if data.len() > MAX_NOTIFICATION_BYTES {
            return None;
        }
        let notification: GmailNotification = serde_json::from_slice(data).ok()?;
        Self::parse(&notification.email_address)
    }
}

/// Opaque identifier assigned to an active connection by its owner.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub struct SessionId(pub u64);

/// A generic notification; it does not contain message data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Changed;

/// In-memory routing for authenticated sessions. Callers own socket lifetimes.
#[derive(Default)]
pub struct Sessions {
    mailboxes: HashMap<Mailbox, HashMap<SessionId, Sender<Changed>>>,
}

impl Sessions {
    /// Registers a session. Returns false if its identifier already exists for this mailbox.
    pub fn register(&mut self, mailbox: Mailbox, id: SessionId, sender: Sender<Changed>) -> bool {
        use std::collections::hash_map::Entry;
        match self.mailboxes.entry(mailbox).or_default().entry(id) {
            Entry::Vacant(entry) => {
                entry.insert(sender);
                true
            }
            Entry::Occupied(_) => false,
        }
    }

    /// Removes the session, including its mailbox entry when it was the last one.
    pub fn remove(&mut self, mailbox: &Mailbox, id: SessionId) {
        if let Some(sessions) = self.mailboxes.get_mut(mailbox) {
            sessions.remove(&id);
            if sessions.is_empty() {
                self.mailboxes.remove(mailbox);
            }
        }
    }

    /// Offers a hint to each session without blocking. Full queues coalesce hints;
    /// disconnected receivers are removed. The caller must separately detect stalled sockets.
    pub fn notify(&mut self, mailbox: &Mailbox) {
        if let Some(sessions) = self.mailboxes.get_mut(mailbox) {
            sessions.retain(|_, sender| match sender.try_send(Changed) {
                Ok(()) | Err(TrySendError::Full(_)) => true,
                Err(TrySendError::Closed(_)) => false,
            });
            if sessions.is_empty() {
                self.mailboxes.remove(mailbox);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Changed, MAX_NOTIFICATION_BYTES, Mailbox, SessionId, Sessions};
    use tokio::sync::mpsc::{channel, error::TryRecvError};

    #[test]
    fn routes_to_matching_sessions_and_coalesces_bursts() {
        let mailbox = Mailbox::parse("Alice@example.test").expect("synthetic mailbox is valid");
        let same = Mailbox::parse("alice@EXAMPLE.test").expect("synthetic mailbox is valid");
        let other = Mailbox::parse("bob@example.test").expect("synthetic mailbox is valid");
        let (first, mut first_rx) = channel(1);
        let (second, mut second_rx) = channel(1);
        let (unrelated, mut unrelated_rx) = channel(1);
        let mut sessions = Sessions::default();
        assert!(sessions.register(mailbox.clone(), SessionId(1), first));
        assert!(sessions.register(mailbox.clone(), SessionId(2), second));
        assert!(sessions.register(other, SessionId(3), unrelated));
        sessions.notify(&same);
        sessions.notify(&same);
        assert_eq!(first_rx.try_recv(), Ok(Changed));
        assert_eq!(first_rx.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(second_rx.try_recv(), Ok(Changed));
        assert_eq!(unrelated_rx.try_recv(), Err(TryRecvError::Empty));
        sessions.remove(&mailbox, SessionId(1));
        sessions.notify(&mailbox);
        assert_eq!(first_rx.try_recv(), Err(TryRecvError::Disconnected));
        assert_eq!(second_rx.try_recv(), Ok(Changed));
    }

    #[test]
    fn reads_only_the_mailbox_from_gmail_notifications() {
        let expected = Mailbox::parse("alice@example.test").expect("synthetic mailbox is valid");
        for data in [
            r#"{"emailAddress":"Alice@example.test","historyId":1234}"#,
            r#"{"emailAddress":"alice@example.test","historyId":"1234"}"#,
        ] {
            assert!(Mailbox::from_gmail_notification(data.as_bytes()) == Some(expected.clone()));
        }
    }

    #[test]
    fn rejects_malformed_and_oversized_gmail_notifications() {
        let oversized = format!(
            r#"{{"emailAddress":"alice@example.test","padding":"{}"}}"#,
            "a".repeat(MAX_NOTIFICATION_BYTES)
        );
        for data in [
            "",
            "not json",
            "{}",
            r#"{"emailAddress":7}"#,
            r#"{"emailAddress":"not-an-address"}"#,
            &oversized,
        ] {
            assert!(Mailbox::from_gmail_notification(data.as_bytes()).is_none());
        }
    }

    #[test]
    fn rejects_invalid_mailboxes_and_duplicate_session_ids() {
        for value in [
            "",
            "a@",
            "@example.test",
            "a@b@c",
            "a b@example.test",
            "é@example.test",
        ] {
            assert!(Mailbox::parse(value).is_none());
        }
        let mailbox = Mailbox::parse("a@example.test").expect("synthetic mailbox is valid");
        let (sender, mut receiver) = channel(1);
        let (duplicate, _) = channel(1);
        let mut sessions = Sessions::default();
        assert!(sessions.register(mailbox.clone(), SessionId(1), sender));
        assert!(!sessions.register(mailbox.clone(), SessionId(1), duplicate));
        sessions.notify(&mailbox);
        assert_eq!(receiver.try_recv(), Ok(Changed));
    }
}
