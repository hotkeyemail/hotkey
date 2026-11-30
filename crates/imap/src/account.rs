use std::{
    collections::{BTreeSet, HashMap},
    num::NonZeroU32,
    sync::Mutex,
};

use hotkey_engine::{
    Capabilities,
    provider::{
        Changes, ListedPage, MailProvider, ProviderError, ProviderFuture, RemoteFull, RemoteHead,
        RemoteMailbox, RemoteMailboxCounts, RemoteState,
    },
};

use crate::{Connection, Credentials, ImapError, ServerSettings, Summary};

const PAGE_PREFIX: &str = "before:";

pub struct ImapAccount {
    server: ServerSettings,
    credentials: Credentials,
    cursors: Mutex<HashMap<String, RecordedCursor>>,
}

#[derive(Clone)]
struct RecordedCursor {
    cursor: String,
    uid_validity: NonZeroU32,
    uids: BTreeSet<NonZeroU32>,
}

impl ImapAccount {
    pub fn new(server: ServerSettings, credentials: Credentials) -> Self {
        Self {
            server,
            credentials,
            cursors: Mutex::new(HashMap::new()),
        }
    }

    async fn connect(&self) -> Result<Connection, ProviderError> {
        Connection::open(&self.server, &self.credentials)
            .await
            .map_err(provider_error)
    }

    fn recorded(
        &self,
        scope: &str,
        cursor: &str,
        uid_validity: NonZeroU32,
    ) -> Option<RecordedCursor> {
        self.cursors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(scope)
            .filter(|recorded| recorded.cursor == cursor && recorded.uid_validity == uid_validity)
            .cloned()
    }

    fn remember(&self, scope: &str, recorded: RecordedCursor) {
        self.cursors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(scope.to_owned(), recorded);
    }
}

