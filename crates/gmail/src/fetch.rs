//! Combined metadata/content reads: one HTTP response owns both state and content.
use super::*;

impl Gmail {
    pub(crate) async fn fetch_heads(
        &self,
        scope: &str,
        references: &[String],
    ) -> Result<Vec<RemoteHead>, ProviderError> {
        check_scope(scope)?;
        let mut heads = Vec::with_capacity(references.len());
        for reference in references {
            let message = match self.read_message(reference, "metadata").await {
                Ok(message) => message,
                Err(ProviderError::MessageMissing) => continue,
                Err(error) => return Err(error),
            };
            let mut headers = String::new();
            for header in &message
                .payload
                .as_ref()
                .ok_or(ProviderError::Failed)?
                .headers
            {
                if matches!(
                    header.name.to_ascii_lowercase().as_str(),
                    "from"
                        | "subject"
                        | "message-id"
                        | "date"
                        | "to"
                        | "cc"
                        | "reply-to"
                        | "references"
                        | "in-reply-to"
                ) {
                    headers.push_str(&header.name);
                    headers.push_str(": ");
                    headers.push_str(&header.value.replace(['\r', '\n'], " "));
                    headers.push_str("\r\n");
                }
            }
            headers.push_str("\r\n");
            let snippet = message.snippet.clone();
            heads.push(RemoteHead {
                state: state_of(message)?,
                headers: Some(headers.into_bytes()),
                snippet,
            });
        }
        Ok(heads)
    }

    pub(crate) async fn fetch_full(
        &self,
        scope: &str,
        reference: &str,
    ) -> Result<RemoteFull, ProviderError> {
        check_scope(scope)?;
        let message = self.read_message(reference, "raw").await?;
        let encoded = message.raw.as_deref().ok_or(ProviderError::Failed)?;
        let raw = URL_SAFE_NO_PAD
            .decode(encoded)
            .or_else(|_| URL_SAFE.decode(encoded))
            .map_err(|_| ProviderError::Failed)?;
        Ok(RemoteFull {
            state: state_of(message)?,
            raw,
        })
    }

    pub(crate) async fn read_message(
        &self,
        reference: &str,
        format: &str,
    ) -> Result<Message, ProviderError> {
        let message: Message = self
            .get(
                message_path(reference)?,
                vec![("format", format.to_owned())],
                ProviderError::MessageMissing,
            )
            .await?;
        if message.id != reference {
            return Err(ProviderError::Failed);
        }
        Ok(message)
    }
}

fn state_of(message: Message) -> Result<RemoteState, ProviderError> {
    let received_at = message
        .internal_date
        .as_deref()
        .ok_or(ProviderError::Failed)?
        .parse()
        .map_err(|_| ProviderError::Failed)?;
    let unread = message.label_ids.iter().any(|label| label == UNREAD_LABEL);
    Ok(RemoteState {
        reference: message.id,
        thread: message.thread_id,
        mailboxes: message
            .label_ids
            .into_iter()
            .filter(|label| label != UNREAD_LABEL)
            .collect(),
        unread,
        received_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeGmail;

    #[tokio::test]
    async fn metadata_and_raw_each_use_one_request_and_keep_state() {
        let fake = FakeGmail::start(vec![
            (
                "200 OK",
                r#"{"id":"aa","threadId":"bb","internalDate":"123","labelIds":["INBOX","UNREAD"],"snippet":"Preview","payload":{"headers":[{"name":"Subject","value":"Hello"}]}}"#,
            ),
            (
                "200 OK",
                r#"{"id":"aa","threadId":"bb","internalDate":"123","labelIds":["INBOX"],"raw":"SGVsbG8="}"#,
            ),
        ]);
        let heads = fake
            .gmail
            .heads(SCOPE, &["aa".into()])
            .await
            .expect("heads");
        assert!(heads[0].state.unread);
        assert_eq!(heads[0].snippet.as_deref(), Some("Preview"));
        assert_eq!(
            hotkey_engine::mime::parse(heads[0].headers.as_ref().expect("headers")).subject,
            "Hello"
        );
        let full = fake.gmail.full(SCOPE, "aa").await.expect("full");
        assert!(!full.state.unread);
        assert_eq!(full.raw, b"Hello");
        assert_eq!(fake.finish().len(), 2);
    }
    #[tokio::test]
    async fn mailbox_counts_keep_message_and_conversation_units_distinct() {
        let fake = FakeGmail::start(vec![(
            "200 OK",
            r#"{"id":"INBOX","messagesTotal":100,"messagesUnread":30,"threadsTotal":40,"threadsUnread":20}"#,
        )]);
        let counts = fake
            .gmail
            .mailbox_counts("INBOX")
            .await
            .expect("counts")
            .expect("supported");
        assert_eq!((counts.messages, counts.messages_unread), (100, 30));
        assert_eq!(
            (counts.conversations, counts.conversations_unread),
            (Some(40), Some(20))
        );
        let requests = fake.finish();
        assert_eq!(requests[0].path, "/labels/INBOX");
    }

    /// Adapter-only reproduction harness. It isolates duplicate metadata cost
    /// from SQLite and can replay a measured per-request latency.
    #[tokio::test]
    #[ignore = "opt-in metadata latency measurement; no real account"]
    async fn measure_metadata_round_trips() {
        use std::time::{Duration, Instant};
        const METADATA: &str = r#"{"id":"aa","threadId":"bb","internalDate":"123","labelIds":["INBOX"],"snippet":"Synthetic preview","payload":{"headers":[{"name":"Subject","value":"Synthetic"}]}}"#;
        let messages = std::env::var("HOTKEY_FAKE_MESSAGES")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(100)
            .clamp(1, 10_000);
        let latency = std::env::var("HOTKEY_FAKE_LATENCY_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(2)
            .min(1_000);
        let budget = u32::MAX;
        for combined in [false, true] {
            let calls = if combined { messages } else { messages * 2 };
            let fake = FakeGmail::start_emulated(
                vec![("200 OK", METADATA); calls],
                budget,
                Duration::from_millis(latency),
            );
            let started = Instant::now();
            let mut completed = 0;
            for _ in 0..messages {
                let result = if combined {
                    fake.gmail.heads(SCOPE, &["aa".into()]).await.map(|_| ())
                } else {
                    match fake.gmail.states(SCOPE, &["aa".into()]).await {
                        Ok(_) => fake.gmail.headers(SCOPE, "aa").await.map(|_| ()),
                        Err(error) => Err(error),
                    }
                };
                if result.is_err() {
                    break;
                }
                completed += 1;
            }
            let metrics = fake.gmail.request_metrics();
            println!(
                "combined={} completed={} elapsed_ms={} metrics={:?}",
                combined,
                completed,
                started.elapsed().as_millis(),
                metrics
            );
            assert_eq!(completed, messages);
            assert_eq!(fake.finish().len(), calls);
        }
    }
}
