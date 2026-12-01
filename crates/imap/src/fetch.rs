use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Debug,
    num::NonZeroU32,
};

use async_imap::{
    Session,
    imap_proto::{AttributeValue, MessageSection, Response, SectionPath, Status},
};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::{ImapError, internal_date};

const SUMMARY_QUERY: &str = "(UID FLAGS INTERNALDATE)";
const HEAD_QUERY: &str = "(UID FLAGS INTERNALDATE BODY.PEEK[HEADER.FIELDS (FROM TO CC DATE SUBJECT MESSAGE-ID REFERENCES IN-REPLY-TO)])";
const MESSAGE_QUERY: &str = "(UID FLAGS INTERNALDATE BODY.PEEK[])";
const UID_COMMAND_CHUNK: usize = 512;
const IDENTITY_QUERY: &str = "(UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)])";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub uid: NonZeroU32,
    pub unread: bool,
    pub received_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedHead {
    pub summary: Summary,
    pub headers: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedMessage {
    pub summary: Summary,
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MailboxCounts {
    pub messages: u32,
    pub unread: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MessageIdentity {
    pub message_id: Option<String>,
}

#[derive(Debug, Default)]
struct RawFetch {
    uid: Option<NonZeroU32>,
    unread: Option<bool>,
    received_at: Option<i64>,
    headers: Option<Vec<u8>>,
    raw: Option<Vec<u8>>,
}

pub(crate) async fn summaries<T>(
    session: &mut Session<T>,
    mailbox: &str,
    uid_validity: NonZeroU32,
    uids: &[NonZeroU32],
) -> Result<Vec<Summary>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    fetch(session, mailbox, uid_validity, uids, SUMMARY_QUERY)
        .await?
        .into_iter()
        .map(summary)
        .collect()
}

pub(crate) async fn heads<T>(
    session: &mut Session<T>,
    mailbox: &str,
    uid_validity: NonZeroU32,
    uids: &[NonZeroU32],
) -> Result<Vec<FetchedHead>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    fetch(session, mailbox, uid_validity, uids, HEAD_QUERY)
        .await?
        .into_iter()
        .map(|fetched| {
            Ok(FetchedHead {
                summary: summary_of(&fetched)?,
                headers: fetched.headers.ok_or(ImapError::Protocol)?,
            })
        })
        .collect()
}

pub(crate) async fn message<T>(
    session: &mut Session<T>,
    mailbox: &str,
    uid_validity: NonZeroU32,
    uid: NonZeroU32,
) -> Result<Option<FetchedMessage>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let Some(fetched) = fetch(session, mailbox, uid_validity, &[uid], MESSAGE_QUERY)
        .await?
        .into_iter()
        .next()
    else {
        return Ok(None);
    };
    Ok(Some(FetchedMessage {
        summary: summary_of(&fetched)?,
        raw: fetched.raw.ok_or(ImapError::Protocol)?,
    }))
}

pub(crate) async fn raw<T>(
    session: &mut Session<T>,
    mailbox: &str,
    uid_validity: NonZeroU32,
    uid: NonZeroU32,
) -> Result<Option<Vec<u8>>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    Ok(message(session, mailbox, uid_validity, uid)
        .await?
        .map(|message| message.raw))
}

pub(crate) async fn identity<T>(
    session: &mut Session<T>,
    mailbox: &str,
    uid_validity: NonZeroU32,
    uid: NonZeroU32,
) -> Result<Option<MessageIdentity>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let Some(fetched) = fetch(session, mailbox, uid_validity, &[uid], IDENTITY_QUERY)
        .await?
        .into_iter()
        .next()
    else {
        return Ok(None);
    };
    let headers = fetched.headers.ok_or(ImapError::Protocol)?;
    Ok(Some(MessageIdentity {
        message_id: message_id(&headers),
    }))
}

