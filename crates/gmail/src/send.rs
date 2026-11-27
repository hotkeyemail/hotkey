//! Delivers outgoing mail through Gmail and finds sends whose outcome is unknown.
//!
//! Sending twice cannot be undone, so this module never retries. Every response
//! is sorted into "accepted", "certainly not delivered" (refused or not sent) or
//! an error meaning the outcome is unknown. The engine resolves unknown outcomes
//! with [`Gmail::find_sent_message`] before deciding whether to send again.
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hotkey_engine::RemoteLocation;
use hotkey_engine::provider::{Outgoing, ProviderError, SendOutcome};
use serde::{Deserialize, Serialize};

use crate::{Gmail, MessageList, SCOPE, http::RequestFailure, is_gmail_id};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SendRequest {
    /// The RFC 5322 message, base64url encoded. Gmail reads and removes `Bcc` itself.
    pub(crate) raw: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) thread_id: Option<String>,
}

#[derive(Deserialize)]
struct SentMessage {
    id: Option<String>,
}

impl Gmail {
    /// Posts the message to `messages.send` exactly once.
    pub(crate) async fn send_message(
        &self,
        message: Outgoing<'_>,
    ) -> Result<SendOutcome, ProviderError> {
        // Gmail would refuse the whole message for an invalid thread ID, so refuse it
        // here without a request.
        if let Some(thread) = message.thread
            && !is_gmail_id(thread)
        {
            return Ok(SendOutcome::Refused);
        }
        let Some(body) = encode_send_request(message).await else {
            return Ok(SendOutcome::NotSent);
        };
        let response = self
            .post("/messages/send".to_owned(), Some(body), |body| {
                serde_json::from_slice::<SentMessage>(body).ok()
            })
            .await;
        send_outcome(response)
    }

    /// Whether any message in the account, including Spam and Trash, carries this
    /// `Message-ID`. The engine generates a unique ID for every outgoing message, so
    /// a match means Gmail accepted an earlier attempt.
    pub(crate) async fn find_sent_message(
        &self,
        rfc_message_id: &str,
    ) -> Result<bool, ProviderError> {
        if !is_searchable_message_id(rfc_message_id) {
            return Err(ProviderError::Failed);
        }
        let query = vec![
            ("q", format!("rfc822msgid:{rfc_message_id}")),
            ("includeSpamTrash", "true".to_owned()),
            ("maxResults", "1".to_owned()),
        ];
        let list: MessageList = self
            .get("/messages".to_owned(), query, ProviderError::Failed)
            .await?;
        Ok(!list.messages.is_empty())
    }
}

/// Encodes the request on a blocking thread: messages with attachments can be
/// tens of megabytes, and base64 plus JSON escaping would stall an async worker.
/// `None` means the request could not be built, so nothing was sent.
async fn encode_send_request(message: Outgoing<'_>) -> Option<Vec<u8>> {
    let raw = message.raw.to_vec();
    let thread_id = message.thread.map(str::to_owned);
    tokio::task::spawn_blocking(move || {
        let request = SendRequest {
            raw: URL_SAFE_NO_PAD.encode(raw),
            thread_id,
        };
        serde_json::to_vec(&request).ok()
    })
    .await
    .ok()
    .flatten()
}

