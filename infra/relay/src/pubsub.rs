use std::fs::File;
use std::future::Future;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use google_cloud_auth::credentials::{
    CacheableResource, Credentials, CredentialsProvider, EntityTag,
};
use google_cloud_auth::errors::CredentialsError;
use google_cloud_pubsub::client::Subscriber;
use google_cloud_pubsub::subscriber::handler::Handler;
use google_cloud_pubsub::subscriber::{MessageStream, ShutdownBehavior};
use hotkey_relay::Mailbox;
use http::{Extensions, HeaderMap, HeaderValue, header};
use tokio::sync::watch;
use tokio::time;

const MAX_TOKEN_FILE_BYTES: u64 = 8192;
const MAX_OUTSTANDING_MESSAGES: i64 = 100;
const MAX_OUTSTANDING_BYTES: i64 = 1024 * 1024;
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) trait Subscription: Send + Sync {
    type Stream: Deliveries;

    fn open(&self) -> Self::Stream;
}

pub(crate) trait Deliveries: Send {
    type Acknowledgement: Acknowledge;

    fn next(
        &mut self,
    ) -> impl Future<Output = Result<(Vec<u8>, Self::Acknowledgement), StreamFailure>> + Send;

    fn close(self) -> impl Future<Output = ()> + Send;
}

pub(crate) trait Acknowledge: Send {
    fn acknowledge(self);
}

pub(crate) struct StreamFailure(String);

#[derive(Clone, Copy)]
pub(crate) struct Backoff {
    pub(crate) first: Duration,
    pub(crate) max: Duration,
}

pub(crate) async fn consume(
    subscription: impl Subscription,
    mut notify: impl FnMut(&Mailbox) + Send,
    mut shutdown: watch::Receiver<bool>,
    backoff: Backoff,
) {
    let mut delay = backoff.first;
    let mut malformed: u64 = 0;
    loop {
        let mut stream = subscription.open();
        let failure = loop {
            let next = tokio::select! {
                biased;
                _ = shutdown.wait_for(|stopping| *stopping) => None,
                next = stream.next() => Some(next),
            };
            match next {
                Some(Ok((data, acknowledgement))) => {
                    delay = backoff.first;
                    acknowledgement.acknowledge();
                    match Mailbox::from_gmail_notification(&data) {
                        Some(mailbox) => notify(&mailbox),
                        None => {
                            malformed = malformed.saturating_add(1);
                            eprintln!("discarded a malformed notification (total {malformed})");
                        }
                    }
                }
                Some(Err(failure)) => break failure,
                None => {
                    stream.close().await;
                    return;
                }
            }
        };
        stream.close().await;
        eprintln!(
            "pubsub stream failed ({}), retrying in {} ms",
            failure.0,
            delay.as_millis()
        );
        tokio::select! {
            _ = shutdown.wait_for(|stopping| *stopping) => return,
            () = time::sleep(delay) => {}
        }
        delay = delay.saturating_mul(2).min(backoff.max);
    }
}

pub(crate) struct GooglePubSub {
    client: Subscriber,
    subscription: String,
}

impl GooglePubSub {
    pub(crate) async fn connect(subscription: String, token_file: PathBuf) -> Option<Self> {
        let client = Subscriber::builder()
            .with_credentials(Credentials::from(TokenFile(token_file)))
            .build()
            .await
            .ok()?;
        Some(Self {
            client,
            subscription,
        })
    }
}

impl Subscription for GooglePubSub {
    type Stream = MessageStream;

    fn open(&self) -> MessageStream {
        self.client
            .subscribe(self.subscription.clone())
            .set_max_outstanding_messages(MAX_OUTSTANDING_MESSAGES)
            .set_max_outstanding_bytes(MAX_OUTSTANDING_BYTES)
            .set_shutdown_behavior(ShutdownBehavior::NackImmediately)
            .build()
    }
}

impl Deliveries for MessageStream {
    type Acknowledgement = Handler;

    async fn next(&mut self) -> Result<(Vec<u8>, Handler), StreamFailure> {
        match MessageStream::next(self).await {
            Some(Ok((message, handler))) => Ok((message.data.to_vec(), handler)),
            Some(Err(error)) => Err(StreamFailure(match error.status() {
                Some(status) => format!("{:?}", status.code),
                None if error.is_authentication() => "authentication".to_owned(),
                None => "transport".to_owned(),
            })),
            None => Err(StreamFailure("closed".to_owned())),
        }
    }

    async fn close(self) {
        let token = self.shutdown_token();
        let _ = time::timeout(CLOSE_TIMEOUT, token.shutdown()).await;
    }
}

impl Acknowledge for Handler {
    fn acknowledge(self) {
        self.ack();
    }
}

#[derive(Debug)]
struct TokenFile(PathBuf);

impl CredentialsProvider for TokenFile {
    async fn headers(
        &self,
        _extensions: Extensions,
    ) -> Result<CacheableResource<HeaderMap>, CredentialsError> {
        let path = self.0.clone();
        let authorization = tokio::task::spawn_blocking(move || read_authorization(&path))
            .await
            .ok()
            .flatten()
            .ok_or_else(|| {
                CredentialsError::from_msg(false, "the Pub/Sub token file is unavailable")
            })?;
        let mut headers = HeaderMap::new();
        headers.insert(header::AUTHORIZATION, authorization);
        Ok(CacheableResource::New {
            entity_tag: EntityTag::new(),
            data: headers,
        })
    }

    async fn universe_domain(&self) -> Option<String> {
        None
    }
}

