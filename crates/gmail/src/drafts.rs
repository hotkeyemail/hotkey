//! Stores drafts on Gmail (`users.drafts`) so they follow the account across
//! devices and clients.
//!
//! Saving a draft is safe to repeat: the worst outcome of an unknown result is a
//! duplicate draft, which the engine finds by `Message-ID` before creating
//! another. Even so, this module never retries by itself.
use base64::{
    Engine as _,
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
};
use hotkey_engine::provider::{
    DraftSave, DraftSaveOutcome, ProviderError, RemoteDraft, RemoteDraftContent,
};
use serde::{Deserialize, Serialize};

use crate::{Gmail, http::RequestFailure, is_gmail_id, send::SendRequest};

/// Gmail's largest page of drafts.
const PAGE_SIZE: &str = "100";

/// A mailbox with more drafts than this many pages is treated as a failure
/// rather than listed forever: 50 pages of 100 are 5,000 drafts.
const MAX_LIST_PAGES: usize = 50;

/// Draft IDs look like `r-1234567890123456789`, unlike the hexadecimal message
/// IDs. The longest accepted ID is generous; the limit only bounds the URL.
const MAX_DRAFT_ID_LENGTH: usize = 128;

#[derive(Serialize)]
struct DraftRequest {
    message: SendRequest,
}