pub(crate) async fn identities<T>(
    session: &mut Session<T>,
    mailbox: &str,
    uid_validity: NonZeroU32,
    uids: &[NonZeroU32],
) -> Result<Vec<(NonZeroU32, Option<String>)>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    fetch(session, mailbox, uid_validity, uids, IDENTITY_QUERY)
        .await?
        .into_iter()
        .map(|fetched| {
            let uid = fetched.uid.ok_or(ImapError::Protocol)?;
            let headers = fetched.headers.ok_or(ImapError::Protocol)?;
            Ok((uid, message_id(&headers)))
        })
        .collect()
}

pub(crate) fn message_id(headers: &[u8]) -> Option<String> {
    let value = header_value(headers, b"Message-ID")?;
    let start = value.find('<')?;
    let end = start + value[start..].find('>')? + 1;
    Some(value[start..end].to_owned())
}

fn header_value(headers: &[u8], name: &[u8]) -> Option<String> {
    let mut value: Option<String> = None;
    let mut collecting = false;
    for line in headers.split(|byte| *byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            if collecting {
                break;
            }
            continue;
        }
        let continuation = line
            .first()
            .is_some_and(|byte| *byte == b' ' || *byte == b'\t');
        if collecting && continuation {
            value.as_mut()?.push_str(std::str::from_utf8(line).ok()?);
            continue;
        }
        if collecting {
            break;
        }
        let Some(colon) = line.iter().position(|byte| *byte == b':') else {
            continue;
        };
        if !line[..colon].eq_ignore_ascii_case(name) {
            continue;
        }
        collecting = true;
        value = Some(
            std::str::from_utf8(&line[colon + 1..])
                .ok()?
                .trim()
                .to_owned(),
        );
    }
    value
}

pub(crate) async fn counts<T>(
    session: &mut Session<T>,
    mailbox: &str,
) -> Result<MailboxCounts, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let status = session
        .status(mailbox, "(MESSAGES UNSEEN)")
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    Ok(MailboxCounts {
        messages: status.exists,
        unread: status.unseen.unwrap_or(0),
    })
}

pub(crate) async fn flags<T>(
    session: &mut Session<T>,
    mailbox: &str,
    uid_validity: NonZeroU32,
    uids: &[NonZeroU32],
) -> Result<Vec<(NonZeroU32, bool)>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let mut flags = Vec::with_capacity(uids.len());
    for chunk in uids.chunks(UID_COMMAND_CHUNK) {
        flags.extend(
            fetch(session, mailbox, uid_validity, chunk, "(UID FLAGS)")
                .await?
                .into_iter()
                .map(|fetched| {
                    Ok((
                        fetched.uid.ok_or(ImapError::Protocol)?,
                        fetched.unread.ok_or(ImapError::Protocol)?,
                    ))
                })
                .collect::<Result<Vec<_>, ImapError>>()?,
        );
    }
    Ok(flags)
}

async fn fetch<T>(
    session: &mut Session<T>,
    mailbox: &str,
    uid_validity: NonZeroU32,
    uids: &[NonZeroU32],
    query: &str,
) -> Result<Vec<RawFetch>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let selected = session
        .examine(mailbox)
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let current = selected
        .uid_validity
        .and_then(NonZeroU32::new)
        .ok_or(ImapError::Protocol)?;
    if current != uid_validity {
        return Err(ImapError::StaleGeneration);
    }
    if uids.is_empty() {
        return Ok(Vec::new());
    }
    let requested: BTreeSet<u32> = uids.iter().map(|uid| uid.get()).collect();
    let set = uids
        .iter()
        .map(|uid| uid.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let request = session
        .run_command(&format!("UID FETCH {set} {query}"))
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let mut fetched: BTreeMap<u32, RawFetch> = BTreeMap::new();
    loop {
        let response = session
            .read_response()
            .await
            .map_err(|_| ImapError::ConnectionLost)?
            .ok_or(ImapError::ConnectionLost)?;
        match response.parsed() {
            Response::Fetch(_, attributes) => {
                let entry = read_attributes(attributes);
                if let Some(uid) = entry.uid.filter(|uid| requested.contains(&uid.get())) {
                    fetched.entry(uid.get()).or_default().merge(entry);
                }
            }
            Response::Done { tag, status, .. } if *tag == request => {
                return match status {
                    Status::Ok => Ok(fetched.into_values().collect()),
                    _ => Err(ImapError::Protocol),
                };
            }
            Response::Data {
                status: Status::Bye,
                ..
            } => return Err(ImapError::ConnectionLost),
            _ => {}
        }
    }
}