fn read_authorization(path: &Path) -> Option<HeaderValue> {
    let mut contents = String::new();
    File::open(path)
        .ok()?
        .take(MAX_TOKEN_FILE_BYTES + 1)
        .read_to_string(&mut contents)
        .ok()?;
    let token = contents.trim();
    if contents.len() as u64 > MAX_TOKEN_FILE_BYTES
        || token.is_empty()
        || token.contains(char::is_whitespace)
    {
        return None;
    }
    let mut value = HeaderValue::from_str(&format!("Bearer {token}")).ok()?;
    value.set_sensitive(true);
    Some(value)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use tokio::sync::mpsc;

    use super::*;

    const WAIT: Duration = Duration::from_secs(2);
    const IMMEDIATE: Backoff = Backoff {
        first: Duration::from_millis(1),
        max: Duration::from_millis(2),
    };
    const NOTIFICATION: &str = r#"{"emailAddress":"alice@example.test","historyId":1}"#;

    #[derive(Debug, Eq, PartialEq)]
    enum Event {
        Opened,
        Acknowledged,
        Notified,
        Closed,
    }

    type Script = VecDeque<Result<&'static str, ()>>;

    struct Fake {
        streams: Mutex<VecDeque<Script>>,
        events: mpsc::UnboundedSender<Event>,
    }

    struct FakeStream {
        script: Script,
        events: mpsc::UnboundedSender<Event>,
    }

    struct FakeAcknowledgement(mpsc::UnboundedSender<Event>);

    impl Subscription for Fake {
        type Stream = FakeStream;

        fn open(&self) -> FakeStream {
            let _ = self.events.send(Event::Opened);
            FakeStream {
                script: self
                    .streams
                    .lock()
                    .expect("script lock")
                    .pop_front()
                    .unwrap_or_default(),
                events: self.events.clone(),
            }
        }
    }

    impl Deliveries for FakeStream {
        type Acknowledgement = FakeAcknowledgement;

        async fn next(&mut self) -> Result<(Vec<u8>, FakeAcknowledgement), StreamFailure> {
            match self.script.pop_front() {
                Some(Ok(data)) => Ok((
                    data.as_bytes().to_vec(),
                    FakeAcknowledgement(self.events.clone()),
                )),
                Some(Err(())) => Err(StreamFailure("synthetic".to_owned())),
                None => std::future::pending().await,
            }
        }

        async fn close(self) {
            let _ = self.events.send(Event::Closed);
        }
    }

    impl Acknowledge for FakeAcknowledgement {
        fn acknowledge(self) {
            let _ = self.0.send(Event::Acknowledged);
        }
    }

    async fn observe(streams: Vec<Script>, backoff: Backoff, expected: &[Event]) {
        let (events, mut received) = mpsc::unbounded_channel();
        let (stop, shutdown) = watch::channel(false);
        let notified = events.clone();
        let expected_mailbox = Arc::new(Mailbox::parse("alice@example.test"));
        let worker = tokio::spawn(consume(
            Fake {
                streams: Mutex::new(streams.into()),
                events,
            },
            move |mailbox| {
                assert!(Some(mailbox) == expected_mailbox.as_ref().as_ref());
                let _ = notified.send(Event::Notified);
            },
            shutdown,
            backoff,
        ));
        for event in expected {
            let actual = time::timeout(WAIT, received.recv())
                .await
                .expect("ingress made progress");
            assert_eq!(actual.as_ref(), Some(event));
        }
        stop.send_replace(true);
        time::timeout(WAIT, worker)
            .await
            .expect("ingress stopped")
            .expect("ingress did not panic");
    }

    #[tokio::test]
    async fn acknowledges_before_notifying_and_forwards_redeliveries() {
        use Event::*;
        observe(
            vec![[Ok(NOTIFICATION), Ok(NOTIFICATION)].into()],
            IMMEDIATE,
            &[Opened, Acknowledged, Notified, Acknowledged, Notified],
        )
        .await;
    }

    #[tokio::test]
    async fn acknowledges_malformed_notifications_without_forwarding_them() {
        use Event::*;
        observe(
            vec![[Ok("not json"), Ok(NOTIFICATION)].into()],
            IMMEDIATE,
            &[Opened, Acknowledged, Acknowledged, Notified],
        )
        .await;
    }

    #[tokio::test]
    async fn reopens_the_stream_after_failures() {
        use Event::*;
        observe(
            vec![
                [Err(())].into(),
                [Err(())].into(),
                [Ok(NOTIFICATION)].into(),
            ],
            IMMEDIATE,
            &[
                Opened,
                Closed,
                Opened,
                Closed,
                Opened,
                Acknowledged,
                Notified,
            ],
        )
        .await;
    }

    #[tokio::test]
    async fn stops_while_waiting_to_retry() {
        use Event::*;
        observe(
            vec![[Err(())].into()],
            Backoff {
                first: Duration::from_secs(60),
                max: Duration::from_secs(60),
            },
            &[Opened, Closed],
        )
        .await;
    }

    #[test]
    fn reads_a_replaced_token_and_rejects_unusable_files() {
        let path =
            std::env::temp_dir().join(format!("hotkey-relay-token-test-{}", std::process::id()));
        assert!(read_authorization(&path).is_none());
        for token in ["synthetic-first", "synthetic-second"] {
            std::fs::write(&path, format!("{token}\n")).expect("write synthetic token");
            let value = read_authorization(&path).expect("usable token");
            assert!(value.is_sensitive());
            assert_eq!(value.as_bytes(), format!("Bearer {token}").as_bytes());
        }
        for contents in ["", " \n", "two words", &"a".repeat(8193)] {
            std::fs::write(&path, contents).expect("write synthetic token");
            assert!(read_authorization(&path).is_none());
        }
        std::fs::remove_file(path).expect("remove synthetic token");
    }
}
