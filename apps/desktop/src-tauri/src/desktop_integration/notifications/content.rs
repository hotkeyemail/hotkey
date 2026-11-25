//! Words an alert and names where a click on it goes. Pure, so it is tested without an OS.
use hotkey_engine::{AccountId, IncomingAlerts};
use serde::{Deserialize, Serialize};
use specta::Type;

const TITLE_LIMIT: usize = 60;
const BODY_LIMIT: usize = 120;

/// Where clicking an alert takes the person, as narrow as the alert's mail allows. It rides
/// in the alert itself and is read back leniently on click, so a malformed payload can only
/// fall back to the Inbox of every account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum OpenTarget {
    Conversation { account_id: u32, thread_id: u32 },
    AccountInbox { account_id: u32 },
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
    /// One message names its sender and subject and opens its conversation. A burst only
    /// counts the arrivals and opens the Inbox of the one account that received them, or
    /// the Inbox of every account when several did.
    pub fn for_arrivals(arrivals: &[Arrivals]) -> Option<Self> {
        let received: Vec<&Arrivals> = arrivals
            .iter()
            .filter(|found| found.alerts.count > 0)
            .collect();
        let total = received
            .iter()
            .fold(0_u32, |sum, found| sum.saturating_add(found.alerts.count));
        match received.as_slice() {
            [] => None,
            [only] if total == 1 => Some(Self {
                title: tidy(&only.alerts.newest.sender, TITLE_LIMIT, "New message"),
                body: tidy(&only.alerts.newest.subject, BODY_LIMIT, "(no subject)"),
                target: OpenTarget::Conversation {
                    account_id: only.account.0,
                    thread_id: only.alerts.newest.thread_id.0,
                },
            }),
            [only] => Some(Self::burst(
                total,
                OpenTarget::AccountInbox {
                    account_id: only.account.0,
                },
            )),
            _ => Some(Self::burst(total, OpenTarget::Inbox)),
        }
    }

    pub fn for_claim(arrivals: &[Arrivals], reminders: &[(AccountId, u32)]) -> Option<Self> {
        let mail = Self::for_arrivals(arrivals);
        let due = Self::for_reminders(reminders);
        if mail.is_none() || due.is_none() {
            return mail.or(due);
        }
        let messages = arrivals
            .iter()
            .fold(0_u32, |sum, found| sum.saturating_add(found.alerts.count));
        let reminders = reminders
            .iter()
            .fold(0_u32, |sum, (_, count)| sum.saturating_add(*count));
        Some(Self {
            title: "Hotkey".to_owned(),
            body: format!(
                "{messages} new {} · {reminders} {} due",
                if messages == 1 { "message" } else { "messages" },
                if reminders == 1 {
                    "reminder"
                } else {
                    "reminders"
                },
            ),
            target: OpenTarget::Inbox,
        })
    }

    pub fn for_reminders(due: &[(AccountId, u32)]) -> Option<Self> {
        let due: Vec<&(AccountId, u32)> = due.iter().filter(|(_, count)| *count > 0).collect();
        let total = due
            .iter()
            .fold(0_u32, |sum, (_, count)| sum.saturating_add(*count));
        let target = match due.as_slice() {
            [] => return None,
            [(account, _)] => OpenTarget::AccountInbox {
                account_id: account.0,
            },
            _ => OpenTarget::Inbox,
        };
        Some(Self {
            title: "Hotkey".to_owned(),
            body: if total == 1 {
                "1 reminder is due".to_owned()
            } else {
                format!("{total} reminders are due")
            },
            target,
        })
    }

    fn burst(total: u32, target: OpenTarget) -> Self {
        Self {
            title: "Hotkey".to_owned(),
            body: format!("{total} new messages"),
            target,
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
    fn due_reminders_are_counted_without_naming_any_conversation() {
        assert_eq!(Alert::for_reminders(&[]), None);
        assert_eq!(Alert::for_reminders(&[(AccountId(1), 0)]), None);
        let one = Alert::for_reminders(&[(AccountId(3), 1)]).expect("an alert");
        assert_eq!(one.body, "1 reminder is due");
        assert_eq!(one.target, OpenTarget::AccountInbox { account_id: 3 });
        let several = Alert::for_reminders(&[(AccountId(1), 2), (AccountId(2), 1)]).expect("alert");
        assert_eq!(several.body, "3 reminders are due");
        assert_eq!(several.title, "Hotkey");
        assert_eq!(several.target, OpenTarget::Inbox);
    }

    #[test]
    fn mail_and_due_reminders_share_one_alert_so_neither_starves_the_other() {
        let alert =
            Alert::for_claim(&[arrivals(1, 3, "Ada", "One")], &[(AccountId(1), 2)]).expect("alert");
        assert_eq!(alert.body, "3 new messages · 2 reminders due");
        assert_eq!(alert.target, OpenTarget::Inbox);
        let single = Alert::for_claim(&[arrivals(1, 1, "Ada", "One")], &[(AccountId(1), 1)])
            .expect("an alert");
        assert_eq!(single.body, "1 new message · 1 reminder due");
        assert_eq!(
            Alert::for_claim(&[arrivals(1, 1, "Ada", "One")], &[]).map(|alert| alert.title),
            Some("Ada".to_owned())
        );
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
    fn a_burst_opens_the_inbox_of_its_account_and_several_accounts_open_every_inbox() {
        let burst = Alert::for_arrivals(&[arrivals(4, 3, "Ada", "One")]).expect("an alert");
        assert_eq!(burst.target, OpenTarget::AccountInbox { account_id: 4 });
        assert_eq!(burst.body, "3 new messages");

        let two_accounts = [arrivals(1, 1, "Ada", "One"), arrivals(2, 1, "Bo", "Two")];
        let merged = Alert::for_arrivals(&two_accounts).expect("an alert");
        assert_eq!(merged.target, OpenTarget::Inbox);
        assert_eq!(merged.body, "2 new messages");
    }

    #[test]
    fn an_account_without_arrivals_does_not_widen_the_target() {
        let found = [arrivals(1, 0, "Ada", "Old"), arrivals(2, 1, "Bo", "New")];
        let alert = Alert::for_arrivals(&found).expect("an alert");
        assert_eq!(alert.title, "Bo");
        assert_eq!(
            alert.target,
            OpenTarget::Conversation {
                account_id: 2,
                thread_id: 9
            }
        );
        assert_eq!(Alert::for_arrivals(&[arrivals(1, 0, "Ada", "Old")]), None);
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
