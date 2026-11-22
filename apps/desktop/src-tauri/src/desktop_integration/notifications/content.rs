//! Words an alert and names where a click on it goes. Pure, so it is tested without an OS.
use hotkey_engine::{AccountId, IncomingAlerts};
use serde::{Deserialize, Serialize};
use specta::Type;

const TITLE_LIMIT: usize = 60;
const BODY_LIMIT: usize = 120;

/// Where clicking an alert takes the person. It rides in the alert itself and is read
/// back leniently on click, so a malformed payload can only fall back to the Inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum OpenTarget {
    Conversation { account_id: u32, thread_id: u32 },
    Inbox,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub title: String,
    pub body: String,
    pub target: OpenTarget,
}

/// What one account's claim found.
pub struct Arrivals {
    pub account: AccountId,
    pub alerts: IncomingAlerts,
}

impl Alert {
    /// One message names its sender and subject and opens its conversation. A burst, or
    /// mail from several accounts, only counts the arrivals and opens the Inbox.
    pub fn for_arrivals(arrivals: &[Arrivals]) -> Option<Self> {
        let total = arrivals
            .iter()
            .fold(0_u32, |sum, found| sum.saturating_add(found.alerts.count));
        match (total, arrivals) {
            (0, _) => None,
            (1, [only]) => Some(Self {
                title: tidy(&only.alerts.newest.sender, TITLE_LIMIT, "New message"),
                body: tidy(&only.alerts.newest.subject, BODY_LIMIT, "(no subject)"),
                target: OpenTarget::Conversation {
                    account_id: only.account.0,
                    thread_id: only.alerts.newest.thread_id.0,
                },
            }),
            _ => Some(Self {
                title: "Hotkey".to_owned(),
                body: format!("{total} new messages"),
                target: OpenTarget::Inbox,
            }),
        }
    }

    /// The alert a person asks for to check that notifications reach them.
    pub fn test() -> Self {
        Self {
            title: "Hotkey".to_owned(),
            body: "Notifications are working.".to_owned(),
            target: OpenTarget::Inbox,
        }
    }
}

/// Mail headers are sender-controlled: drop control characters, collapse whitespace and
/// bound the length so one message cannot fill or distort the system's alert.
fn tidy(text: &str, limit: usize, fallback: &str) -> String {
    let collapsed = text
        .split(|character: char| character.is_control() || character.is_whitespace())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.is_empty() {
        return fallback.to_owned();
    }
    if collapsed.chars().count() <= limit {
        return collapsed;
    }
    let mut shortened: String = collapsed.chars().take(limit.saturating_sub(1)).collect();
    shortened.push('…');
    shortened
}

#[cfg(test)]
mod tests {
    use super::*;
    use hotkey_engine::{IncomingAlert, ThreadId};

    fn arrivals(account: u32, count: u32, sender: &str, subject: &str) -> Arrivals {
        Arrivals {
            account: AccountId(account),
            alerts: IncomingAlerts {
                count,
                newest: IncomingAlert {
                    thread_id: ThreadId(9),
                    sender: sender.to_owned(),
                    subject: subject.to_owned(),
                },
            },
        }
    }

    #[test]
    fn nothing_claimed_shows_nothing() {
        assert_eq!(Alert::for_arrivals(&[]), None);
    }

    #[test]
    fn one_message_names_sender_and_subject_and_opens_its_conversation() {
        let alert = Alert::for_arrivals(&[arrivals(2, 1, "Ada", "Lunch?")]);
        assert_eq!(
            alert,
            Some(Alert {
                title: "Ada".into(),
                body: "Lunch?".into(),
                target: OpenTarget::Conversation {
                    account_id: 2,
                    thread_id: 9
                },
            })
        );
    }

    #[test]
    fn a_burst_or_several_accounts_count_the_mail_and_open_the_inbox() {
        for found in [
            vec![arrivals(1, 3, "Ada", "One")],
            vec![arrivals(1, 1, "Ada", "One"), arrivals(2, 1, "Bo", "Two")],
        ] {
            let alert = Alert::for_arrivals(&found).expect("an alert");
            assert_eq!(alert.target, OpenTarget::Inbox);
            assert!(alert.body.ends_with("new messages"));
        }
        let two_accounts = [arrivals(1, 1, "Ada", "One"), arrivals(2, 1, "Bo", "Two")];
        assert_eq!(
            Alert::for_arrivals(&two_accounts).map(|alert| alert.body),
            Some("2 new messages".to_owned())
        );
    }

    #[test]
    fn sender_controlled_text_is_cleaned_and_bounded() {
        let long = "x".repeat(500);
        let alert =
            Alert::for_arrivals(&[arrivals(1, 1, "A\u{0}d\n\ta  B", &long)]).expect("alert");
        assert_eq!(alert.title, "A d a B");
        assert_eq!(alert.body.chars().count(), BODY_LIMIT);
        assert!(alert.body.ends_with('…'));
        let blank = Alert::for_arrivals(&[arrivals(1, 1, " \n ", "")]).expect("alert");
        assert_eq!(blank.title, "New message");
        assert_eq!(blank.body, "(no subject)");
    }
}