#[derive(Deserialize)]
struct DraftResource {
    id: String,
    message: DraftMessage,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DraftMessage {
    id: String,
    thread_id: Option<String>,
    /// Present only for `format=raw`.
    raw: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DraftList {
    #[serde(default)]
    drafts: Vec<DraftResource>,
    next_page_token: Option<String>,
}

impl DraftResource {
    /// The draft's identity and revision, or `None` when either does not look
    /// like a Gmail ID. They are stored and used in URL paths, so they must.
    fn remote_draft(&self) -> Option<RemoteDraft> {
        if !is_draft_id(&self.id) || !is_gmail_id(&self.message.id) {
            return None;
        }
        Some(RemoteDraft {
            reference: self.id.clone(),
            revision: self.message.id.clone(),
        })
    }
}

impl Gmail {
    /// Creates a draft with `drafts.create`, or replaces one with `drafts.update`.
    pub(crate) async fn save_remote_draft(
        &self,
        draft: DraftSave<'_>,
    ) -> Result<DraftSaveOutcome, ProviderError> {
        let thread_is_valid = draft.thread.is_none_or(is_gmail_id);
        let replaced_draft_is_valid = draft.replaces.is_none_or(is_draft_id);
        if !thread_is_valid || !replaced_draft_is_valid {
            return Err(ProviderError::Failed);
        }
        let body = encode_draft_request(draft).await?;
        let read_draft = |response: &[u8]| {
            serde_json::from_slice::<DraftResource>(response)
                .ok()
                .and_then(|resource| resource.remote_draft())
        };
        let response = match draft.replaces {
            Some(existing) => self.put(draft_path(existing), body, read_draft).await,
            None => {
                self.post("/drafts".to_owned(), Some(body), read_draft)
                    .await
            }
        };
        match response {
            // The draft may well have been stored, but the engine cannot refer to
            // it without its IDs. A temporary error makes it look the draft up.
            Ok(None) | Err(RequestFailure::UnreadableSuccess) => Err(ProviderError::Temporary),
            Ok(Some(saved)) => Ok(DraftSaveOutcome::Saved(saved)),
            Err(RequestFailure::NotFound) if draft.replaces.is_some() => Ok(DraftSaveOutcome::Gone),
            Err(failure) => Err(write_error(failure)),
        }
    }

    /// Deletes a draft with `drafts.delete`. A draft that is already gone is a success.
    pub(crate) async fn delete_remote_draft(&self, reference: &str) -> Result<(), ProviderError> {
        if !is_draft_id(reference) {
            return Err(ProviderError::Failed);
        }
        match self.delete(draft_path(reference), |_| ()).await {
            Ok(()) | Err(RequestFailure::NotFound) => Ok(()),
            Err(failure) => Err(write_error(failure)),
        }
    }

    /// Every draft in the account. `drafts.list` returns only IDs, which is all the
    /// engine needs to notice changes.
    pub(crate) async fn list_remote_drafts(&self) -> Result<Vec<RemoteDraft>, ProviderError> {
        let mut drafts = Vec::new();
        let mut page_token: Option<String> = None;
        for _ in 0..MAX_LIST_PAGES {
            let mut query = vec![("maxResults", PAGE_SIZE.to_owned())];
            if let Some(token) = page_token.take() {
                query.push(("pageToken", token));
            }
            let page: DraftList = self
                .get("/drafts".to_owned(), query, ProviderError::Failed)
                .await
                .map_err(restart_listing_on_expired_page)?;
            for resource in &page.drafts {
                drafts.push(resource.remote_draft().ok_or(ProviderError::Failed)?);
            }
            match page.next_page_token {
                Some(token) if !token.is_empty() => page_token = Some(token),
                _ => return Ok(drafts),
            }
        }
        Err(ProviderError::Failed)
    }

    /// Reads one draft with `drafts.get`, or `None` when it no longer exists.
    pub(crate) async fn read_remote_draft(
        &self,
        reference: &str,
    ) -> Result<Option<RemoteDraftContent>, ProviderError> {
        if !is_draft_id(reference) {
            return Err(ProviderError::Failed);
        }
        let resource: Result<DraftResource, ProviderError> = self
            .get(
                draft_path(reference),
                vec![("format", "raw".to_owned())],
                ProviderError::MessageMissing,
            )
            .await;
        let resource = match resource {
            Ok(resource) => resource,
            Err(ProviderError::MessageMissing) => return Ok(None),
            Err(error) => return Err(error),
        };
        if resource.id != reference {
            return Err(ProviderError::Failed);
        }
        decode_draft(resource).await.map(Some)
    }
}

/// Draft IDs are not hexadecimal like message IDs. Accepting only letters, digits,
/// `-` and `_` keeps an ID from changing the URL path it is placed in.
fn is_draft_id(reference: &str) -> bool {
    !reference.is_empty()
        && reference.len() <= MAX_DRAFT_ID_LENGTH
        && reference
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn draft_path(reference: &str) -> String {
    format!("/drafts/{reference}")
}

/// Encodes the request on a blocking thread, since a draft with attachments can be
/// tens of megabytes.
async fn encode_draft_request(draft: DraftSave<'_>) -> Result<Vec<u8>, ProviderError> {
    let raw = draft.raw.to_vec();
    let thread_id = draft.thread.map(str::to_owned);
    tokio::task::spawn_blocking(move || {
        let request = DraftRequest {
            message: SendRequest {
                raw: URL_SAFE_NO_PAD.encode(raw),
                thread_id,
            },
        };
        serde_json::to_vec(&request).map_err(|_| ProviderError::Failed)
    })
    .await
    .map_err(|_| ProviderError::Temporary)?
}

/// Decodes the raw message on a blocking thread. It can be as large as the
/// response limit.
async fn decode_draft(resource: DraftResource) -> Result<RemoteDraftContent, ProviderError> {
    let draft = resource.remote_draft().ok_or(ProviderError::Failed)?;
    let encoded = resource.message.raw.ok_or(ProviderError::Failed)?;
    let thread = resource.message.thread_id.filter(|id| is_gmail_id(id));
    let raw = tokio::task::spawn_blocking(move || {
        URL_SAFE_NO_PAD
            .decode(&encoded)
            .or_else(|_| URL_SAFE.decode(&encoded))
            .map_err(|_| ProviderError::Failed)
    })
    .await
    .map_err(|_| ProviderError::Temporary)??;
    Ok(RemoteDraftContent { draft, raw, thread })
}

/// What a failed draft write or delete means to the engine. A rejected token or
/// a missing token proves nothing was stored, so both are simply retried later
/// once authorization is fixed.
fn write_error(failure: RequestFailure) -> ProviderError {
    match failure {
        RequestFailure::NotSent(_) => ProviderError::Temporary,
        other => other.into_provider_error(ProviderError::Failed),
    }
}

/// A rejected page token cannot be continued, but listing again from the start
/// works, so the failure is temporary.
fn restart_listing_on_expired_page(error: ProviderError) -> ProviderError {
    match error {
        ProviderError::PageExpired => ProviderError::Temporary,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeGmail;
    use serde_json::json;

    // Encodes with `-` and `_` and needs padding in standard base64, so a mix-up of
    // alphabets or padding shows.
    const RAW: &[u8] = b"Subject: Hello\r\n\r\nBody: \xfb\xef\xff!";

    fn draft<'a>(replaces: Option<&'a str>, thread: Option<&'a str>) -> DraftSave<'a> {
        DraftSave {
            raw: RAW,
            thread,
            replaces,
        }
    }

    fn remote(reference: &str, revision: &str) -> RemoteDraft {
        RemoteDraft {
            reference: reference.to_owned(),
            revision: revision.to_owned(),
        }
    }

    #[tokio::test]
    async fn creates_a_draft_with_the_raw_message_and_its_thread_only_when_given() {
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"id":"r-123","message":{"id":"18c1f","threadId":"18c0e"}}"#,
            ),
            ("200 OK", r#"{"id":"r-456","message":{"id":"18c2a"}}"#),
        ]);
        assert_eq!(
            fake.gmail
                .save_remote_draft(draft(None, Some("18c0e")))
                .await,
            Ok(DraftSaveOutcome::Saved(remote("r-123", "18c1f")))
        );
        assert_eq!(
            fake.gmail.save_remote_draft(draft(None, None)).await,
            Ok(DraftSaveOutcome::Saved(remote("r-456", "18c2a")))
        );

        let requests = fake.finish();
        assert_eq!(requests[0].method, "POST");
        assert_eq!(requests[0].path, "/drafts");
        let encoded = URL_SAFE_NO_PAD.encode(RAW);
        assert!(encoded.contains('-') && encoded.contains('_') && !encoded.contains('='));
        assert_eq!(
            requests[0].json_body(),
            json!({"message": {"raw": encoded, "threadId": "18c0e"}})
        );
        assert_eq!(requests[0].header("content-type"), Some("application/json"));
        assert_eq!(
            requests[1].json_body(),
            json!({"message": {"raw": encoded}})
        );
    }

    #[tokio::test]
    async fn updates_a_draft_in_place_and_reports_its_new_revision() {
        let fake = FakeGmail::start(vec![(
            "200 OK",
            r#"{"id":"r-123","message":{"id":"18c9d","threadId":"18c0e"}}"#,
        )]);
        assert_eq!(
            fake.gmail
                .save_remote_draft(draft(Some("r-123"), Some("18c0e")))
                .await,
            Ok(DraftSaveOutcome::Saved(remote("r-123", "18c9d")))
        );

        let requests = fake.finish();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "PUT");
        assert_eq!(requests[0].path, "/drafts/r-123");
        assert_eq!(
            requests[0].json_body(),
            json!({"message": {"raw": URL_SAFE_NO_PAD.encode(RAW), "threadId": "18c0e"}})
        );
    }

