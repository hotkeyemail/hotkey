//! Fetching one attachment: `messages.get` with `format=full` to find the part, then
//! `messages.attachments.get` for its bytes (small parts arrive inline in the first
//! response). A part that cannot be matched falls back to the raw message, which
//! always has it.
use hotkey_engine::mime::attachment_file_name;
use hotkey_engine::provider::AttachmentRequest;

use super::*;

impl Gmail {
    pub(crate) async fn fetch_attachment(
        &self,
        scope: &str,
        reference: &str,
        request: AttachmentRequest<'_>,
    ) -> Result<Vec<u8>, ProviderError> {
        check_scope(scope)?;
        let message = self.read_message(reference, "full").await?;
        let found = message
            .payload
            .as_ref()
            .and_then(|payload| matching_part(payload, &request));
        let Some(part) = found else {
            return self.attachment_from_raw(scope, reference, request).await;
        };
        let body = part.body.as_ref().ok_or(ProviderError::Failed)?;
        // Refuse before downloading what the engine would not accept.
        if body.size.is_some_and(|size| size > request.limit) {
            return Err(ProviderError::Failed);
        }
        let encoded = match (&body.data, &body.attachment_id) {
            (Some(data), _) => data.clone(),
            (None, Some(attachment_id)) => {
                if !is_attachment_id(attachment_id) {
                    return Err(ProviderError::Failed);
                }
                let fetched: AttachmentBody = self
                    .get(
                        format!("{}/attachments/{attachment_id}", message_path(reference)?),
                        Vec::new(),
                        ProviderError::MessageMissing,
                    )
                    .await?;
                fetched.data
            }
            (None, None) => return self.attachment_from_raw(scope, reference, request).await,
        };
        let bytes = URL_SAFE_NO_PAD
            .decode(&encoded)
            .or_else(|_| URL_SAFE.decode(&encoded))
            .map_err(|_| ProviderError::Failed)?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > request.limit {
            return Err(ProviderError::Failed);
        }
        Ok(bytes)
    }

    /// The whole message, with the part cut out of it.
    async fn attachment_from_raw(
        &self,
        scope: &str,
        reference: &str,
        request: AttachmentRequest<'_>,
    ) -> Result<Vec<u8>, ProviderError> {
        let raw = self.raw(scope, reference).await?;
        let limit = usize::try_from(request.limit).unwrap_or(usize::MAX);
        hotkey_engine::mime::extract_attachment(&raw, request.part, limit)
            .ok_or(ProviderError::Failed)
    }
}

fn matching_part<'a>(payload: &'a Payload, request: &AttachmentRequest<'_>) -> Option<&'a Payload> {
    let mut matching = parts(payload).filter(|part| {
        let media_type = part.mime_type.as_deref().unwrap_or_default();
        attachment_file_name(&part.filename, media_type) == request.file_name
    });
    let part = matching.next()?;
    (matching.next().is_none()
        && part
            .mime_type
            .as_deref()
            .is_some_and(|media_type| media_type.eq_ignore_ascii_case(request.content_type))
        && part.body.as_ref()?.size == Some(request.size))
    .then_some(part)
}

fn parts(payload: &Payload) -> impl Iterator<Item = &Payload> {
    let mut pending = vec![payload];
    std::iter::from_fn(move || {
        let part = pending.pop()?;
        pending.extend(part.parts.iter().rev());
        Some(part)
    })
}