impl RawFetch {
    fn merge(&mut self, other: Self) {
        if other.uid.is_some() {
            self.uid = other.uid;
        }
        if other.unread.is_some() {
            self.unread = other.unread;
        }
        if other.received_at.is_some() {
            self.received_at = other.received_at;
        }
        if other.headers.is_some() {
            self.headers = other.headers;
        }
        if other.raw.is_some() {
            self.raw = other.raw;
        }
    }
}

fn read_attributes(attributes: &[AttributeValue<'_>]) -> RawFetch {
    let mut fetched = RawFetch::default();
    for attribute in attributes {
        match attribute {
            AttributeValue::Uid(uid) => fetched.uid = NonZeroU32::new(*uid),
            AttributeValue::Flags(flags) => {
                fetched.unread = Some(
                    !flags
                        .iter()
                        .any(|flag| flag.as_ref().eq_ignore_ascii_case("\\Seen")),
                );
            }
            AttributeValue::InternalDate(value) => {
                fetched.received_at = internal_date::to_unix_millis(value);
            }
            AttributeValue::BodySection {
                section: Some(SectionPath::Full(MessageSection::Header)),
                data: Some(data),
                ..
            } => fetched.headers = Some(data.to_vec()),
            AttributeValue::BodySection {
                section: None,
                data: Some(data),
                ..
            } => fetched.raw = Some(data.to_vec()),
            _ => {}
        }
    }
    fetched
}

fn summary_of(fetched: &RawFetch) -> Result<Summary, ImapError> {
    Ok(Summary {
        uid: fetched.uid.ok_or(ImapError::Protocol)?,
        unread: fetched.unread.ok_or(ImapError::Protocol)?,
        received_at: fetched.received_at.ok_or(ImapError::Protocol)?,
    })
}

fn summary(fetched: RawFetch) -> Result<Summary, ImapError> {
    summary_of(&fetched)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::num::NonZeroU32;

    use async_imap::Client;
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream},
        task::JoinHandle,
    };

    use super::*;

    #[test]
    fn reads_an_unfolded_message_id() {
        assert_eq!(
            message_id(b"Message-ID: <one@example>\r\nSubject: hello\r\n\r\n"),
            Some("<one@example>".to_owned())
        );
        assert_eq!(
            message_id(b"message-id:<two@example>\r\n"),
            Some("<two@example>".to_owned())
        );
        assert_eq!(message_id(b"Subject: hello\r\n\r\n"), None);
        assert_eq!(message_id(b"Message-ID: plain-text\r\n"), None);
    }

    #[test]
    fn unfolds_a_folded_message_id() {
        assert_eq!(
            message_id(b"Message-ID: <folded\r\n @example>\r\n"),
            Some("<folded @example>".to_owned())
        );
    }

    fn uid(value: u32) -> NonZeroU32 {
        NonZeroU32::new(value).unwrap()
    }

    fn exchange(expected: &str, untagged: &str, status: &str) -> (String, String, String) {
        (expected.to_owned(), untagged.to_owned(), status.to_owned())
    }

    async fn scripted(
        exchanges: Vec<(String, String, String)>,
    ) -> (Session<DuplexStream>, JoinHandle<Vec<String>>) {
        let (client, server) = tokio::io::duplex(16_384);
        let server = tokio::spawn(async move {
            let mut stream = BufReader::new(server);
            let mut commands = Vec::new();
            for (expected, untagged, status) in exchanges {
                let mut line = String::new();
                if stream.read_line(&mut line).await.unwrap() == 0 {
                    break;
                }
                let (tag, command) = line.trim_end().split_once(' ').unwrap();
                assert!(
                    command.starts_with(&expected),
                    "unexpected command {command}"
                );
                stream.write_all(untagged.as_bytes()).await.unwrap();
                stream
                    .write_all(format!("{tag} {status}\r\n").as_bytes())
                    .await
                    .unwrap();
                commands.push(command.to_owned());
            }
            commands
        });
        let session = Client::new(client)
            .login("alice", "synthetic-password")
            .await
            .map_err(|(error, _)| error)
            .unwrap();
        (session, server)
    }

    fn login() -> (String, String, String) {
        exchange("LOGIN ", "", "OK done")
    }

    fn examine() -> (String, String, String) {
        exchange(
            "EXAMINE \"Work\"",
            "* OK [UIDVALIDITY 42] current generation\r\n",
            "OK done",
        )
    }

    #[tokio::test]
    async fn reads_flags_and_internal_dates() {
        let (mut session, server) = scripted(vec![
            login(),
            examine(),
            exchange(
                "UID FETCH 9,2 (UID FLAGS INTERNALDATE)",
                concat!(
                    "* 2 FETCH (UID 9 FLAGS (\\Seen) INTERNALDATE \"17-Jul-1996 02:44:25 -0700\")\r\n",
                    "* 1 FETCH (UID 2 FLAGS () INTERNALDATE \" 7-Feb-2024 15:04:05 +0000\")\r\n",
                ),
                "OK done",
            ),
        ])
        .await;

        let summaries = summaries(&mut session, "Work", uid(42), &[uid(9), uid(2)])
            .await
            .unwrap();
        drop(session);

        assert_eq!(
            summaries,
            [
                Summary {
                    uid: uid(2),
                    unread: true,
                    received_at: 1_707_318_245_000,
                },
                Summary {
                    uid: uid(9),
                    unread: false,
                    received_at: 837_596_665_000,
                },
            ]
        );
        assert_eq!(server.await.unwrap().len(), 3);
    }

    #[tokio::test]
    async fn merges_unsolicited_updates_into_the_requested_result() {
        let (mut session, server) = scripted(vec![
            login(),
            examine(),
            exchange(
                "UID FETCH 9 (UID FLAGS INTERNALDATE)",
                concat!(
                    "* 1 FETCH (UID 9 FLAGS (\\Seen))\r\n",
                    "* 1 FETCH (UID 9 FLAGS (\\Seen) INTERNALDATE \"17-Jul-1996 02:44:25 -0700\")\r\n",
                    "* 1 FETCH (UID 9 FLAGS ())\r\n",
                ),
                "OK done",
            ),
        ])
        .await;

        let summaries = summaries(&mut session, "Work", uid(42), &[uid(9)])
            .await
            .unwrap();
        drop(session);
        server.await.unwrap();

        assert_eq!(
            summaries,
            [Summary {
                uid: uid(9),
                unread: true,
                received_at: 837_596_665_000,
            }]
        );
    }

    #[tokio::test]
    async fn bounds_flag_commands_to_chunks() {
        let total = UID_COMMAND_CHUNK + 1;
        let uids: Vec<NonZeroU32> = (1..=total).map(|value| uid(value as u32)).collect();
        let first = uids[..UID_COMMAND_CHUNK]
            .iter()
            .map(|uid| uid.get().to_string())
            .collect::<Vec<_>>()
            .join(",");
        let (mut session, server) = scripted(vec![
            login(),
            examine(),
            exchange(&format!("UID FETCH {first} (UID FLAGS)"), "", "OK done"),
            examine(),
            exchange(&format!("UID FETCH {total} (UID FLAGS)"), "", "OK done"),
        ])
        .await;

        let flags = flags(&mut session, "Work", uid(42), &uids).await.unwrap();
        drop(session);
        let commands = server.await.unwrap();

        assert!(flags.is_empty());
        assert_eq!(
            commands
                .iter()
                .filter(|command| command.starts_with("UID FETCH"))
                .count(),
            2
        );
    }

    #[tokio::test]
    async fn reads_header_fields_with_state() {
        let (mut session, server) = scripted(vec![
            login(),
            examine(),
            exchange(
                "UID FETCH 9 (UID FLAGS INTERNALDATE BODY.PEEK[HEADER.FIELDS",
                concat!(
                    "* 1 FETCH (UID 9 FLAGS () INTERNALDATE \"17-Jul-1996 02:44:25 -0700\" BODY[HEADER.FIELDS (FROM TO CC DATE SUBJECT MESSAGE-ID REFERENCES IN-REPLY-TO)] {30}\r\n",
                    "Subject: Synthetic message\r\n\r\n",
                    ")\r\n",
                ),
                "OK done",
            ),
        ])
        .await;

        let heads = heads(&mut session, "Work", uid(42), &[uid(9)])
            .await
            .unwrap();
        drop(session);

        assert_eq!(heads.len(), 1);
        assert!(heads[0].headers.starts_with(b"Subject: Synthetic message"));
        assert!(heads[0].summary.unread);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn reads_a_whole_message() {
        let (mut session, server) = scripted(vec![
            login(),
            examine(),
            exchange(
                "UID FETCH 9 (UID FLAGS INTERNALDATE BODY.PEEK[])",
                concat!(
                    "* 1 FETCH (UID 9 FLAGS (\\Seen) INTERNALDATE \"17-Jul-1996 02:44:25 -0700\" BODY[] {21}\r\n",
                    "Subject: Hi\r\n\r\nBody\r\n",
                    ")\r\n",
                ),
                "OK done",
            ),
        ])
        .await;

        let message = message(&mut session, "Work", uid(42), uid(9))
            .await
            .unwrap()
            .unwrap();
        drop(session);

        assert_eq!(message.raw, b"Subject: Hi\r\n\r\nBody\r\n");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn missing_uids_are_omitted_without_an_error() {
        let (mut session, server) = scripted(vec![
            login(),
            examine(),
            exchange("UID FETCH 9,2 (UID FLAGS INTERNALDATE)", "", "OK done"),
        ])
        .await;

        let summaries = summaries(&mut session, "Work", uid(42), &[uid(9), uid(2)])
            .await
            .unwrap();
        drop(session);

        assert!(summaries.is_empty());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn a_failed_fetch_is_never_an_empty_result() {
        let (mut session, server) = scripted(vec![
            login(),
            examine(),
            exchange("UID FETCH 9 (UID FLAGS INTERNALDATE)", "", "NO unavailable"),
        ])
        .await;

        assert_eq!(
            summaries(&mut session, "Work", uid(42), &[uid(9)]).await,
            Err(ImapError::Protocol)
        );
        drop(session);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn a_replaced_mailbox_generation_is_rejected() {
        let (mut session, server) = scripted(vec![login(), examine()]).await;

        assert_eq!(
            summaries(&mut session, "Work", uid(7), &[uid(9)]).await,
            Err(ImapError::StaleGeneration)
        );
        drop(session);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn status_reports_message_and_unread_counts() {
        let (mut session, server) = scripted(vec![
            login(),
            exchange(
                "STATUS \"Work\" (MESSAGES UNSEEN)",
                "* STATUS \"Work\" (MESSAGES 12 UNSEEN 3)\r\n",
                "OK done",
            ),
        ])
        .await;

        let counts = counts(&mut session, "Work").await.unwrap();
        drop(session);

        assert_eq!(
            counts,
            MailboxCounts {
                messages: 12,
                unread: 3,
            }
        );
        server.await.unwrap();
    }
}