    #[tokio::test]
    async fn updating_a_draft_that_is_gone_reports_gone() {
        let fake = FakeGmail::start(vec![("404 Not Found", r#"{"error":{"code":404}}"#)]);
        assert_eq!(
            fake.gmail
                .save_remote_draft(draft(Some("r-123"), None))
                .await,
            Ok(DraftSaveOutcome::Gone)
        );
        assert_eq!(fake.finish().len(), 1);
    }

    #[tokio::test]
    async fn statuses_of_a_save_map_to_typed_errors() {
        let fake = FakeGmail::start(vec![
            ("404 Not Found", "{}"),
            ("400 Bad Request", "{}"),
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
            (
                "403 Forbidden",
                r#"{"error":{"errors":[{"reason":"other"}]}}"#,
            ),
            ("429 Too Many Requests", "{}"),
            ("503 Service Unavailable", "{}"),
            ("200 OK", "not json"),
            ("200 OK", r#"{"id":"../labels","message":{"id":"18c1f"}}"#),
        ]);
        let expected = [
            // Creating cannot find a draft to replace, so a 404 is unexpected.
            Err(ProviderError::Failed),
            Err(ProviderError::Failed),
            Err(ProviderError::Failed),
            Err(ProviderError::Temporary),
            Err(ProviderError::AuthorizationRejected),
            Err(ProviderError::Temporary),
            Err(ProviderError::Failed),
            Err(ProviderError::Temporary),
            Err(ProviderError::Temporary),
            // The draft may have been stored, so the engine must look for it.
            Err(ProviderError::Temporary),
            Err(ProviderError::Temporary),
        ];
        for outcome in expected {
            assert_eq!(
                fake.gmail.save_remote_draft(draft(None, None)).await,
                outcome
            );
        }

        let token = std::sync::Arc::clone(&fake.token);
        assert_eq!(fake.finish().len(), 11, "every attempt is a single request");
        assert_eq!(token.invalidations(), 1);
    }

    #[tokio::test]
    async fn a_dropped_connection_or_missing_token_is_temporary() {
        let fake = FakeGmail::start_disconnecting();
        assert_eq!(
            fake.gmail.save_remote_draft(draft(None, None)).await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(fake.finish().len(), 1, "the adapter never retries a save");

        let fake = FakeGmail::start_without_token();
        assert_eq!(
            fake.gmail.save_remote_draft(draft(None, None)).await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(
            fake.gmail.delete_remote_draft("r-123").await,
            Err(ProviderError::Temporary)
        );
        assert!(fake.finish().is_empty());
    }

    #[tokio::test]
    async fn deleting_succeeds_for_an_empty_204_and_for_a_draft_already_gone() {
        let fake = FakeGmail::start(vec![
            ("204 No Content", ""),
            ("404 Not Found", r#"{"error":{"code":404}}"#),
        ]);
        assert_eq!(fake.gmail.delete_remote_draft("r-123").await, Ok(()));
        assert_eq!(fake.gmail.delete_remote_draft("r-123").await, Ok(()));

        let requests = fake.finish();
        assert_eq!(requests[0].method, "DELETE");
        assert_eq!(requests[0].path, "/drafts/r-123");
        assert!(requests[0].body.is_empty());
    }

    #[tokio::test]
    async fn statuses_of_a_delete_map_to_typed_errors() {
        let fake = FakeGmail::start(vec![
            ("400 Bad Request", "{}"),
            ("401 Unauthorized", "{}"),
            (
                "403 Forbidden",
                r#"{"error":{"details":[{"reason":"ACCESS_TOKEN_SCOPE_INSUFFICIENT"}]}}"#,
            ),
            ("429 Too Many Requests", "{}"),
            ("500 Internal Server Error", "{}"),
        ]);
        let expected = [
            Err(ProviderError::Failed),
            Err(ProviderError::Temporary),
            Err(ProviderError::AuthorizationRejected),
            Err(ProviderError::Temporary),
            Err(ProviderError::Temporary),
        ];
        for outcome in expected {
            assert_eq!(fake.gmail.delete_remote_draft("r-123").await, outcome);
        }
        assert_eq!(fake.finish().len(), 5);
    }

    #[tokio::test]
    async fn lists_every_page_of_drafts() {
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"drafts":[{"id":"r-1","message":{"id":"18c01","threadId":"18c00"}},
                    {"id":"r-2","message":{"id":"18c02","threadId":"18c00"}}],
                    "nextPageToken":"page-two","resultSizeEstimate":3}"#,
            ),
            (
                "200 OK",
                r#"{"drafts":[{"id":"r-3","message":{"id":"18c03"}}]}"#,
            ),
        ]);
        assert_eq!(
            fake.gmail.list_remote_drafts().await,
            Ok(vec![
                remote("r-1", "18c01"),
                remote("r-2", "18c02"),
                remote("r-3", "18c03"),
            ])
        );

        let requests = fake.finish();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[0].path, "/drafts");
        assert_eq!(requests[0].query_value("maxResults"), Some("100"));
        assert_eq!(requests[0].query_value("pageToken"), None);
        assert_eq!(requests[1].query_value("maxResults"), Some("100"));
        assert_eq!(requests[1].query_value("pageToken"), Some("page-two"));
    }

    #[tokio::test]
    async fn an_account_without_drafts_lists_nothing() {
        let fake = FakeGmail::start(vec![("200 OK", r#"{"resultSizeEstimate":0}"#)]);
        assert_eq!(fake.gmail.list_remote_drafts().await, Ok(vec![]));
        assert_eq!(fake.finish().len(), 1);
    }

    #[tokio::test]
    async fn listing_stops_with_an_error_after_the_page_limit() {
        let endless_page = (
            "200 OK",
            r#"{"drafts":[{"id":"r-1","message":{"id":"18c01"}}],"nextPageToken":"more"}"#,
        );
        let fake = FakeGmail::start(vec![endless_page; MAX_LIST_PAGES]);
        assert_eq!(
            fake.gmail.list_remote_drafts().await,
            Err(ProviderError::Failed)
        );
        assert_eq!(
            fake.finish().len(),
            MAX_LIST_PAGES,
            "no request beyond the page limit"
        );
    }

    #[tokio::test]
    async fn listing_errors_are_typed() {
        let fake = FakeGmail::start(vec![
            ("503 Service Unavailable", "{}"),
            (
                "200 OK",
                r#"{"drafts":[{"id":"../x","message":{"id":"18c01"}}]}"#,
            ),
            (
                "200 OK",
                r#"{"drafts":[{"id":"r-1","message":{"id":"18c01"}}],"nextPageToken":"stale"}"#,
            ),
            ("400 Bad Request", "{}"),
        ]);
        assert_eq!(
            fake.gmail.list_remote_drafts().await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(
            fake.gmail.list_remote_drafts().await,
            Err(ProviderError::Failed)
        );
        // A page token Gmail no longer accepts: listing again starts over.
        assert_eq!(
            fake.gmail.list_remote_drafts().await,
            Err(ProviderError::Temporary)
        );
        assert_eq!(fake.finish().len(), 4);
    }

    #[tokio::test]
    async fn reads_a_draft_and_decodes_its_raw_message() {
        let body = format!(
            r#"{{"id":"r-123","message":{{"id":"18c1f","threadId":"18c0e","raw":"{}"}}}}"#,
            URL_SAFE_NO_PAD.encode(RAW)
        );
        let fake = FakeGmail::start(vec![("200 OK", Box::leak(body.into_boxed_str()))]);
        assert_eq!(
            fake.gmail.read_remote_draft("r-123").await,
            Ok(Some(RemoteDraftContent {
                draft: remote("r-123", "18c1f"),
                raw: RAW.to_vec(),
                thread: Some("18c0e".to_owned()),
            }))
        );

        let requests = fake.finish();
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[0].path, "/drafts/r-123");
        assert_eq!(requests[0].query_value("format"), Some("raw"));
    }

    #[tokio::test]
    async fn a_missing_draft_reads_as_none_and_other_failures_are_typed() {
        let fake = FakeGmail::start(vec![
            ("404 Not Found", "{}"),
            ("503 Service Unavailable", "{}"),
            // Another draft than the one asked for.
            (
                "200 OK",
                r#"{"id":"r-999","message":{"id":"18c1f","raw":"QQ"}}"#,
            ),
            ("200 OK", r#"{"id":"r-123","message":{"id":"18c1f"}}"#),
            (
                "200 OK",
                r#"{"id":"r-123","message":{"id":"18c1f","raw":"!!!"}}"#,
            ),
        ]);
        assert_eq!(fake.gmail.read_remote_draft("r-123").await, Ok(None));
        assert_eq!(
            fake.gmail.read_remote_draft("r-123").await,
            Err(ProviderError::Temporary)
        );
        for _ in 0..3 {
            assert_eq!(
                fake.gmail.read_remote_draft("r-123").await,
                Err(ProviderError::Failed)
            );
        }
        assert_eq!(fake.finish().len(), 5);
    }

    #[tokio::test]
    async fn unsafe_ids_are_rejected_without_a_request() {
        let fake = FakeGmail::start(vec![]);
        for id in [
            "",
            "../labels",
            "r-1/send",
            "r-1?x=1",
            "r 1",
            "r-1\r\n",
            "r%2F1",
        ] {
            assert_eq!(
                fake.gmail.save_remote_draft(draft(Some(id), None)).await,
                Err(ProviderError::Failed)
            );
            assert_eq!(
                fake.gmail.delete_remote_draft(id).await,
                Err(ProviderError::Failed)
            );
            assert_eq!(
                fake.gmail.read_remote_draft(id).await,
                Err(ProviderError::Failed)
            );
        }
        for thread in ["", "../threads", "18c0e/x"] {
            assert_eq!(
                fake.gmail
                    .save_remote_draft(draft(None, Some(thread)))
                    .await,
                Err(ProviderError::Failed)
            );
        }
        let too_long = "a".repeat(MAX_DRAFT_ID_LENGTH + 1);
        assert_eq!(
            fake.gmail.delete_remote_draft(&too_long).await,
            Err(ProviderError::Failed)
        );
        assert!(fake.finish().is_empty());
    }
}
