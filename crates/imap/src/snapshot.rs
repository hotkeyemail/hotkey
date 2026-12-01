use std::{fmt::Debug, num::NonZeroU32};

use async_imap::{
    Session,
    imap_proto::{MailboxDatum, Response, Status},
};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::ImapError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailboxSnapshot {
    pub uid_validity: NonZeroU32,
    pub uids_newest_first: Vec<NonZeroU32>,
}

pub(crate) async fn read<T>(
    session: &mut Session<T>,
    mailbox: &str,
) -> Result<MailboxSnapshot, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let selected = session
        .examine(mailbox)
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let uid_validity = selected
        .uid_validity
        .and_then(NonZeroU32::new)
        .ok_or(ImapError::Protocol)?;
    let uids_newest_first = search(session, "UID SEARCH ALL").await?;
    Ok(MailboxSnapshot {
        uid_validity,
        uids_newest_first,
    })
}

pub(crate) async fn page<T>(
    session: &mut Session<T>,
    mailbox: &str,
    before: Option<NonZeroU32>,
    limit: usize,
) -> Result<MailboxSnapshot, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let selected = session
        .examine(mailbox)
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let uid_validity = selected
        .uid_validity
        .and_then(NonZeroU32::new)
        .ok_or(ImapError::Protocol)?;
    let mut uids_newest_first = match before {
        None => search(session, "UID SEARCH ALL").await?,
        Some(before) => match before.get().checked_sub(1).and_then(NonZeroU32::new) {
            Some(highest) => search(session, &format!("UID SEARCH UID 1:{highest}")).await?,
            None => Vec::new(),
        },
    };
    uids_newest_first.truncate(limit);
    Ok(MailboxSnapshot {
        uid_validity,
        uids_newest_first,
    })
}

