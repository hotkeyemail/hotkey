//! Pushes the engine's queued organizing changes to Gmail labels.
//!
//! Every request used here (`modify`, `trash`, `untrash`) sets a final state
//! rather than toggling one, so replaying a batch after a lost reply is harmless.
use std::collections::BTreeMap;

use hotkey_engine::provider::{ApplyResult, ProviderError, RemoteDelta, RemoteOperation};
use serde::Serialize;

use crate::{Gmail, SCOPE, TRASH_LABEL, UNREAD_LABEL, http::RequestFailure, message_path};

/// The net effect of a batch on one message's labels.
#[derive(Debug, Default, PartialEq, Eq)]
struct LabelEdit<'a> {
    add: Vec<&'a str>,
    remove: Vec<&'a str>,
    /// `Some(true)` moves the message to Trash, `Some(false)` restores it.
    trash: Option<bool>,
}

impl<'a> LabelEdit<'a> {
    fn from_deltas(deltas: &'a [RemoteDelta]) -> Self {
        // Gmail rejects a label named in both lists, so the last delta for a label wins.
        let mut wanted_labels: BTreeMap<&str, bool> = BTreeMap::new();
        let mut trash = None;
        for delta in deltas {
            let (label, present) = match delta {
                RemoteDelta::AddMailbox(label) => (label.as_str(), true),
                RemoteDelta::RemoveMailbox(label) => (label.as_str(), false),
                RemoteDelta::SetUnread(unread) => (UNREAD_LABEL, *unread),
            };
            // Gmail does not accept TRASH through modify; it has dedicated calls.
            if label == TRASH_LABEL {
                trash = Some(present);
            } else {
                wanted_labels.insert(label, present);
            }
        }

        let mut edit = Self {
            trash,
            ..Self::default()
        };
        for (label, present) in wanted_labels {
            if present {
                edit.add.push(label);
            } else {
                edit.remove.push(label);
            }
        }
        edit
    }

    fn changes_labels(&self) -> bool {
        !self.add.is_empty() || !self.remove.is_empty()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModifyRequest<'a> {
    add_label_ids: &'a [&'a str],
    remove_label_ids: &'a [&'a str],
}

impl Gmail {
    /// Applies one batch to every Gmail copy of the message.
    ///
    /// Stops at the first request that does not succeed. A 404 makes the batch
    /// obsolete, a request Gmail refuses (such as an unknown label) rejects it, and
    /// temporary or authorization problems are returned as errors so the engine
    /// retries the whole batch later. Requests that succeeded before a rejection
    /// stay applied; the next synchronization reports the message's real labels.
    pub(crate) async fn apply_operation(
        &self,
        operation: &RemoteOperation,
    ) -> Result<ApplyResult, ProviderError> {
        // Validate every location first so a malformed batch changes nothing.
        let mut message_paths = Vec::with_capacity(operation.locations.len());
        for location in &operation.locations {
            if location.scope != SCOPE {
                return Ok(ApplyResult::Rejected);
            }
            let Ok(path) = message_path(&location.reference) else {
                return Ok(ApplyResult::Rejected);
            };
            message_paths.push(path);
        }
        if message_paths.is_empty() {
            return Ok(ApplyResult::Rejected);
        }

        let edit = LabelEdit::from_deltas(&operation.deltas);
        for path in &message_paths {
            match self.apply_to_message(path, &edit).await {
                Ok(()) => {}
                Err(ProviderError::MessageMissing) => return Ok(ApplyResult::Obsolete),
                Err(ProviderError::Failed) => return Ok(ApplyResult::Rejected),
                Err(error) => return Err(error),
            }
        }
        Ok(ApplyResult::Applied)
    }

    /// Label edits go first: if moving to or from Trash then fails, the message has
    /// not changed folders yet, and the retried batch replays both calls.
    async fn apply_to_message(
        &self,
        message_path: &str,
        edit: &LabelEdit<'_>,
    ) -> Result<(), ProviderError> {
        if edit.changes_labels() {
            let request = ModifyRequest {
                add_label_ids: &edit.add,
                remove_label_ids: &edit.remove,
            };
            let body = serde_json::to_vec(&request).map_err(|_| ProviderError::Failed)?;
            self.post_change(format!("{message_path}/modify"), Some(body))
                .await?;
        }
        match edit.trash {
            Some(true) => {
                self.post_change(format!("{message_path}/trash"), None)
                    .await
            }
            Some(false) => {
                self.post_change(format!("{message_path}/untrash"), None)
                    .await
            }
            None => Ok(()),
        }
    }