/// Sorts a `messages.send` response into what the engine may safely do next.
fn send_outcome(
    response: Result<Option<SentMessage>, RequestFailure>,
) -> Result<SendOutcome, ProviderError> {
    match response {
        Ok(sent) => {
            // The ID is stored as a message reference, so it must look like one.
            let location = sent
                .and_then(|message| message.id)
                .filter(|id| is_gmail_id(id))
                .map(|reference| RemoteLocation {
                    scope: SCOPE.into(),
                    reference,
                });
            Ok(SendOutcome::Accepted { location })
        }
        // A 2xx was received, so Gmail accepted the message even if its reply is unreadable.
        Err(RequestFailure::UnreadableSuccess) => Ok(SendOutcome::Accepted { location: None }),

        // Nothing left this process, or Google rejected the credentials before
        // looking at the message. Safe to send again once authorization is fixed.
        Err(
            RequestFailure::NotSent(_)
            | RequestFailure::Unauthorized
            | RequestFailure::Forbidden(ProviderError::AuthorizationRejected),
        ) => Ok(SendOutcome::NotSent),

        // Gmail examined the message and refused it, for example for an invalid
        // recipient or its size. Sending it again unchanged will fail again.
        Err(
            RequestFailure::BadRequest
            | RequestFailure::NotFound
            | RequestFailure::ClientError
            | RequestFailure::Forbidden(ProviderError::Failed),
        ) => Ok(SendOutcome::Refused),

        // Rate limits, server errors, timeouts and lost connections: the message
        // may have been delivered. Retrying here could send it twice; the engine
        // first looks it up with `find_sent`.
        Err(
            RequestFailure::NoResponse
            | RequestFailure::Unavailable
            | RequestFailure::UnexpectedStatus
            | RequestFailure::Forbidden(_),
        ) => Err(ProviderError::Temporary),
    }
}