pub(crate) async fn search<T>(
    session: &mut Session<T>,
    query: &str,
) -> Result<Vec<NonZeroU32>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let request = session
        .run_command(query)
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let mut uids = None;
    loop {
        let response = session
            .read_response()
            .await
            .map_err(|_| ImapError::ConnectionLost)?
            .ok_or(ImapError::ConnectionLost)?;
        match response.parsed() {
            Response::MailboxData(MailboxDatum::Search(found)) if uids.is_none() => {
                uids = Some(
                    found
                        .iter()
                        .copied()
                        .map(NonZeroU32::new)
                        .collect::<Option<Vec<_>>>()
                        .ok_or(ImapError::Protocol)?,
                );
            }
            Response::Done { tag, status, .. } if *tag == request && *status == Status::Ok => {
                let mut uids = uids.ok_or(ImapError::Protocol)?;
                uids.sort_unstable_by(|left, right| right.cmp(left));
                uids.dedup();
                return Ok(uids);
            }
            Response::Done { .. } | Response::MailboxData(MailboxDatum::Search(_)) => {
                return Err(ImapError::Protocol);
            }
            Response::Data {
                status: Status::Bye,
                ..
            } => return Err(ImapError::ConnectionLost),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use async_imap::Client;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    use super::*;

    async fn read_scripted(
        validity: u32,
        search: &'static str,
        completion: Option<&'static str>,
    ) -> Result<MailboxSnapshot, ImapError> {
        let (client, server) = tokio::io::duplex(4096);
        let server = tokio::spawn(async move {
            let mut stream = BufReader::new(server);
            for (expected, data, status) in [
                ("LOGIN ", String::new(), Some("OK")),
                (
                    "EXAMINE \"Work\"",
                    format!("* OK [UIDVALIDITY {validity}] current generation\r\n"),
                    Some("OK"),
                ),
                ("UID SEARCH ALL", search.to_owned(), completion),
            ] {
                let mut line = String::new();
                if stream.read_line(&mut line).await.unwrap() == 0 {
                    break;
                }
                let (tag, command) = line.trim_end().split_once(' ').unwrap();
                assert!(command.starts_with(expected), "unexpected IMAP command");
                stream.write_all(data.as_bytes()).await.unwrap();
                if let Some(status) = status {
                    let reply = format!("{tag} {status} done\r\n");
                    stream.write_all(reply.as_bytes()).await.unwrap();
                }
            }
        });
        let mut session = Client::new(client)
            .login("alice", "synthetic-password")
            .await
            .map_err(|(error, _)| error)
            .unwrap();
        let snapshot = read(&mut session, "Work").await;
        drop(session);
        server.await.unwrap();
        snapshot
    }

    #[tokio::test]
    async fn reads_a_generation_and_sorts_its_uids_newest_first() {
        let snapshot = read_scripted(42, "* SEARCH 9 2 12 9\r\n", Some("OK"))
            .await
            .unwrap();
        assert_eq!(snapshot.uid_validity.get(), 42);
        let uids: Vec<_> = snapshot
            .uids_newest_first
            .into_iter()
            .map(NonZeroU32::get)
            .collect();
        assert_eq!(uids, [12, 9, 2]);
        assert!(
            read_scripted(42, "* SEARCH\r\n", Some("OK"))
                .await
                .unwrap()
                .uids_newest_first
                .is_empty()
        );
    }

    #[tokio::test]
    async fn rejects_incomplete_or_failed_listings() {
        for (search, completion, error) in [
            ("* SEARCH 9\r\n", None, ImapError::ConnectionLost),
            ("* SEARCH 9\r\n", Some("NO"), ImapError::Protocol),
            ("", Some("OK"), ImapError::Protocol),
        ] {
            assert_eq!(read_scripted(42, search, completion).await, Err(error));
        }
    }

    #[tokio::test]
    async fn pages_older_uids_and_never_reaches_the_newest() {
        let (client, server) = tokio::io::duplex(4096);
        let server = tokio::spawn(async move {
            let mut stream = BufReader::new(server);
            for (expected, data, status) in [
                ("LOGIN ", String::new(), Some("OK")),
                (
                    "EXAMINE \"Work\"",
                    "* OK [UIDVALIDITY 42] current generation\r\n".to_owned(),
                    Some("OK"),
                ),
                (
                    "UID SEARCH UID 1:11",
                    "* SEARCH 11 9 7 5\r\n".to_owned(),
                    Some("OK"),
                ),
            ] {
                let mut line = String::new();
                if stream.read_line(&mut line).await.unwrap() == 0 {
                    break;
                }
                let (tag, command) = line.trim_end().split_once(' ').unwrap();
                assert!(command.starts_with(expected), "unexpected IMAP command");
                stream.write_all(data.as_bytes()).await.unwrap();
                if let Some(status) = status {
                    let reply = format!("{tag} {status} done\r\n");
                    stream.write_all(reply.as_bytes()).await.unwrap();
                }
            }
        });
        let mut session = Client::new(client)
            .login("alice", "synthetic-password")
            .await
            .map_err(|(error, _)| error)
            .unwrap();
        let snapshot = page(&mut session, "Work", NonZeroU32::new(12), 2)
            .await
            .unwrap();
        drop(session);
        server.await.unwrap();

        assert_eq!(snapshot.uid_validity.get(), 42);
        let uids: Vec<_> = snapshot
            .uids_newest_first
            .into_iter()
            .map(NonZeroU32::get)
            .collect();
        assert_eq!(uids, [11, 9]);
    }

    #[tokio::test]
    async fn a_page_before_the_first_uid_is_empty_without_a_search() {
        let (client, server) = tokio::io::duplex(4096);
        let server = tokio::spawn(async move {
            let mut stream = BufReader::new(server);
            for (expected, data) in [
                ("LOGIN ", String::new()),
                (
                    "EXAMINE \"Work\"",
                    "* OK [UIDVALIDITY 42] current generation\r\n".to_owned(),
                ),
            ] {
                let mut line = String::new();
                if stream.read_line(&mut line).await.unwrap() == 0 {
                    break;
                }
                let (tag, command) = line.trim_end().split_once(' ').unwrap();
                assert!(command.starts_with(expected), "unexpected IMAP command");
                stream.write_all(data.as_bytes()).await.unwrap();
                stream
                    .write_all(format!("{tag} OK done\r\n").as_bytes())
                    .await
                    .unwrap();
            }
        });
        let mut session = Client::new(client)
            .login("alice", "synthetic-password")
            .await
            .map_err(|(error, _)| error)
            .unwrap();
        let snapshot = page(&mut session, "Work", NonZeroU32::new(1), 10)
            .await
            .unwrap();
        drop(session);
        server.await.unwrap();

        assert_eq!(snapshot.uid_validity.get(), 42);
        assert!(snapshot.uids_newest_first.is_empty());
    }
}