    /// Posts one state change. A 404 means the message no longer exists.
    async fn post_change(
        &self,
        path: String,
        json_body: Option<Vec<u8>>,
    ) -> Result<(), ProviderError> {
        match self.post(path, json_body, |_| ()).await {
            // The change is made even when the echoed message cannot be read.
            Ok(()) | Err(RequestFailure::UnreadableSuccess) => Ok(()),
            Err(failure) => Err(failure.into_provider_error(ProviderError::MessageMissing)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeGmail;
    use hotkey_engine::RemoteLocation;
    use serde_json::json;

    fn operation(reference: &str, deltas: Vec<RemoteDelta>) -> RemoteOperation {
        RemoteOperation {
            locations: vec![RemoteLocation {
                scope: SCOPE.to_owned(),
                reference: reference.to_owned(),
            }],
            deltas,
        }
    }

    const MESSAGE: &str = r#"{"id":"abc"}"#;

    #[test]
    fn later_deltas_override_earlier_ones_for_the_same_label() {
        let deltas = vec![
            RemoteDelta::AddMailbox("Label_1".into()),
            RemoteDelta::SetUnread(true),
            RemoteDelta::RemoveMailbox("Label_1".into()),
            RemoteDelta::SetUnread(false),
            RemoteDelta::AddMailbox("TRASH".into()),
            RemoteDelta::RemoveMailbox("TRASH".into()),
        ];
        let edit = LabelEdit::from_deltas(&deltas);
        assert_eq!(
            edit,
            LabelEdit {
                add: vec![],
                remove: vec!["Label_1", "UNREAD"],
                trash: Some(false),
            }
        );
    }

    #[tokio::test]
    async fn label_and_read_state_changes_become_one_modify_request() {
        let fake = FakeGmail::start(vec![("200 OK", MESSAGE), ("200 OK", MESSAGE)]);
        let archive_and_read = operation(
            "abc",
            vec![
                RemoteDelta::AddMailbox("Label_1".into()),
                RemoteDelta::RemoveMailbox("INBOX".into()),
                RemoteDelta::SetUnread(false),
            ],
        );
        let star_and_unread = operation(
            "abc",
            vec![
                RemoteDelta::AddMailbox("STARRED".into()),
                RemoteDelta::SetUnread(true),
            ],
        );
        assert_eq!(
            fake.gmail.apply_operation(&archive_and_read).await,
            Ok(ApplyResult::Applied)
        );
        assert_eq!(
            fake.gmail.apply_operation(&star_and_unread).await,
            Ok(ApplyResult::Applied)
        );

        let requests = fake.finish();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].method, "POST");
        assert_eq!(requests[0].path, "/messages/abc/modify");
        assert!(
            requests[0]
                .header("content-type")
                .is_some_and(|value| value.starts_with("application/json"))
        );
        assert_eq!(
            requests[0].json_body(),
            json!({"addLabelIds": ["Label_1"], "removeLabelIds": ["INBOX", "UNREAD"]})
        );
        assert_eq!(
            requests[1].json_body(),
            json!({"addLabelIds": ["STARRED", "UNREAD"], "removeLabelIds": []})
        );
    }

    #[tokio::test]
    async fn spam_and_not_spam_are_label_edits_through_modify() {
        let fake = FakeGmail::start(vec![("200 OK", MESSAGE), ("200 OK", MESSAGE)]);
        let to_spam = operation(
            "abc",
            vec![
                RemoteDelta::RemoveMailbox("INBOX".into()),
                RemoteDelta::AddMailbox("SPAM".into()),
            ],
        );
        let not_spam = operation(
            "abc",
            vec![
                RemoteDelta::RemoveMailbox("SPAM".into()),
                RemoteDelta::AddMailbox("INBOX".into()),
            ],
        );
        assert_eq!(
            fake.gmail.apply_operation(&to_spam).await,
            Ok(ApplyResult::Applied)
        );
        assert_eq!(
            fake.gmail.apply_operation(&not_spam).await,
            Ok(ApplyResult::Applied)
        );

        let requests = fake.finish();
        assert_eq!(requests.len(), 2);
        assert_eq!(
            requests[0].json_body(),
            json!({"addLabelIds": ["SPAM"], "removeLabelIds": ["INBOX"]})
        );
        assert_eq!(
            requests[1].json_body(),
            json!({"addLabelIds": ["INBOX"], "removeLabelIds": ["SPAM"]})
        );
    }

    #[tokio::test]
    async fn trash_uses_dedicated_calls_after_label_edits() {
        let fake = FakeGmail::start(vec![
            ("200 OK", MESSAGE),
            ("200 OK", MESSAGE),
            ("200 OK", MESSAGE),
        ]);
        let move_to_trash = operation(
            "abc",
            vec![
                RemoteDelta::RemoveMailbox("INBOX".into()),
                RemoteDelta::AddMailbox("TRASH".into()),
            ],
        );
        let restore = operation("abc", vec![RemoteDelta::RemoveMailbox("TRASH".into())]);
        assert_eq!(
            fake.gmail.apply_operation(&move_to_trash).await,
            Ok(ApplyResult::Applied)
        );
        assert_eq!(
            fake.gmail.apply_operation(&restore).await,
            Ok(ApplyResult::Applied)
        );

        let requests = fake.finish();
        let calls: Vec<_> = requests
            .iter()
            .map(|request| (request.method.as_str(), request.path.as_str()))
            .collect();
        assert_eq!(
            calls,
            [
                ("POST", "/messages/abc/modify"),
                ("POST", "/messages/abc/trash"),
                // Restoring alone changes no other label, so modify is skipped.
                ("POST", "/messages/abc/untrash"),
            ]
        );
        assert_eq!(
            requests[0].json_body(),
            json!({"addLabelIds": [], "removeLabelIds": ["INBOX"]})
        );
        assert!(requests[1].body.is_empty());
        assert_eq!(requests[1].header("content-length"), Some("0"));
    }

    #[tokio::test]
    async fn statuses_decide_whether_the_batch_is_obsolete_rejected_or_retried() {
        let fake = FakeGmail::start(vec![
            ("404 Not Found", "{}"),
            ("400 Bad Request", "{}"),
            ("503 Service Unavailable", "{}"),
            ("401 Unauthorized", "{}"),
            (
                "403 Forbidden",
                r#"{"error":{"errors":[{"reason":"insufficientPermissions"}]}}"#,
            ),
            (
                "403 Forbidden",
                r#"{"error":{"errors":[{"reason":"rateLimitExceeded"}]}}"#,
            ),
        ]);
        // The 404 stops the batch: Trash is not attempted for a missing message.
        let trash_and_read = operation(
            "abc",
            vec![
                RemoteDelta::SetUnread(false),
                RemoteDelta::AddMailbox("TRASH".into()),
            ],
        );
        let unknown_label = operation("abc", vec![RemoteDelta::AddMailbox("Label_9".into())]);
        let read = operation("abc", vec![RemoteDelta::SetUnread(false)]);

        assert_eq!(
            fake.gmail.apply_operation(&trash_and_read).await,
            Ok(ApplyResult::Obsolete)
        );
        assert_eq!(
            fake.gmail.apply_operation(&unknown_label).await,
            Ok(ApplyResult::Rejected)
        );
        assert_eq!(
            fake.gmail.apply_operation(&read).await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(
            fake.gmail.apply_operation(&read).await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(
            fake.gmail.apply_operation(&read).await,
            Err(ProviderError::AuthorizationRejected)
        );
        assert_eq!(
            fake.gmail.apply_operation(&read).await,
            Err(ProviderError::Temporary)
        );

        let token = std::sync::Arc::clone(&fake.token);
        let requests = fake.finish();
        assert_eq!(requests.len(), 6);
        assert_eq!(token.invalidations(), 1);
    }

    #[tokio::test]
    async fn malformed_locations_are_rejected_without_a_request() {
        let fake = FakeGmail::start(vec![]);
        let unsafe_reference = operation("../labels", vec![RemoteDelta::SetUnread(false)]);
        let mut other_scope = operation("abc", vec![RemoteDelta::SetUnread(false)]);
        other_scope.locations[0].scope = "INBOX".into();
        let nowhere = RemoteOperation {
            locations: vec![],
            deltas: vec![RemoteDelta::SetUnread(false)],
        };
        for rejected in [unsafe_reference, other_scope, nowhere] {
            assert_eq!(
                fake.gmail.apply_operation(&rejected).await,
                Ok(ApplyResult::Rejected)
            );
        }
        assert!(fake.finish().is_empty());
    }
}
