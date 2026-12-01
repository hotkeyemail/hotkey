//! Creates, renames and deletes the account's own labels (`users.labels`).
//!
//! Deleting a label never deletes mail: Gmail removes the label from the messages
//! that carried it. Only user labels can be changed; their IDs look like
//! `Label_123`, unlike the system labels (`INBOX`, `CATEGORY_PROMOTIONS`, ...),
//! which Gmail would refuse to change anyway.
use hotkey_engine::provider::{ProviderError, RemoteMailbox};
use serde::{Deserialize, Serialize};

use crate::{Gmail, http::RequestFailure};

/// The prefix of every user label ID.
const USER_LABEL_PREFIX: &str = "Label_";
const MAX_LABEL_ID_LENGTH: usize = 64;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LabelRequest<'a> {
    name: &'a str,
    /// Labels created here are shown in both the label list and the message list,
    /// as Gmail's own web client creates them.
    #[serde(skip_serializing_if = "Option::is_none")]
    label_list_visibility: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_list_visibility: Option<&'a str>,
}

#[derive(Deserialize)]
struct LabelResource {
    id: String,
    name: String,
}

pub(super) fn is_user_label_id(reference: &str) -> bool {
    reference.len() <= MAX_LABEL_ID_LENGTH
        && reference.starts_with(USER_LABEL_PREFIX)
        && reference
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub(super) fn label_path(reference: &str) -> Result<String, ProviderError> {
    if !is_user_label_id(reference) {
        return Err(ProviderError::Failed);
    }
    Ok(format!("/labels/{reference}"))
}

/// A write that did not reach Gmail is temporary. A 409 (name taken) or 400
/// (invalid name) is a refusal that retrying unchanged cannot fix.
fn write_error(failure: RequestFailure) -> ProviderError {
    match failure {
        RequestFailure::NotSent(_) => ProviderError::Temporary,
        other => other.into_provider_error(ProviderError::Failed),
    }
}

impl Gmail {
    pub(crate) async fn create_remote_label(
        &self,
        name: &str,
    ) -> Result<RemoteMailbox, ProviderError> {
        let request = LabelRequest {
            name,
            label_list_visibility: Some("labelShow"),
            message_list_visibility: Some("show"),
        };
        let body = serde_json::to_vec(&request).map_err(|_| ProviderError::Failed)?;
        let created = self
            .post("/labels".to_owned(), Some(body), |body| {
                serde_json::from_slice::<LabelResource>(body).ok()
            })
            .await
            .map_err(write_error)?;
        // A reply that cannot be read leaves a label that may exist; the next
        // synchronization lists it, so report the uncertainty rather than guess.
        let created = created.ok_or(ProviderError::Temporary)?;
        if !is_user_label_id(&created.id) {
            return Err(ProviderError::Failed);
        }
        Ok(RemoteMailbox {
            reference: created.id,
            name: created.name,
            role: None,
            ..RemoteMailbox::default()
        })
    }

    pub(crate) async fn rename_remote_label(
        &self,
        reference: &str,
        name: &str,
    ) -> Result<RemoteMailbox, ProviderError> {
        let path = label_path(reference)?;
        let request = LabelRequest {
            name,
            label_list_visibility: None,
            message_list_visibility: None,
        };
        let body = serde_json::to_vec(&request).map_err(|_| ProviderError::Failed)?;
        // Patching a name to itself succeeds, so a repeated rename is harmless.
        match self.patch(path, body, |_| ()).await {
            Ok(()) | Err(RequestFailure::UnreadableSuccess) => Ok(RemoteMailbox {
                reference: reference.to_owned(),
                name: name.to_owned(),
                role: None,
                ..RemoteMailbox::default()
            }),
            Err(failure) => Err(write_error(failure)),
        }
    }

    pub(crate) async fn delete_remote_label(&self, reference: &str) -> Result<(), ProviderError> {
        let path = label_path(reference)?;
        match self.delete(path, |_| ()).await {
            Ok(()) | Err(RequestFailure::NotFound | RequestFailure::UnreadableSuccess) => Ok(()),
            Err(failure) => Err(write_error(failure)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeGmail;
    use serde_json::json;

    #[tokio::test]
    async fn creating_a_label_posts_its_name_and_returns_gmails_reference() {
        let fake = FakeGmail::start(vec![("200 OK", r#"{"id":"Label_7","name":"Receipts"}"#)]);

        let created = fake.gmail.create_remote_label("Receipts").await;

        assert_eq!(
            created,
            Ok(RemoteMailbox {
                reference: "Label_7".into(),
                name: "Receipts".into(),
                role: None,
                ..RemoteMailbox::default()
            })
        );
        let requests = fake.finish();
        assert_eq!(requests[0].method, "POST");
        assert_eq!(requests[0].path, "/labels");
        assert_eq!(
            requests[0].json_body(),
            json!({
                "name": "Receipts",
                "labelListVisibility": "labelShow",
                "messageListVisibility": "show",
            })
        );
    }

    #[tokio::test]
    async fn a_taken_or_invalid_name_is_a_refusal_not_a_retry() {
        let fake = FakeGmail::start(vec![
            ("409 Conflict", r#"{"error":{"code":409}}"#),
            ("400 Bad Request", "{}"),
            ("503 Service Unavailable", "{}"),
        ]);
        assert_eq!(
            fake.gmail.create_remote_label("Taken").await,
            Err(ProviderError::Failed)
        );
        assert_eq!(
            fake.gmail.create_remote_label("???").await,
            Err(ProviderError::Failed)
        );
        assert_eq!(
            fake.gmail.create_remote_label("Later").await,
            Err(ProviderError::Temporary)
        );
        fake.finish();
    }

    #[tokio::test]
    async fn without_a_token_nothing_is_sent() {
        let fake = FakeGmail::start_without_token();
        assert_eq!(
            fake.gmail.create_remote_label("Receipts").await,
            Err(ProviderError::Temporary)
        );
        assert!(fake.finish().is_empty());
    }

    #[tokio::test]
    async fn renaming_patches_only_the_name() {
        let fake = FakeGmail::start(vec![("200 OK", r#"{"id":"Label_7","name":"Bills"}"#)]);

        assert_eq!(
            fake.gmail.rename_remote_label("Label_7", "Bills").await,
            Ok(RemoteMailbox {
                reference: "Label_7".to_owned(),
                name: "Bills".to_owned(),
                ..RemoteMailbox::default()
            })
        );

        let requests = fake.finish();
        assert_eq!(requests[0].method, "PATCH");
        assert_eq!(requests[0].path, "/labels/Label_7");
        assert_eq!(requests[0].json_body(), json!({"name": "Bills"}));
    }

    #[tokio::test]
    async fn deleting_a_label_that_is_already_gone_succeeds() {
        let fake = FakeGmail::start(vec![
            ("204 No Content", ""),
            ("404 Not Found", r#"{"error":{"code":404}}"#),
        ]);
        assert_eq!(fake.gmail.delete_remote_label("Label_7").await, Ok(()));
        assert_eq!(fake.gmail.delete_remote_label("Label_7").await, Ok(()));

        let requests = fake.finish();
        assert_eq!(requests[0].method, "DELETE");
        assert_eq!(requests[0].path, "/labels/Label_7");
    }

    #[tokio::test]
    async fn only_user_labels_are_sent_to_gmail() {
        let fake = FakeGmail::start(Vec::new());
        for reference in ["INBOX", "CATEGORY_PROMOTIONS", "Label_1/../x", ""] {
            assert_eq!(
                fake.gmail.rename_remote_label(reference, "x").await,
                Err(ProviderError::Failed),
                "{reference}"
            );
            assert_eq!(
                fake.gmail.delete_remote_label(reference).await,
                Err(ProviderError::Failed),
                "{reference}"
            );
        }
        assert!(fake.finish().is_empty());
    }
}