impl MailProvider for ImapAccount {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            read_inbox: true,
            organize: false,
            multi_membership: false,
        }
    }

    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        Box::pin(async move {
            let mut connection = self.connect().await?;
            let mailboxes = connection.mailboxes().await.map_err(provider_error)?;
            let _ = connection.close().await;
            Ok(mailboxes)
        })
    }

    fn scopes(&self) -> ProviderFuture<'_, Vec<String>> {
        Box::pin(async move {
            Ok(self
                .mailboxes()
                .await?
                .into_iter()
                .map(|mailbox| mailbox.reference)
                .collect())
        })
    }

    fn current_cursor<'a>(&'a self, scope: &'a str) -> ProviderFuture<'a, String> {
        Box::pin(async move {
            let mut connection = self.connect().await?;
            let snapshot = connection
                .mailbox_snapshot(scope)
                .await
                .map_err(provider_error)?;
            let _ = connection.close().await;
            let cursor = encode_cursor(
                snapshot.uid_validity,
                snapshot.uids_newest_first.first().copied(),
            );
            self.remember(
                scope,
                RecordedCursor {
                    cursor: cursor.clone(),
                    uid_validity: snapshot.uid_validity,
                    uids: snapshot.uids_newest_first.into_iter().collect(),
                },
            );
            Ok(cursor)
        })
    }

    fn changes_since<'a>(&'a self, scope: &'a str, cursor: &'a str) -> ProviderFuture<'a, Changes> {
        Box::pin(async move {
            let (uid_validity, highest) =
                decode_cursor(cursor).ok_or(ProviderError::CursorExpired)?;
            let recorded = self
                .recorded(scope, cursor, uid_validity)
                .ok_or(ProviderError::CursorExpired)?;
            let mut connection = self.connect().await?;
            let snapshot = connection
                .mailbox_snapshot(scope)
                .await
                .map_err(provider_error)?;
            let _ = connection.close().await;
            if snapshot.uid_validity != uid_validity {
                return Err(ProviderError::CursorExpired);
            }
            let current: BTreeSet<NonZeroU32> =
                snapshot.uids_newest_first.iter().copied().collect();
            let next = encode_cursor(uid_validity, snapshot.uids_newest_first.first().copied());
            self.remember(
                scope,
                RecordedCursor {
                    cursor: next.clone(),
                    uid_validity,
                    uids: current.clone(),
                },
            );
            Ok(Changes {
                changed: changed_references(uid_validity, &snapshot.uids_newest_first, highest),
                removed: removed_references(uid_validity, &recorded.uids, &current),
                cursor: next,
            })
        })
    }

    fn list<'a>(
        &'a self,
        scope: &'a str,
        page: Option<&'a str>,
        limit: u32,
    ) -> ProviderFuture<'a, ListedPage> {
        Box::pin(async move {
            let before = page
                .map(|token| decode_page(token).ok_or(ProviderError::PageExpired))
                .transpose()?;
            let limit = usize::try_from(limit).map_err(|_| ProviderError::Failed)?;
            let bounded = limit.checked_add(1).ok_or(ProviderError::Failed)?;
            let mut connection = self.connect().await?;
            let snapshot = connection
                .uid_page(scope, before, bounded)
                .await
                .map_err(provider_error)?;
            let _ = connection.close().await;
            let uid_validity = snapshot.uid_validity;
            let mut uids = snapshot.uids_newest_first;
            let has_more = uids.len() > limit;
            uids.truncate(limit);
            let next_page = has_more
                .then(|| uids.last().map(|uid| encode_page(*uid)))
                .flatten();
            Ok(ListedPage {
                references: uids
                    .into_iter()
                    .map(|uid| encode_reference(uid_validity, uid))
                    .collect(),
                next_page,
            })
        })
    }

    fn mailbox_counts<'a>(
        &'a self,
        reference: &'a str,
    ) -> ProviderFuture<'a, Option<RemoteMailboxCounts>> {
        Box::pin(async move {
            let mut connection = self.connect().await?;
            let counts = connection
                .mailbox_counts(reference)
                .await
                .map_err(provider_error)?;
            let _ = connection.close().await;
            Ok(Some(RemoteMailboxCounts {
                messages: counts.messages,
                messages_unread: counts.unread,
                conversations: None,
                conversations_unread: None,
            }))
        })
    }

    fn states<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteState>> {
        Box::pin(async move {
            let wanted = wanted_locations(references);
            let Some((uid_validity, uids)) = fetchable(&wanted) else {
                return Ok(Vec::new());
            };
            let mut connection = self.connect().await?;
            let summaries = connection.summaries(scope, uid_validity, &uids).await;
            let _ = connection.close().await;
            match summaries {
                Ok(summaries) => {
                    let by_uid: HashMap<NonZeroU32, Summary> = summaries
                        .into_iter()
                        .map(|summary| (summary.uid, summary))
                        .collect();
                    Ok(wanted
                        .into_iter()
                        .filter_map(|(reference, validity, uid)| {
                            let summary = (validity == uid_validity)
                                .then(|| by_uid.get(&uid))
                                .flatten()?;
                            Some(remote_state(reference, scope, summary))
                        })
                        .collect())
                }
                Err(ImapError::StaleGeneration) => Ok(Vec::new()),
                Err(error) => Err(provider_error(error)),
            }
        })
    }

    fn heads<'a>(
        &'a self,
        scope: &'a str,
        references: &'a [String],
    ) -> ProviderFuture<'a, Vec<RemoteHead>> {
        Box::pin(async move {
            let wanted = wanted_locations(references);
            let Some((uid_validity, uids)) = fetchable(&wanted) else {
                return Ok(Vec::new());
            };
            let mut connection = self.connect().await?;
            let heads = connection.heads(scope, uid_validity, &uids).await;
            let _ = connection.close().await;
            match heads {
                Ok(heads) => {
                    let by_uid: HashMap<NonZeroU32, (Summary, Vec<u8>)> = heads
                        .into_iter()
                        .map(|head| (head.summary.uid, (head.summary, head.headers)))
                        .collect();
                    Ok(wanted
                        .into_iter()
                        .filter_map(|(reference, validity, uid)| {
                            let (summary, headers) = (validity == uid_validity)
                                .then(|| by_uid.get(&uid))
                                .flatten()?;
                            Some(RemoteHead {
                                state: remote_state(reference, scope, summary),
                                headers: Some(headers.clone()),
                                snippet: None,
                            })
                        })
                        .collect())
                }
                Err(ImapError::StaleGeneration) => Ok(Vec::new()),
                Err(error) => Err(provider_error(error)),
            }
        })
    }

    fn full<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, RemoteFull> {
        Box::pin(async move {
            let (uid_validity, uid) =
                decode_reference(reference).ok_or(ProviderError::MessageMissing)?;
            let mut connection = self.connect().await?;
            let message = connection.message(scope, uid_validity, uid).await;
            let _ = connection.close().await;
            match message {
                Ok(Some(message)) => Ok(RemoteFull {
                    state: remote_state(reference.to_owned(), scope, &message.summary),
                    raw: message.raw,
                }),
                Ok(None) | Err(ImapError::StaleGeneration) => Err(ProviderError::MessageMissing),
                Err(error) => Err(provider_error(error)),
            }
        })
    }

    fn raw<'a>(&'a self, scope: &'a str, reference: &'a str) -> ProviderFuture<'a, Vec<u8>> {
        Box::pin(async move {
            let (uid_validity, uid) =
                decode_reference(reference).ok_or(ProviderError::MessageMissing)?;
            let mut connection = self.connect().await?;
            let raw = connection.raw(scope, uid_validity, uid).await;
            let _ = connection.close().await;
            match raw {
                Ok(Some(raw)) => Ok(raw),
                Ok(None) | Err(ImapError::StaleGeneration) => Err(ProviderError::MessageMissing),
                Err(error) => Err(provider_error(error)),
            }
        })
    }
}