/// Attachment IDs are opaque URL-safe tokens. Checking before putting one in a path
/// stops it from adding path segments or a query.
fn is_attachment_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 2048
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeGmail;

    fn request(file_name: &str, size: u64, limit: u64) -> AttachmentRequest<'_> {
        AttachmentRequest {
            part: 3,
            file_name,
            content_type: "application/pdf",
            size,
            limit,
        }
    }

    const MESSAGE_WITH_ATTACHMENT_ID: &str = r#"{"id":"aa","threadId":"bb","internalDate":"1","labelIds":["INBOX"],"payload":{"mimeType":"multipart/mixed","filename":"","headers":[],"parts":[{"mimeType":"text/plain","filename":"","body":{"size":4,"data":"Ym9keQ"}},{"mimeType":"application/pdf","filename":"plan.pdf","body":{"attachmentId":"ANGjdJ_abc-123","size":11}}]}}"#;

    #[tokio::test]
    async fn a_large_part_is_found_in_the_full_message_and_fetched_by_attachment_id() {
        let fake = FakeGmail::start(vec![
            ("200 OK", MESSAGE_WITH_ATTACHMENT_ID),
            ("200 OK", r#"{"size":11,"data":"SGVsbG8gd29ybGQ"}"#),
        ]);

        let bytes = fake
            .gmail
            .attachment(SCOPE, "aa", request("plan.pdf", 11, 1024))
            .await
            .expect("attachment");

        assert_eq!(bytes, b"Hello world");
        let requests = fake.finish();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].path, "/messages/aa");
        assert_eq!(
            requests[0].query,
            [("format".to_owned(), "full".to_owned())]
        );
        assert_eq!(requests[1].path, "/messages/aa/attachments/ANGjdJ_abc-123");
    }

    #[tokio::test]
    async fn a_small_part_arrives_inline_and_needs_one_request() {
        let fake = FakeGmail::start(vec![(
            "200 OK",
            r#"{"id":"aa","internalDate":"1","payload":{"filename":"","parts":[{"filename":"note.txt","mimeType":"application/pdf","body":{"size":5,"data":"SGVsbG8"}}]}}"#,
        )]);

        let bytes = fake
            .gmail
            .attachment(SCOPE, "aa", request("note.txt", 5, 1024))
            .await
            .expect("attachment");

        assert_eq!(bytes, b"Hello");
        assert_eq!(fake.finish().len(), 1);
    }

    #[tokio::test]
    async fn a_part_over_the_limit_is_refused_before_it_is_downloaded() {
        let fake = FakeGmail::start(vec![("200 OK", MESSAGE_WITH_ATTACHMENT_ID)]);

        let error = fake
            .gmail
            .attachment(SCOPE, "aa", request("plan.pdf", 11, 10))
            .await
            .expect_err("over the limit");

        assert_eq!(error, ProviderError::Failed);
        assert_eq!(
            fake.finish().len(),
            1,
            "the attachment itself was not requested"
        );
    }

    #[tokio::test]
    async fn a_filename_match_with_the_wrong_size_falls_back_to_the_raw_message() {
        const RAW: &str = "From: a@example.test\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=B\r\n\r\n--B\r\nContent-Type: text/plain\r\n\r\nbody\r\n--B\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"other.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nSGVsbG8gd29ybGQ=\r\n--B--\r\n";
        let parsed = hotkey_engine::mime::parse(RAW.as_bytes());
        let part = parsed.attachments[0].part;
        let encoded = URL_SAFE_NO_PAD.encode(RAW);
        let raw_reply: &'static str = Box::leak(
            format!(r#"{{"id":"aa","internalDate":"1","raw":"{encoded}"}}"#).into_boxed_str(),
        );
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"id":"aa","internalDate":"1","payload":{"filename":"","parts":[{"filename":"other.pdf","mimeType":"application/pdf","body":{"size":5,"data":"d3Jvbmc"}}]}}"#,
            ),
            ("200 OK", raw_reply),
        ]);

        let bytes = fake
            .gmail
            .attachment(
                SCOPE,
                "aa",
                AttachmentRequest {
                    part,
                    ..request("other.pdf", 11, 1024)
                },
            )
            .await
            .expect("attachment");

        assert_eq!(bytes, b"Hello world");
        let requests = fake.finish();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].query, [("format".to_owned(), "raw".to_owned())]);
    }

    #[tokio::test]
    async fn same_name_and_size_attachments_are_selected_by_mime_part() {
        let raw = concat!(
            "From: a@example.test\r\nMIME-Version: 1.0\r\n",
            "Content-Type: multipart/mixed; boundary=B\r\n\r\n",
            "--B\r\nContent-Type: application/pdf\r\n",
            "Content-Disposition: attachment; filename=\"plan.pdf\"\r\n",
            "Content-Transfer-Encoding: base64\r\n\r\nZmlyc3Q=\r\n",
            "--B\r\nContent-Type: application/pdf\r\n",
            "Content-Disposition: attachment; filename=\"plan.pdf\"\r\n",
            "Content-Transfer-Encoding: base64\r\n\r\ncmlnaHQ=\r\n",
            "--B--\r\n",
        );
        let parsed = hotkey_engine::mime::parse(raw.as_bytes());
        let part = parsed.attachments[1].part;
        let encoded = URL_SAFE_NO_PAD.encode(raw);
        let raw_reply = Box::leak(
            format!(r#"{{"id":"aa","internalDate":"1","raw":"{encoded}"}}"#).into_boxed_str(),
        );
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"id":"aa","internalDate":"1","payload":{"parts":[{"filename":"plan.pdf","mimeType":"application/pdf","body":{"size":5,"data":"Zmlyc3Q"}},{"filename":"plan.pdf","mimeType":"application/pdf","body":{"size":5,"data":"cmlnaHQ"}}]}}"#,
            ),
            ("200 OK", raw_reply),
        ]);

        let bytes = fake
            .gmail
            .attachment(
                SCOPE,
                "aa",
                AttachmentRequest {
                    part,
                    ..request("plan.pdf", 5, 1024)
                },
            )
            .await
            .expect("second attachment");

        assert_eq!(bytes, b"right");
        let requests = fake.finish();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].query, [("format".to_owned(), "raw".to_owned())]);
    }

    #[test]
    fn an_unnamed_calendar_part_and_an_explicit_invite_have_the_same_display_name() {
        let payload: Payload = serde_json::from_str(
            r#"{"parts":[{"mimeType":"text/calendar","body":{"size":5}},{"mimeType":"text/calendar","filename":"invite.ics","body":{"size":5}}]}"#,
        )
        .expect("payload");
        assert!(
            matching_part(
                &payload,
                &AttachmentRequest {
                    content_type: "text/calendar",
                    ..request("invite.ics", 5, 1024)
                }
            )
            .is_none()
        );
    }

    #[tokio::test]
    async fn an_attachment_id_cannot_add_path_segments() {
        let fake = FakeGmail::start(vec![(
            "200 OK",
            r#"{"id":"aa","internalDate":"1","payload":{"filename":"","parts":[{"filename":"x.bin","mimeType":"application/pdf","body":{"attachmentId":"../../labels","size":1}}]}}"#,
        )]);

        let error = fake
            .gmail
            .attachment(SCOPE, "aa", request("x.bin", 1, 1024))
            .await
            .expect_err("unsafe id");

        assert_eq!(error, ProviderError::Failed);
        assert_eq!(fake.finish().len(), 1);
    }

    #[test]
    fn an_attachment_request_costs_five_units_not_a_message_read() {
        assert_eq!(
            crate::metrics::quota_cost("/messages/aa/attachments/x", None, "get"),
            5
        );
    }
}
