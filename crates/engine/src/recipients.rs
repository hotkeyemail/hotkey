//! People the account has exchanged mail with, for completing a recipient field.
//!
//! Derived on demand from stored mail; nothing is kept and no provider is asked.
//! Someone the person wrote to ranks above someone who only wrote in, then frequency
//! and recency decide. Spam, Trash and drafts never contribute.
use crate::mime::{Address, is_valid_address, parse_address_list};
use crate::{AccountId, Engine, Error};
use std::cmp::Reverse;
use std::collections::HashMap;

const SCANNED_MESSAGES: i64 = 5_000;
const SUGGESTION_LIMIT: usize = 500;
const WRITTEN_WEIGHT: u32 = 10;
const AUTOMATED_SENDERS: [&str; 5] = [
    "noreply",
    "no-reply",
    "donotreply",
    "do-not-reply",
    "mailer-daemon",
];

/// One stored message's people. Addresses are mail content: no `Debug`.
pub(crate) struct Exchange {
    pub(crate) sender_name: String,
    pub(crate) sender_address: String,
    pub(crate) to: String,
    pub(crate) cc: String,
    pub(crate) received_at: i64,
    pub(crate) sent: bool,
}

#[derive(Default)]
struct Standing {
    name: Option<String>,
    written: u32,
    heard: u32,
    latest: i64,
}

impl Engine {
    /// The people to offer in a recipient field, best first.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn recipient_suggestions(&self, account: AccountId) -> Result<Vec<Address>, Error> {
        let store = self.readable(account)?;
        let own = store.sender().and_then(|sender| {
            parse_address_list(&sender)
                .ok()?
                .pop()
                .map(|own| own.address.to_lowercase())
        });
        let exchanges = store.exchanges(SCANNED_MESSAGES).await?;
        Ok(ranked(exchanges, own.as_deref()))
    }
}

/// `exchanges` come newest first, so the first name seen for an address is its latest.
fn ranked(exchanges: Vec<Exchange>, own: Option<&str>) -> Vec<Address> {
    let mut people: HashMap<String, (String, Standing)> = HashMap::new();
    let mut note = |address: &str, name: Option<&str>, written: bool, at: i64| {
        let key = address.to_lowercase();
        if own == Some(key.as_str()) {
            return;
        }
        let (_, standing) = people
            .entry(key)
            .or_insert_with(|| (address.to_owned(), Standing::default()));
        if standing.name.is_none() {
            standing.name = name.filter(|name| !name.is_empty()).map(str::to_owned);
        }
        if written {
            standing.written = standing.written.saturating_add(1);
        } else {
            standing.heard = standing.heard.saturating_add(1);
        }
        standing.latest = standing.latest.max(at);
    };
    for exchange in &exchanges {
        if exchange.sent {
            for list in [&exchange.to, &exchange.cc] {
                for person in parse_address_list(list).unwrap_or_default() {
                    note(
                        &person.address,
                        person.name.as_deref(),
                        true,
                        exchange.received_at,
                    );
                }
            }
        } else if is_valid_address(&exchange.sender_address) {
            note(
                &exchange.sender_address,
                Some(&exchange.sender_name),
                false,
                exchange.received_at,
            );
        }
    }
    let mut ranked: Vec<(String, Standing)> = people
        .into_values()
        .filter(|(address, standing)| standing.written > 0 || !is_automated(address))
        .collect();
    ranked.sort_by_cached_key(|(address, standing)| {
        let score = standing
            .written
            .saturating_mul(WRITTEN_WEIGHT)
            .saturating_add(standing.heard);
        (
            Reverse(standing.written > 0),
            Reverse(score),
            Reverse(standing.latest),
            address.to_lowercase(),
        )
    });
    ranked
        .into_iter()
        .take(SUGGESTION_LIMIT)
        .map(|(address, standing)| Address {
            name: standing.name,
            address,
        })
        .collect()
}

fn is_automated(address: &str) -> bool {
    let local = address.split('@').next().unwrap_or_default();
    let local = local.to_ascii_lowercase();
    AUTOMATED_SENDERS
        .iter()
        .any(|sender| local.contains(sender))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn received(address: &str, name: &str, at: i64) -> Exchange {
        Exchange {
            sender_name: name.to_owned(),
            sender_address: address.to_owned(),
            to: "me@example.test".to_owned(),
            cc: String::new(),
            received_at: at,
            sent: false,
        }
    }

    fn sent(to: &str, at: i64) -> Exchange {
        Exchange {
            sender_name: String::new(),
            sender_address: "me@example.test".to_owned(),
            to: to.to_owned(),
            cc: String::new(),
            received_at: at,
            sent: true,
        }
    }

    fn addresses(people: &[Address]) -> Vec<&str> {
        people
            .iter()
            .map(|person| person.address.as_str())
            .collect()
    }

    #[test]
    fn people_written_to_come_before_frequent_senders() {
        let mut exchanges: Vec<Exchange> = (0..30)
            .map(|at| received("news@example.test", "News", at))
            .collect();
        exchanges.push(sent("Ana <ana@example.test>", 1));
        let people = ranked(exchanges, Some("me@example.test"));
        assert_eq!(
            addresses(&people),
            ["ana@example.test", "news@example.test"]
        );
        assert_eq!(people[0].name.as_deref(), Some("Ana"));
    }

    #[test]
    fn invalid_incoming_addresses_are_not_suggested() {
        let people = ranked(
            vec![
                received("a@@example.test", "Invalid", 2),
                received("bo@example.test", "Bo", 1),
            ],
            None,
        );
        assert_eq!(addresses(&people), ["bo@example.test"]);
    }

    #[test]
    fn one_person_is_listed_once_with_the_latest_name() {
        let people = ranked(
            vec![
                received("Bo@example.test", "Bo New", 2),
                received("bo@example.test", "Bo Old", 1),
            ],
            None,
        );
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].name.as_deref(), Some("Bo New"));
    }

    #[test]
    fn the_account_itself_and_unwritten_automated_senders_are_left_out() {
        let people = ranked(
            vec![
                received("no-reply@example.test", "Robot", 3),
                received("ME@example.test", "Me", 2),
                sent("me@example.test, donotreply@example.test", 1),
            ],
            Some("me@example.test"),
        );
        assert_eq!(addresses(&people), ["donotreply@example.test"]);
    }
}