fn wanted_locations(references: &[String]) -> Vec<(String, NonZeroU32, NonZeroU32)> {
    references
        .iter()
        .filter_map(|reference| {
            decode_reference(reference).map(|(validity, uid)| (reference.clone(), validity, uid))
        })
        .collect()
}

fn fetchable(wanted: &[(String, NonZeroU32, NonZeroU32)]) -> Option<(NonZeroU32, Vec<NonZeroU32>)> {
    let (_, uid_validity, _) = wanted.first()?;
    Some((
        *uid_validity,
        wanted
            .iter()
            .filter(|(_, validity, _)| validity == uid_validity)
            .map(|(_, _, uid)| *uid)
            .collect(),
    ))
}

fn remote_state(reference: String, scope: &str, summary: &Summary) -> RemoteState {
    RemoteState {
        reference,
        thread: None,
        mailboxes: vec![scope.to_owned()],
        unread: summary.unread,
        received_at: summary.received_at,
    }
}

fn encode_reference(uid_validity: NonZeroU32, uid: NonZeroU32) -> String {
    format!("{}:{}", uid_validity.get(), uid.get())
}

fn decode_reference(reference: &str) -> Option<(NonZeroU32, NonZeroU32)> {
    let (validity, uid) = reference.split_once(':')?;
    Some((
        NonZeroU32::new(validity.parse().ok()?)?,
        NonZeroU32::new(uid.parse().ok()?)?,
    ))
}

fn encode_cursor(uid_validity: NonZeroU32, highest: Option<NonZeroU32>) -> String {
    format!(
        "{}:{}",
        uid_validity.get(),
        highest.map_or(0, NonZeroU32::get)
    )
}

fn decode_cursor(cursor: &str) -> Option<(NonZeroU32, Option<NonZeroU32>)> {
    let (validity, highest) = cursor.split_once(':')?;
    let validity = NonZeroU32::new(validity.parse().ok()?)?;
    let highest: u32 = highest.parse().ok()?;
    let highest = match highest {
        0 => None,
        value => Some(NonZeroU32::new(value)?),
    };
    Some((validity, highest))
}

fn encode_page(uid: NonZeroU32) -> String {
    format!("{PAGE_PREFIX}{}", uid.get())
}

fn decode_page(page: &str) -> Option<NonZeroU32> {
    NonZeroU32::new(page.strip_prefix(PAGE_PREFIX)?.parse().ok()?)
}

fn changed_references(
    uid_validity: NonZeroU32,
    current_newest_first: &[NonZeroU32],
    highest: Option<NonZeroU32>,
) -> Vec<String> {
    current_newest_first
        .iter()
        .filter(|uid| highest.is_none_or(|highest| **uid > highest))
        .map(|uid| encode_reference(uid_validity, *uid))
        .collect()
}

