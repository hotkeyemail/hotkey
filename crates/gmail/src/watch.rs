use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hotkey_engine::provider::ProviderError;
use serde::{Deserialize, Serialize};

use crate::Gmail;
use crate::labels::write_error;

const PROJECT_EXTRA_CHARACTERS: &str = "-:.";
const TOPIC_EXTRA_CHARACTERS: &str = "-_.~+%";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchTopic(String);

impl WatchTopic {
    pub fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split('/');
        let shape = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        );
        match shape {
            (Some("projects"), Some(project), Some("topics"), Some(topic), None)
                if is_name(project, PROJECT_EXTRA_CHARACTERS)
                    && is_name(topic, TOPIC_EXTRA_CHARACTERS) =>
            {
                Some(Self(value.to_owned()))
            }
            _ => None,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_name(name: &str, extra: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || extra.contains(character))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watch {
    pub expires_at: SystemTime,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WatchRequest<'a> {
    topic_name: &'a str,
    label_ids: [&'static str; 1],
    label_filter_behavior: &'static str,
}

#[derive(Deserialize)]
struct WatchResponse {
    expiration: String,
}

fn read_expiration(body: &[u8]) -> Option<u64> {
    serde_json::from_slice::<WatchResponse>(body)
        .ok()?
        .expiration
        .parse()
        .ok()
}

impl Gmail {
    /// Registers or renews the account's push notifications for `topic`.
    ///
    /// # Errors
    /// `Temporary` for a failure worth retrying, including a success whose reply
    /// could not be read, `AuthorizationRejected` for credentials Gmail refused and
    /// `Failed` for a request retrying cannot fix, such as a topic Gmail rejects.
    pub async fn start_watch(&self, topic: &WatchTopic) -> Result<Watch, ProviderError> {
        let body = serde_json::to_vec(&WatchRequest {
            topic_name: topic.as_str(),
            label_ids: ["INBOX"],
            label_filter_behavior: "INCLUDE",
        })
        .map_err(|_| ProviderError::Failed)?;
        let expiration = self
            .post("/watch".to_owned(), Some(body), read_expiration)
            .await
            .map_err(write_error)?
            .ok_or(ProviderError::Temporary)?;
        Ok(Watch {
            expires_at: UNIX_EPOCH + Duration::from_millis(expiration),
        })
    }

    /// Ends the account's push notifications.
    ///
    /// # Errors
    /// The same classes as [`Gmail::start_watch`].
    pub async fn stop_watch(&self) -> Result<(), ProviderError> {
        self.post("/stop".to_owned(), None, |_| ())
            .await
            .map_err(write_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeGmail;

    fn topic() -> WatchTopic {
        WatchTopic::parse("projects/hotkey-test/topics/gmail-relay").expect("a valid topic")
    }

    #[test]
    fn topics_must_name_one_project_and_one_topic() {
        for valid in [
            "projects/hotkey-test/topics/gmail-relay",
            "projects/example.com:hotkey/topics/relay_1",
        ] {
            assert!(WatchTopic::parse(valid).is_some(), "{valid:?}");
        }
        for invalid in [
            "",
            "projects//topics/relay",
            "projects/p/topics/",
            "projects/p/topics/a/b",
            "projects/p/subscriptions/relay",
            "topics/relay",
            "projects/p q/topics/relay",
            "projects/p/topics/re lay",
        ] {
            assert_eq!(WatchTopic::parse(invalid), None, "{invalid:?}");
        }
    }

    #[tokio::test]
    async fn starting_a_watch_posts_the_topic_for_the_inbox_and_reports_when_it_expires() {
        let fake = FakeGmail::start(vec![(
            "200 OK",
            r#"{"historyId":"1234","expiration":"1700000000000"}"#,
        )]);
        let watch = fake.gmail.start_watch(&topic()).await.expect("a watch");
        assert_eq!(
            watch.expires_at,
            UNIX_EPOCH + Duration::from_millis(1_700_000_000_000)
        );
        let requests = fake.finish();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "POST");
        assert_eq!(requests[0].path, "/watch");
        assert_eq!(
            requests[0].json_body(),
            serde_json::json!({
                "topicName": "projects/hotkey-test/topics/gmail-relay",
                "labelIds": ["INBOX"],
                "labelFilterBehavior": "INCLUDE"
            })
        );
        assert!(requests[0].header("authorization").is_some());
    }

    #[tokio::test]
    async fn a_reply_without_a_readable_expiry_is_retried_rather_than_trusted() {
        for body in ["", "{}", r#"{"expiration":"soon"}"#, r#"{"expiration":5}"#] {
            let fake = FakeGmail::start(vec![("200 OK", body)]);
            assert_eq!(
                fake.gmail.start_watch(&topic()).await,
                Err(ProviderError::Temporary),
                "{body:?}"
            );
            fake.finish();
        }
    }

    #[tokio::test]
    async fn failures_are_classified_by_whether_retrying_can_help() {
        for (status, expected) in [
            ("400 Bad Request", ProviderError::Failed),
            ("401 Unauthorized", ProviderError::Temporary),
            ("429 Too Many Requests", ProviderError::Temporary),
            ("503 Service Unavailable", ProviderError::Temporary),
        ] {
            let fake = FakeGmail::start(vec![(status, "{}")]);
            assert_eq!(
                fake.gmail.start_watch(&topic()).await,
                Err(expected),
                "{status}"
            );
            fake.finish();
        }
    }

    #[tokio::test]
    async fn a_rejected_token_is_invalidated_and_a_missing_one_is_temporary() {
        let rejected = FakeGmail::start(vec![("401 Unauthorized", "{}")]);
        assert!(rejected.gmail.start_watch(&topic()).await.is_err());
        assert_eq!(rejected.token.invalidations(), 1);
        rejected.finish();

        let without_token = FakeGmail::start_without_token();
        assert_eq!(
            without_token.gmail.start_watch(&topic()).await,
            Err(ProviderError::Temporary)
        );
        assert!(without_token.finish().is_empty(), "nothing was sent");
    }

    #[tokio::test]
    async fn stopping_a_watch_posts_an_empty_request() {
        let fake = FakeGmail::start(vec![("204 No Content", "")]);
        assert_eq!(fake.gmail.stop_watch().await, Ok(()));
        let requests = fake.finish();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "POST");
        assert_eq!(requests[0].path, "/stop");
        assert!(requests[0].body.is_empty());
    }

    #[tokio::test]
    async fn a_watch_that_may_have_been_sent_is_reported_as_temporary() {
        let fake = FakeGmail::start_disconnecting();
        assert_eq!(
            fake.gmail.start_watch(&topic()).await,
            Err(ProviderError::Temporary)
        );
        fake.finish();
    }
}
