//! The account's whole history, listed in the order it should download.
//!
//! Gmail has one scope for the account, so what a folder provider gets from walking
//! its folders in importance order is done here inside the page token: the Inbox
//! first, then Sent, then everything else, then Spam and Trash last. The engine
//! pages through [`MailProvider::list`] and never sees the segments. The token is
//! `<segment>:<Gmail's token>`, with an empty token for a segment's first page.
//!
//! Messages in the Inbox or Sent appear again in the "everything else" listing.
//! That repeats a few cheap list pages; it is kept because a stale search index must
//! never make a message look absent: the engine removes local copies that a complete
//! listing does not mention.
//!
//! [`MailProvider::list`]: hotkey_engine::provider::MailProvider::list
use hotkey_engine::provider::{ListedPage, ProviderError};

use crate::{Gmail, MessageList};

/// One listing inside the account's history.
struct Segment {
    /// The label to list, or the whole account.
    label: Option<&'static str>,
    /// Spam and Trash are left out of every listing but their own.
    include_spam_trash: bool,
}

const SEGMENTS: [Segment; 5] = [
    Segment {
        label: Some("INBOX"),
        include_spam_trash: false,
    },
    Segment {
        label: Some("SENT"),
        include_spam_trash: false,
    },
    Segment {
        label: None,
        include_spam_trash: false,
    },
    Segment {
        label: Some("SPAM"),
        include_spam_trash: true,
    },
    Segment {
        label: Some("TRASH"),
        include_spam_trash: true,
    },
];

fn encode(segment: usize, token: Option<&str>) -> String {
    format!("{segment}:{}", token.unwrap_or(""))
}

/// The segment and Gmail's own token, or `None` for a token this adapter did not
/// make (for example one saved before history was ordered).
fn decode(token: &str) -> Option<(usize, Option<&str>)> {
    let (segment, inner) = token.split_once(':')?;
    let segment: usize = segment.parse().ok()?;
    (segment < SEGMENTS.len()).then_some((segment, (!inner.is_empty()).then_some(inner)))
}

impl Gmail {
    /// One page of the history. A page that ends a segment continues with the next
    /// one, so the last page of the last segment is the only one without a successor.
    ///
    /// # Errors
    /// `PageExpired` for a token that is not this adapter's, which makes the engine
    /// start the listing again; otherwise whatever the request failed with.
    pub(crate) async fn list_history(
        &self,
        page: Option<&str>,
        limit: u32,
    ) -> Result<ListedPage, ProviderError> {
        let (index, inner) = match page {
            None => (0, None),
            Some(token) => decode(token).ok_or(ProviderError::PageExpired)?,
        };
        let segment = &SEGMENTS[index];
        let mut query = vec![
            ("maxResults", limit.min(500).to_string()),
            ("includeSpamTrash", segment.include_spam_trash.to_string()),
        ];
        if let Some(label) = segment.label {
            query.push(("labelIds", label.to_owned()));
        }
        if let Some(inner) = inner {
            query.push(("pageToken", inner.to_owned()));
        }
        let list: MessageList = self
            .get("/messages".into(), query, ProviderError::Failed)
            .await?;
        let next_page = match list.next_page_token {
            Some(token) => Some(encode(index, Some(&token))),
            None if index + 1 < SEGMENTS.len() => Some(encode(index + 1, None)),
            None => None,
        };
        Ok(ListedPage {
            references: list
                .messages
                .into_iter()
                .map(|message| message.id)
                .collect(),
            next_page,
        })
    }
}

#[cfg(test)]
mod tests {
    use hotkey_engine::provider::MailProvider;

    use super::*;
    use crate::SCOPE;
    use crate::test_support::FakeGmail;

    #[test]
    fn tokens_round_trip_and_reject_what_this_adapter_did_not_make() {
        assert_eq!(
            decode(&encode(2, Some("abc:def"))),
            Some((2, Some("abc:def")))
        );
        assert_eq!(decode(&encode(4, None)), Some((4, None)));
        for foreign in ["09876543210", "x:abc", "5:abc", ":abc", ""] {
            assert_eq!(decode(foreign), None, "{foreign:?}");
        }
    }

    #[tokio::test]
    async fn history_lists_the_inbox_then_sent_then_the_rest_and_spam_and_trash_last() {
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"messages":[{"id":"a1"}],"nextPageToken":"t1"}"#,
            ),
            ("200 OK", r#"{"messages":[{"id":"a2"}]}"#),
            ("200 OK", r#"{"messages":[{"id":"b1"}]}"#),
            ("200 OK", r#"{"messages":[{"id":"c1"}]}"#),
            ("200 OK", r#"{"messages":[{"id":"d1"}]}"#),
            ("200 OK", r#"{"messages":[{"id":"e1"}]}"#),
        ]);
        let mut tokens = Vec::new();
        let mut references = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let listed = fake
                .gmail
                .list(SCOPE, page.as_deref(), 100)
                .await
                .expect("a page");
            references.extend(listed.references);
            tokens.push(listed.next_page.clone());
            match listed.next_page {
                Some(next) => page = Some(next),
                None => break,
            }
        }
        assert_eq!(references, ["a1", "a2", "b1", "c1", "d1", "e1"]);
        assert_eq!(
            tokens,
            [
                Some("0:t1".to_owned()),
                Some("1:".to_owned()),
                Some("2:".to_owned()),
                Some("3:".to_owned()),
                Some("4:".to_owned()),
                None,
            ]
        );
        let requests = fake.finish();
        let labels: Vec<_> = requests
            .iter()
            .map(|request| {
                (
                    request.query_value("labelIds").unwrap_or("-").to_owned(),
                    request
                        .query_value("includeSpamTrash")
                        .unwrap_or("-")
                        .to_owned(),
                    request.query_value("pageToken").unwrap_or("-").to_owned(),
                )
            })
            .collect();
        let expected = [
            ("INBOX", "false", "-"),
            ("INBOX", "false", "t1"),
            ("SENT", "false", "-"),
            ("-", "false", "-"),
            ("SPAM", "true", "-"),
            ("TRASH", "true", "-"),
        ];
        for (seen, wanted) in labels.iter().zip(expected) {
            assert_eq!((seen.0.as_str(), seen.1.as_str(), seen.2.as_str()), wanted);
        }
    }

    #[tokio::test]
    async fn a_token_from_before_history_was_ordered_restarts_the_listing() {
        let fake = FakeGmail::start(Vec::new());
        assert_eq!(
            fake.gmail.list(SCOPE, Some("09876543210"), 100).await,
            Err(ProviderError::PageExpired)
        );
        assert!(fake.finish().is_empty(), "nothing was requested");
    }
}