/// Gmail search has no escaping, so IDs that could end the search term or start
/// another one are refused rather than searched.
fn is_searchable_message_id(rfc_message_id: &str) -> bool {
    let is_unsafe = |character: char| {
        character.is_whitespace()
            || character.is_control()
            || matches!(character, '"' | '\'' | '<' | '>')
    };
    !rfc_message_id.is_empty() && !rfc_message_id.chars().any(is_unsafe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeGmail;
    use serde_json::json;

    // The three bytes after "Body: " start at a multiple of three and encode to
    // "--__", which standard base64 would write as "++//". The 28-byte length would
    // need "==" padding, which base64url without padding omits.
    const RAW: &[u8] = b"Subject: Hello\r\n\r\nBody: \xfb\xef\xff!";

    #[tokio::test]
    async fn sends_the_raw_message_as_base64url_with_its_thread() {
        let fake = FakeGmail::start(vec![
            ("200 OK", r#"{"id":"18c1f","threadId":"18c0e"}"#),
            ("200 OK", r#"{"id":"18c2a"}"#),
        ]);
        let reply = Outgoing {
            raw: RAW,
            thread: Some("18c0e"),
        };
        let new_conversation = Outgoing {
            raw: RAW,
            thread: None,
        };
        assert_eq!(
            fake.gmail.send_message(reply).await,
            Ok(SendOutcome::Accepted {
                location: Some(RemoteLocation {
                    scope: SCOPE.into(),
                    reference: "18c1f".into()
                })
            })
        );
        assert_eq!(
            fake.gmail.send_message(new_conversation).await,
            Ok(SendOutcome::Accepted {
                location: Some(RemoteLocation {
                    scope: SCOPE.into(),
                    reference: "18c2a".into()
                })
            })
        );

        let requests = fake.finish();
        assert_eq!(requests[0].method, "POST");
        assert_eq!(requests[0].path, "/messages/send");
        let encoded = URL_SAFE_NO_PAD.encode(RAW);
        assert!(encoded.contains('-') && encoded.contains('_') && !encoded.contains('='));
        assert_eq!(
            requests[0].json_body(),
            json!({"raw": encoded, "threadId": "18c0e"})
        );
        assert_eq!(requests[1].json_body(), json!({"raw": encoded}));
    }

    #[tokio::test]
    async fn statuses_decide_whether_a_send_is_accepted_refused_not_sent_or_unknown() {
        let fake = FakeGmail::start(vec![
            ("200 OK", r#"{"threadId":"18c0e"}"#),
            ("200 OK", r#"{"id":"../labels"}"#),
            ("400 Bad Request", r#"{"error":{"code":400}}"#),
            ("413 Payload Too Large", "{}"),
            ("401 Unauthorized", "{}"),
            (
                "403 Forbidden",
                r#"{"error":{"details":[{"reason":"ACCESS_TOKEN_SCOPE_INSUFFICIENT"}]}}"#,
            ),
            (
                "403 Forbidden",
                r#"{"error":{"errors":[{"reason":"userRateLimitExceeded"}]}}"#,
            ),
            ("429 Too Many Requests", "{}"),
            ("503 Service Unavailable", "{}"),
        ]);
        let message = Outgoing {
            raw: RAW,
            thread: None,
        };
        let expected = [
            Ok(SendOutcome::Accepted { location: None }),
            Ok(SendOutcome::Accepted { location: None }),
            Ok(SendOutcome::Refused),
            Ok(SendOutcome::Refused),
            Ok(SendOutcome::NotSent),
            Ok(SendOutcome::NotSent),
            Err(ProviderError::Temporary),
            Err(ProviderError::Temporary),
            Err(ProviderError::Temporary),
        ];
        for outcome in expected {
            assert_eq!(fake.gmail.send_message(message).await, outcome);
        }

        let token = std::sync::Arc::clone(&fake.token);
        assert_eq!(fake.finish().len(), 9, "every attempt is a single request");
        assert_eq!(token.invalidations(), 1);
    }

    #[tokio::test]
    async fn a_dropped_connection_is_an_unknown_outcome() {
        let fake = FakeGmail::start_disconnecting();
        let message = Outgoing {
            raw: RAW,
            thread: None,
        };
        assert_eq!(
            fake.gmail.send_message(message).await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(fake.finish().len(), 1, "the adapter never retries a send");
    }

    #[tokio::test]
    async fn sends_that_cannot_start_make_no_request() {
        let fake = FakeGmail::start(vec![]);
        let invalid_thread = Outgoing {
            raw: RAW,
            thread: Some("../threads"),
        };
        assert_eq!(
            fake.gmail.send_message(invalid_thread).await,
            Ok(SendOutcome::Refused)
        );
        assert!(fake.finish().is_empty());

        let fake = FakeGmail::start_without_token();
        let message = Outgoing {
            raw: RAW,
            thread: None,
        };
        assert_eq!(
            fake.gmail.send_message(message).await,
            Ok(SendOutcome::NotSent)
        );
        assert!(fake.finish().is_empty());
    }

    #[tokio::test]
    async fn finds_sent_mail_by_message_id_across_spam_and_trash() {
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"messages":[{"id":"18c1f"}],"resultSizeEstimate":1}"#,
            ),
            ("200 OK", r#"{"resultSizeEstimate":0}"#),
            ("503 Service Unavailable", "{}"),
        ]);
        let id = "hotkey.1+2@example.test";
        assert_eq!(fake.gmail.find_sent_message(id).await, Ok(true));
        assert_eq!(fake.gmail.find_sent_message(id).await, Ok(false));
        assert_eq!(
            fake.gmail.find_sent_message(id).await,
            Err(ProviderError::Temporary)
        );

        let requests = fake.finish();
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[0].path, "/messages");
        assert_eq!(
            requests[0].query_value("q"),
            Some("rfc822msgid:hotkey.1+2@example.test")
        );
        assert_eq!(requests[0].query_value("includeSpamTrash"), Some("true"));
        assert_eq!(requests[0].query_value("maxResults"), Some("1"));
        // `+` would read as a space if it were not percent-encoded.
        assert!(requests[0].raw_query.contains("%2B"));
    }

    #[tokio::test]
    async fn unsearchable_message_ids_are_rejected_without_a_request() {
        let fake = FakeGmail::start(vec![]);
        for id in [
            "",
            "a b@example.test",
            "a\"b@example.test",
            "a'b@example.test",
            "<a@example.test>",
            "a\r\nb@example.test",
            "a\u{0}b@example.test",
        ] {
            assert_eq!(
                fake.gmail.find_sent_message(id).await,
                Err(ProviderError::Failed)
            );
        }
        assert!(fake.finish().is_empty());
    }
}
