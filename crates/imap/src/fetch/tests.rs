#![allow(clippy::unwrap_used)]

use async_imap::Client;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::*;

async fn fetch_scripted(
    content: MessageContent,
    validity: NonZeroU32,
    replies: &'static str,
    completion: Option<&'static str>,
) -> Result<Vec<u8>, ImapError> {
    let (client, server) = tokio::io::duplex(4096);
    let server = tokio::spawn(async move {
        let mut stream = BufReader::new(server);
        let query = match content {
            MessageContent::Headers => "UID FETCH 9 (UID BODY.PEEK[HEADER])",
            MessageContent::Raw => "UID FETCH 9 (UID BODY.PEEK[])",
        };
        for (expected, data, status) in [
            ("LOGIN \"alice\" \"fixture\"", "", Some("OK")),
            (
                "EXAMINE \"Work\"",
                "* OK [UIDVALIDITY 42] current generation\r\n",
                Some("OK"),
            ),
            (query, replies, completion),
        ] {
            let mut line = String::new();
            if stream.read_line(&mut line).await.unwrap() == 0 {
                assert_ne!(validity.get(), 42);
                break;
            }
            let (tag, command) = line.trim_end().split_once(' ').unwrap();
            assert_eq!(command, expected);
            stream.write_all(data.as_bytes()).await.unwrap();
            if let Some(status) = status {
                stream
                    .write_all(format!("{tag} {status} complete\r\n").as_bytes())
                    .await
                    .unwrap();
            }
        }
    });
    let mut session = Client::new(client)
        .login("alice", "fixture")
        .await
        .map_err(|(error, _)| error)
        .unwrap();
    let result = read(
        &mut session,
        "Work",
        validity,
        9.try_into().unwrap(),
        content,
    )
    .await;
    drop(session);
    server.await.unwrap();
    result
}

#[tokio::test]
async fn fetches_the_requested_uid_and_section_without_marking_it_seen() {
    let validity = 42.try_into().unwrap();
    let headers = fetch_scripted(
        MessageContent::Headers,
        validity,
        concat!(
            "* 1 FETCH (UID 8 BODY[HEADER] {5}\r\nwrong)\r\n",
            "* 2 FETCH (UID 9 FLAGS (\\Seen))\r\n",
            "* 2 FETCH (UID 9 BODY[HEADER] {6}\r\nheader)\r\n",
        ),
        Some("OK"),
    )
    .await
    .unwrap();
    assert_eq!(headers, b"header");

    let raw = fetch_scripted(
        MessageContent::Raw,
        validity,
        "* 2 FETCH (BODY[] {3}\r\nraw UID 9)\r\n",
        Some("OK"),
    )
    .await
    .unwrap();
    assert_eq!(raw, b"raw");
}

#[tokio::test]
async fn distinguishes_stale_or_missing_uids_from_failed_fetches() {
    let literal = "* 2 FETCH (UID 9 BODY[] {3}\r\nraw)\r\n";
    for (validity, replies, completion, error) in [
        (41, "", None, ImapError::UidValidityChanged),
        (42, "", Some("OK"), ImapError::MessageMissing),
        (42, literal, Some("NO"), ImapError::Protocol),
        (42, literal, None, ImapError::ConnectionLost),
    ] {
        assert_eq!(
            fetch_scripted(
                MessageContent::Raw,
                validity.try_into().unwrap(),
                replies,
                completion
            )
            .await,
            Err(error)
        );
    }
}

#[tokio::test]
async fn tracks_expunge_sequence_shifts_during_fetch() {
    let validity = 42.try_into().unwrap();
    for (replies, error) in [
        (
            "* 2 FETCH (UID 9 FLAGS (\\Seen))\r\n* 2 EXPUNGE\r\n",
            ImapError::MessageMissing,
        ),
        (
            "* 2 FETCH (UID 9 FLAGS (\\Seen))\r\n* 1 EXPUNGE\r\n* 1 EXPUNGE\r\n",
            ImapError::MessageMissing,
        ),
        (
            "* 2 FETCH (UID 9 BODY[] {3}\r\nraw)\r\n* 2 EXPUNGE\r\n",
            ImapError::MessageMissing,
        ),
        (
            "* 2 FETCH (UID 9 FLAGS (\\Seen))\r\n* 3 EXPUNGE\r\n",
            ImapError::Protocol,
        ),
    ] {
        assert_eq!(
            fetch_scripted(MessageContent::Raw, validity, replies, Some("OK")).await,
            Err(error)
        );
    }
}