fn removed_references(
    uid_validity: NonZeroU32,
    recorded: &BTreeSet<NonZeroU32>,
    current: &BTreeSet<NonZeroU32>,
) -> Vec<String> {
    recorded
        .difference(current)
        .map(|uid| encode_reference(uid_validity, *uid))
        .collect()
}

fn provider_error(error: ImapError) -> ProviderError {
    match error {
        ImapError::AuthenticationRejected | ImapError::LoginDisabled => {
            ProviderError::AuthorizationRejected
        }
        ImapError::UntrustedConnection
        | ImapError::StartTlsUnavailable
        | ImapError::StaleGeneration
        | ImapError::Protocol => ProviderError::Failed,
        ImapError::Unreachable
        | ImapError::TimedOut
        | ImapError::ConnectionLost
        | ImapError::ServerUnavailable => ProviderError::Temporary,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn uid(value: u32) -> NonZeroU32 {
        NonZeroU32::new(value).unwrap()
    }

    #[test]
    fn references_round_trip_and_reject_junk() {
        let reference = encode_reference(uid(42), uid(9));
        assert_eq!(reference, "42:9");
        assert_eq!(decode_reference(&reference), Some((uid(42), uid(9))));
        for value in ["", "42", "0:9", "42:0", "x:9", "42:x", "-1:9"] {
            assert_eq!(decode_reference(value), None, "{value}");
        }
    }

    #[test]
    fn cursors_round_trip_with_and_without_a_highest_uid() {
        assert_eq!(encode_cursor(uid(42), None), "42:0");
        assert_eq!(decode_cursor("42:0"), Some((uid(42), None)));
        assert_eq!(encode_cursor(uid(42), Some(uid(9))), "42:9");
        assert_eq!(decode_cursor("42:9"), Some((uid(42), Some(uid(9)))));
        for value in ["", "42", "0:0", "42:x", "-1:0"] {
            assert_eq!(decode_cursor(value), None, "{value}");
        }
    }

    #[test]
    fn pages_round_trip_and_reject_other_tokens() {
        assert_eq!(decode_page(&encode_page(uid(9))), Some(uid(9)));
        for value in ["", "9", "before:", "before:0", "after:9"] {
            assert_eq!(decode_page(value), None, "{value}");
        }
    }

    #[test]
    fn changes_hold_only_uids_newer_than_the_cursor() {
        assert_eq!(
            changed_references(uid(42), &[uid(12), uid(9), uid(2)], Some(uid(9))),
            ["42:12"]
        );
        assert_eq!(
            changed_references(uid(42), &[uid(12), uid(9), uid(2)], None),
            ["42:12", "42:9", "42:2"]
        );
        assert!(changed_references(uid(42), &[], None).is_empty());
    }

    #[test]
    fn removals_are_the_recorded_uids_missing_from_the_server() {
        let recorded: BTreeSet<_> = [uid(9), uid(2), uid(5)].into_iter().collect();
        let current: BTreeSet<_> = [uid(9), uid(7)].into_iter().collect();
        assert_eq!(
            removed_references(uid(42), &recorded, &current),
            ["42:2", "42:5"]
        );
        assert!(removed_references(uid(42), &recorded, &recorded).is_empty());
    }

    #[test]
    fn requests_only_the_generation_of_their_first_reference() {
        let wanted = wanted_locations(&[
            "42:9".to_owned(),
            "42:2".to_owned(),
            "7:1".to_owned(),
            "junk".to_owned(),
        ]);
        assert_eq!(
            wanted,
            [
                ("42:9".to_owned(), uid(42), uid(9)),
                ("42:2".to_owned(), uid(42), uid(2)),
                ("7:1".to_owned(), uid(7), uid(1)),
            ]
        );
        let (uid_validity, uids) = fetchable(&wanted).unwrap();
        assert_eq!(uid_validity, uid(42));
        assert_eq!(uids, [uid(9), uid(2)]);
        assert_eq!(fetchable(&[]), None);
    }
}
