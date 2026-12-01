use std::{collections::BTreeSet, fmt::Debug, num::NonZeroU32};

use async_imap::Session;
use futures_util::TryStreamExt;
use hotkey_engine::{
    MailboxKind, RemoteLocation,
    provider::{ApplyResult, FolderRelocation, RemoteDelta, RemoteMailbox, RemoteOperation},
};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::{ImapError, fetch, folders, mailbox_name, snapshot};

const DELETE_ROUNDS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct StoredCopy {
    scope: String,
    uid_validity: NonZeroU32,
    uid: NonZeroU32,
}

impl StoredCopy {
    fn reference(&self) -> String {
        encode_reference(self.uid_validity, self.uid)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Capabilities {
    atomic_move: bool,
    uid_expunge: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transfer {
    Copied {
        location: Option<(NonZeroU32, NonZeroU32)>,
        source_removed: bool,
    },
    SourceVanished,
}

pub(crate) async fn apply<T>(
    session: &mut Session<T>,
    operation: &RemoteOperation,
) -> Result<ApplyResult, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    if operation.locations.is_empty() {
        return Ok(ApplyResult::Obsolete);
    }
    let mut additions = BTreeSet::new();
    let mut removals = BTreeSet::new();
    let mut unread = None;
    for delta in &operation.deltas {
        match delta {
            RemoteDelta::AddMailbox(name) => {
                additions.insert(name.as_str());
            }
            RemoteDelta::RemoveMailbox(name) => {
                removals.insert(name.as_str());
            }
            RemoteDelta::SetUnread(value) => unread = Some(*value),
        }
    }

    let copies: Vec<StoredCopy> = operation
        .locations
        .iter()
        .map(|location| {
            let (uid_validity, uid) =
                decode_reference(&location.reference).ok_or(ImapError::Protocol)?;
            Ok(StoredCopy {
                scope: location.scope.clone(),
                uid_validity,
                uid,
            })
        })
        .collect::<Result<_, ImapError>>()?;

    let capabilities = if additions.is_empty() && removals.is_empty() {
        None
    } else {
        Some(move_capabilities(session).await?)
    };

    let mut remaining: Vec<StoredCopy> = copies
        .iter()
        .filter(|copy| !removals.contains(copy.scope.as_str()))
        .cloned()
        .collect();
    let mut consumed = BTreeSet::new();
    let mut unknown_destination = false;
    for target in &additions {
        if remaining.iter().any(|copy| copy.scope == *target) {
            continue;
        }
        let source = copies
            .iter()
            .find(|copy| removals.contains(copy.scope.as_str()) && !consumed.contains(*copy))
            .or_else(|| copies.iter().find(|copy| !consumed.contains(*copy)));
        let Some(source) = source else {
            return Ok(ApplyResult::Obsolete);
        };
        let support = capabilities.ok_or(ImapError::Protocol)?;
        match transfer(session, source, target, support).await? {
            Transfer::Copied {
                location,
                source_removed,
            } => {
                if source_removed {
                    consumed.insert(source.clone());
                }
                match location {
                    Some((uid_validity, uid)) => remaining.push(StoredCopy {
                        scope: (*target).to_owned(),
                        uid_validity,
                        uid,
                    }),
                    None => unknown_destination = true,
                }
            }
            Transfer::SourceVanished => return Ok(ApplyResult::Obsolete),
        }
    }

    for copy in &copies {
        if removals.contains(copy.scope.as_str()) && !consumed.contains(copy) {
            expunge_copy(session, copy, capabilities.ok_or(ImapError::Protocol)?).await?;
        }
    }

    if let Some(unread) = unread {
        for copy in &remaining {
            set_unread(session, copy, unread).await?;
        }
    }

    let original: BTreeSet<(String, String)> = operation
        .locations
        .iter()
        .map(|location| (location.scope.clone(), location.reference.clone()))
        .collect();
    let locations: Vec<RemoteLocation> = remaining
        .iter()
        .map(|copy| RemoteLocation {
            scope: copy.scope.clone(),
            reference: copy.reference(),
        })
        .collect();
    let current: BTreeSet<(String, String)> = locations
        .iter()
        .map(|location| (location.scope.clone(), location.reference.clone()))
        .collect();
    if current == original {
        return Ok(ApplyResult::Applied);
    }
    if locations.is_empty() {
        return Ok(if additions.is_empty() {
            ApplyResult::Applied
        } else {
            ApplyResult::Obsolete
        });
    }
    let desired: BTreeSet<&str> = copies
        .iter()
        .map(|copy| copy.scope.as_str())
        .filter(|scope| !removals.contains(*scope))
        .chain(additions.iter().copied())
        .collect();
    let satisfied: BTreeSet<&str> = locations
        .iter()
        .map(|location| location.scope.as_str())
        .collect();
    if unknown_destination || desired.iter().any(|scope| !satisfied.contains(scope)) {
        return Ok(ApplyResult::Applied);
    }
    Ok(ApplyResult::Relocated(locations))
}

async fn transfer<T>(
    session: &mut Session<T>,
    source: &StoredCopy,
    target: &str,
    capabilities: Capabilities,
) -> Result<Transfer, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let uid_validity = examine(session, &source.scope).await?;
    if uid_validity != source.uid_validity {
        return Err(ImapError::StaleGeneration);
    }
    let Some(identity) =
        fetch::identity(session, &source.scope, source.uid_validity, source.uid).await?
    else {
        return Ok(Transfer::SourceVanished);
    };

    if !capabilities.atomic_move
        && let Some(message_id) = &identity.message_id
        && let Some(location) = find_copy(session, target, message_id).await?
    {
        expunge_copy(session, source, capabilities).await?;
        return Ok(Transfer::Copied {
            location: Some(location),
            source_removed: true,
        });
    }

    examine(session, &source.scope).await?;
    let uid = source.uid.to_string();
    if capabilities.atomic_move {
        if let Err(error) = session.uid_mv(&uid, target).await {
            return match error {
                async_imap::error::Error::No(_) => {
                    if fetch::identity(session, &source.scope, source.uid_validity, source.uid)
                        .await?
                        .is_some()
                    {
                        return Err(ImapError::WriteRefused);
                    }
                    match &identity.message_id {
                        Some(message_id) => match find_copy(session, target, message_id).await? {
                            Some(location) => Ok(Transfer::Copied {
                                location: Some(location),
                                source_removed: true,
                            }),
                            None => Ok(Transfer::SourceVanished),
                        },
                        None => Ok(Transfer::SourceVanished),
                    }
                }
                other => Err(write_failure(other)),
            };
        }
    } else {
        session
            .uid_copy(&uid, target)
            .await
            .map_err(write_failure)?;
        expunge_copy(session, source, capabilities).await?;
    }

    let location = match &identity.message_id {
        Some(message_id) => find_copy(session, target, message_id).await?,
        None => None,
    };
    Ok(Transfer::Copied {
        location,
        source_removed: true,
    })
}

async fn expunge_copy<T>(
    session: &mut Session<T>,
    copy: &StoredCopy,
    capabilities: Capabilities,
) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    if !capabilities.uid_expunge {
        return Err(ImapError::WriteUnsupported);
    }
    let uid_validity = examine(session, &copy.scope).await?;
    if uid_validity != copy.uid_validity {
        return Err(ImapError::StaleGeneration);
    }
    let uid = copy.uid.to_string();
    let updates = session
        .uid_store(&uid, "+FLAGS.SILENT (\\Deleted)")
        .await
        .map_err(write_failure)?;
    updates
        .try_collect::<Vec<_>>()
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    session
        .uid_expunge(&uid)
        .await
        .map_err(write_failure)?
        .try_collect::<Vec<_>>()
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    Ok(())
}

async fn set_unread<T>(
    session: &mut Session<T>,
    copy: &StoredCopy,
    unread: bool,
) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let uid_validity = examine(session, &copy.scope).await?;
    if uid_validity != copy.uid_validity {
        return Err(ImapError::StaleGeneration);
    }
    let query = if unread {
        "-FLAGS.SILENT (\\Seen)"
    } else {
        "+FLAGS.SILENT (\\Seen)"
    };
    session
        .uid_store(copy.uid.to_string(), query)
        .await
        .map_err(write_failure)?
        .try_collect::<Vec<_>>()
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    Ok(())
}

async fn find_copy<T>(
    session: &mut Session<T>,
    folder: &str,
    message_id: &str,
) -> Result<Option<(NonZeroU32, NonZeroU32)>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let uid_validity = examine(session, folder).await?;
    let query = format!(
        "UID SEARCH HEADER Message-ID {}",
        quote(message_id).ok_or(ImapError::Protocol)?
    );
    let uids = snapshot::search(session, &query).await?;
    Ok(uids.first().copied().map(|uid| (uid_validity, uid)))
}

async fn examine<T>(session: &mut Session<T>, folder: &str) -> Result<NonZeroU32, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    session
        .examine(folder)
        .await
        .map_err(|error| ImapError::from_session(&error))?
        .uid_validity
        .and_then(NonZeroU32::new)
        .ok_or(ImapError::Protocol)
}

async fn move_capabilities<T>(session: &mut Session<T>) -> Result<Capabilities, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let advertised = session
        .capabilities()
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    Ok(Capabilities {
        atomic_move: folders::advertises(&advertised, "MOVE"),
        uid_expunge: folders::advertises(&advertised, "UIDPLUS"),
    })
}

pub(crate) async fn move_folder_contents<T>(
    session: &mut Session<T>,
    folder: &str,
    destination: &str,
) -> Result<Vec<FolderRelocation>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let capabilities = move_capabilities(session).await?;
    let mut relocated = Vec::new();
    for _ in 0..DELETE_ROUNDS {
        let snapshot = snapshot::read(session, folder).await?;
        if snapshot.uids_newest_first.is_empty() {
            return Ok(relocated);
        }
        let uids = snapshot.uids_newest_first;
        let identities = fetch::identities(session, folder, snapshot.uid_validity, &uids).await?;
        let all = uid_set(&uids);
        if capabilities.atomic_move {
            session
                .uid_mv(&all, destination)
                .await
                .map_err(write_failure)?;
        } else {
            if !capabilities.uid_expunge {
                return Err(ImapError::WriteUnsupported);
            }
            let mut missing = Vec::new();
            for (uid, message_id) in &identities {
                let already_there = match message_id {
                    Some(message_id) => {
                        find_copy(session, destination, message_id).await?.is_some()
                    }
                    None => false,
                };
                if !already_there {
                    missing.push(*uid);
                }
            }
            if !missing.is_empty() {
                session
                    .uid_copy(&uid_set(&missing), destination)
                    .await
                    .map_err(write_failure)?;
            }
            session
                .uid_store(&all, "+FLAGS.SILENT (\\Deleted)")
                .await
                .map_err(write_failure)?
                .try_collect::<Vec<_>>()
                .await
                .map_err(|error| ImapError::from_session(&error))?;
            session
                .uid_expunge(&all)
                .await
                .map_err(write_failure)?
                .try_collect::<Vec<_>>()
                .await
                .map_err(|error| ImapError::from_session(&error))?;
        }
        for (uid, message_id) in identities {
            let Some(message_id) = message_id else {
                continue;
            };
            let Some((uid_validity, destination_uid)) =
                find_copy(session, destination, &message_id).await?
            else {
                continue;
            };
            relocated.push(FolderRelocation {
                previous: RemoteLocation {
                    scope: folder.to_owned(),
                    reference: encode_reference(snapshot.uid_validity, uid),
                },
                locations: vec![RemoteLocation {
                    scope: destination.to_owned(),
                    reference: encode_reference(uid_validity, destination_uid),
                }],
            });
        }
    }
    Err(ImapError::WriteRefused)
}

pub(crate) async fn create_mailbox<T>(
    session: &mut Session<T>,
    name: &str,
) -> Result<RemoteMailbox, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let wire = mailbox_name::wire_name(name);
    match session.create(&wire).await {
        Ok(()) => {}
        Err(async_imap::error::Error::No(_)) => return Err(ImapError::WriteRefused),
        Err(error) => return Err(write_failure(error)),
    }
    session.subscribe(&wire).await.map_err(write_failure)?;
    Ok(RemoteMailbox {
        reference: wire,
        name: name.to_owned(),
        role: None,
        kind: MailboxKind::Label,
        color: None,
    })
}

pub(crate) async fn rename_mailbox<T>(
    session: &mut Session<T>,
    reference: &str,
    name: &str,
) -> Result<RemoteMailbox, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let wire = mailbox_name::wire_name(name);
    let mailbox = || RemoteMailbox {
        reference: wire.clone(),
        name: name.to_owned(),
        role: None,
        kind: MailboxKind::Label,
        color: None,
    };
    if wire == reference {
        return Ok(mailbox());
    }
    match session.rename(reference, &wire).await {
        Ok(()) => Ok(mailbox()),
        Err(async_imap::error::Error::No(_)) => {
            let names = listed_names(session).await?;
            if names.iter().any(|listed| listed == &wire)
                && !names.iter().any(|listed| listed == reference)
            {
                Ok(mailbox())
            } else {
                Err(ImapError::WriteRefused)
            }
        }
        Err(error) => Err(write_failure(error)),
    }
}

pub(crate) async fn delete_mailbox<T>(
    session: &mut Session<T>,
    reference: &str,
) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    match session.delete(reference).await {
        Ok(()) => Ok(()),
        Err(async_imap::error::Error::No(_)) => {
            if listed_names(session)
                .await?
                .iter()
                .any(|listed| listed == reference)
            {
                Err(ImapError::WriteRefused)
            } else {
                Ok(())
            }
        }
        Err(error) => Err(write_failure(error)),
    }
}

async fn listed_names<T>(session: &mut Session<T>) -> Result<Vec<String>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    session
        .list(Some(""), Some("\"*\""))
        .await
        .map_err(|error| ImapError::from_session(&error))?
        .map_ok(|name| name.name().to_owned())
        .try_collect()
        .await
        .map_err(|error| ImapError::from_session(&error))
}

fn write_failure(error: async_imap::error::Error) -> ImapError {
    use async_imap::error::Error;
    match error {
        Error::No(_) | Error::Bad(_) => ImapError::WriteRefused,
        other => ImapError::from_session(&other),
    }
}

fn quote(value: &str) -> Option<String> {
    if value
        .chars()
        .any(|character| matches!(character, '\r' | '\n' | '\0'))
    {
        return None;
    }
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for character in value.chars() {
        if matches!(character, '\\' | '"') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    Some(quoted)
}

fn uid_set(uids: &[NonZeroU32]) -> String {
    uids.iter()
        .map(|uid| uid.get())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|uid| uid.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn encode_reference(uid_validity: NonZeroU32, uid: NonZeroU32) -> String {
    format!("{}:{}", uid_validity.get(), uid.get())
}

fn decode_reference(reference: &str) -> Option<(NonZeroU32, NonZeroU32)> {
    let (validity, uid) = reference.split_once(':')?;
    Some((
        NonZeroU32::new(validity.parse().ok()?)?,
        NonZeroU32::new(uid.parse().ok()?)?,
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use async_imap::Client;
    use hotkey_engine::{RemoteLocation, provider::RemoteDelta};
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream},
        task::JoinHandle,
    };

    use super::*;

    type Exchange = (String, String, &'static str);

    fn exchange(expected: String, untagged: String) -> Exchange {
        (expected, untagged, "OK")
    }

    fn examine(folder: &str, validity: u32) -> Exchange {
        exchange(
            format!("EXAMINE \"{folder}\""),
            format!("* OK [UIDVALIDITY {validity}] current generation\r\n"),
        )
    }

    fn message_id_fetch(uid: u32, message_id: &str) -> Exchange {
        let headers = format!("Message-ID: <{message_id}>\r\n\r\n");
        exchange(
            format!("UID FETCH {uid} (UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)])"),
            format!(
                "* 1 FETCH (UID {uid} BODY[HEADER.FIELDS (MESSAGE-ID)] {{{}}}\r\n{headers})\r\n",
                headers.len()
            ),
        )
    }

    fn location(scope: &str, validity: u32, uid: u32) -> RemoteLocation {
        RemoteLocation {
            scope: scope.to_owned(),
            reference: format!("{validity}:{uid}"),
        }
    }

    fn operation(locations: &[RemoteLocation], deltas: Vec<RemoteDelta>) -> RemoteOperation {
        RemoteOperation {
            locations: locations.to_vec(),
            deltas,
        }
    }

    async fn scripted(
        exchanges: Vec<Exchange>,
    ) -> (Session<DuplexStream>, JoinHandle<Vec<String>>) {
        let (client, server) = tokio::io::duplex(32_768);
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
                    "unexpected command {command}, wanted {expected}"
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

    fn login() -> Exchange {
        exchange("LOGIN ".to_owned(), String::new())
    }

    fn capabilities(advertised: &str) -> Exchange {
        exchange(
            "CAPABILITY".to_owned(),
            format!("* CAPABILITY IMAP4rev1 {advertised}\r\n"),
        )
    }

    #[tokio::test]
    async fn sets_read_state_on_the_copy() {
        let (mut session, server) = scripted(vec![
            login(),
            examine("Work", 42),
            exchange(
                "UID STORE 7 +FLAGS.SILENT (\\Seen)".to_owned(),
                "* 1 FETCH (UID 7 FLAGS (\\Seen))\r\n".to_owned(),
            ),
        ])
        .await;
        let result = apply(
            &mut session,
            &operation(
                &[location("Work", 42, 7)],
                vec![RemoteDelta::SetUnread(false)],
            ),
        )
        .await
        .unwrap();
        drop(session);
        assert_eq!(result, ApplyResult::Applied);
        let commands = server.await.unwrap();
        assert!(
            commands
                .iter()
                .any(|command| command.starts_with("UID STORE 7 "))
        );
    }

    #[tokio::test]
    async fn moves_a_copy_atomically_and_reports_its_new_place() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("UIDPLUS MOVE"),
            examine("Work", 42),
            examine("Work", 42),
            message_id_fetch(7, "one@example"),
            examine("Work", 42),
            exchange("UID MOVE 7 \"Archive\"".to_owned(), String::new()),
            examine("Archive", 99),
            exchange(
                "UID SEARCH HEADER Message-ID \"<one@example>\"".to_owned(),
                "* SEARCH 3\r\n".to_owned(),
            ),
        ])
        .await;
        let result = apply(
            &mut session,
            &operation(
                &[location("Work", 42, 7)],
                vec![
                    RemoteDelta::RemoveMailbox("Work".to_owned()),
                    RemoteDelta::AddMailbox("Archive".to_owned()),
                ],
            ),
        )
        .await
        .unwrap();
        drop(session);
        let commands = server.await.unwrap();
        assert_eq!(
            result,
            ApplyResult::Relocated(vec![location("Archive", 99, 3)])
        );
        assert!(commands.contains(&"UID MOVE 7 \"Archive\"".to_owned()));
        assert!(
            !commands
                .iter()
                .any(|command| command.starts_with("UID EXPUNGE"))
        );
    }

    #[tokio::test]
    async fn finds_a_copy_a_previous_copy_and_expunge_attempt_moved() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("UIDPLUS"),
            examine("Work", 42),
            examine("Work", 42),
            message_id_fetch(7, "one@example"),
            examine("Archive", 99),
            exchange(
                "UID SEARCH HEADER Message-ID \"<one@example>\"".to_owned(),
                "* SEARCH 9\r\n".to_owned(),
            ),
            examine("Work", 42),
            exchange(
                "UID STORE 7 +FLAGS.SILENT (\\Deleted)".to_owned(),
                String::new(),
            ),
            exchange("UID EXPUNGE 7".to_owned(), String::new()),
        ])
        .await;
        let result = apply(
            &mut session,
            &operation(
                &[location("Work", 42, 7)],
                vec![
                    RemoteDelta::RemoveMailbox("Work".to_owned()),
                    RemoteDelta::AddMailbox("Archive".to_owned()),
                ],
            ),
        )
        .await
        .unwrap();
        drop(session);
        let commands = server.await.unwrap();
        assert_eq!(
            result,
            ApplyResult::Relocated(vec![location("Archive", 99, 9)])
        );
        assert!(
            !commands
                .iter()
                .any(|command| command.starts_with("UID COPY"))
        );
    }

    #[tokio::test]
    async fn reports_a_vanished_copy_as_obsolete() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("UIDPLUS MOVE"),
            examine("Work", 42),
            examine("Work", 42),
            exchange(
                "UID FETCH 7 (UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)])".to_owned(),
                String::new(),
            ),
        ])
        .await;
        let result = apply(
            &mut session,
            &operation(
                &[location("Work", 42, 7)],
                vec![
                    RemoteDelta::RemoveMailbox("Work".to_owned()),
                    RemoteDelta::AddMailbox("Archive".to_owned()),
                ],
            ),
        )
        .await
        .unwrap();
        drop(session);
        server.await.unwrap();
        assert_eq!(result, ApplyResult::Obsolete);
    }

    #[tokio::test]
    async fn refuses_a_move_the_server_denies() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("UIDPLUS MOVE"),
            examine("Work", 42),
            examine("Work", 42),
            message_id_fetch(7, "one@example"),
            examine("Work", 42),
            ("UID MOVE 7 \"Archive\"".to_owned(), String::new(), "NO"),
            examine("Work", 42),
            message_id_fetch(7, "one@example"),
        ])
        .await;
        let result = apply(
            &mut session,
            &operation(
                &[location("Work", 42, 7)],
                vec![
                    RemoteDelta::RemoveMailbox("Work".to_owned()),
                    RemoteDelta::AddMailbox("Archive".to_owned()),
                ],
            ),
        )
        .await;
        drop(session);
        server.await.unwrap();
        assert_eq!(result, Err(ImapError::WriteRefused));
    }

    #[tokio::test]
    async fn creates_a_subscribed_folder_with_an_encoded_name() {
        let (mut session, server) = scripted(vec![
            login(),
            exchange("CREATE \"Entw&APw-rfe\"".to_owned(), String::new()),
            exchange("SUBSCRIBE \"Entw&APw-rfe\"".to_owned(), String::new()),
        ])
        .await;
        let created = create_mailbox(&mut session, "Entwürfe").await.unwrap();
        drop(session);
        server.await.unwrap();
        assert_eq!(created.reference, "Entw&APw-rfe");
        assert_eq!(created.name, "Entwürfe");
        assert_eq!(created.role, None);
    }

    #[tokio::test]
    async fn deletes_an_absent_folder_as_success() {
        let (mut session, server) = scripted(vec![
            login(),
            ("DELETE \"Old\"".to_owned(), String::new(), "NO"),
            exchange(
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Work\"\r\n".to_owned(),
            ),
        ])
        .await;
        delete_mailbox(&mut session, "Old").await.unwrap();
        drop(session);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn renames_a_folder_to_the_same_name_without_a_command() {
        let (mut session, server) = scripted(vec![login()]).await;
        let renamed = rename_mailbox(&mut session, "Work", "Work").await.unwrap();
        drop(session);
        let commands = server.await.unwrap();
        assert_eq!(renamed.reference, "Work");
        assert_eq!(commands, ["LOGIN \"alice\" \"synthetic-password\""]);
    }

    #[tokio::test]
    async fn returns_the_new_reference_after_a_rename() {
        let (mut session, server) = scripted(vec![
            login(),
            exchange(
                "RENAME \"Entw&APw-rfe\" \"Entw&APw-rfe 2\"".to_owned(),
                String::new(),
            ),
        ])
        .await;
        let renamed = rename_mailbox(&mut session, "Entw&APw-rfe", "Entwürfe 2")
            .await
            .unwrap();
        drop(session);
        server.await.unwrap();
        assert_eq!(renamed.reference, "Entw&APw-rfe 2");
        assert_eq!(renamed.name, "Entwürfe 2");
    }

    #[tokio::test]
    async fn moves_every_message_out_before_reporting_relocations() {
        let headers = |message_id: &str| format!("Message-ID: <{message_id}>\r\n\r\n");
        let first = headers("one@example");
        let second = headers("two@example");
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("UIDPLUS MOVE"),
            examine("Work", 42),
            exchange(
                "UID SEARCH ALL".to_owned(),
                "* SEARCH 7 5\r\n".to_owned(),
            ),
            examine("Work", 42),
            exchange(
                "UID FETCH 7,5 (UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)])".to_owned(),
                format!(
                    "* 1 FETCH (UID 7 BODY[HEADER.FIELDS (MESSAGE-ID)] {{{}}}\r\n{first})\r\n* 2 FETCH (UID 5 BODY[HEADER.FIELDS (MESSAGE-ID)] {{{}}}\r\n{second})\r\n",
                    first.len(),
                    second.len()
                ),
            ),
            exchange("UID MOVE 5,7 \"Archive\"".to_owned(), String::new()),
            examine("Archive", 99),
            exchange(
                "UID SEARCH HEADER Message-ID \"<two@example>\"".to_owned(),
                "* SEARCH 31\r\n".to_owned(),
            ),
            examine("Archive", 99),
            exchange(
                "UID SEARCH HEADER Message-ID \"<one@example>\"".to_owned(),
                "* SEARCH 30\r\n".to_owned(),
            ),
            examine("Work", 42),
            exchange("UID SEARCH ALL".to_owned(), "* SEARCH\r\n".to_owned()),
        ])
        .await;
        let relocated = move_folder_contents(&mut session, "Work", "Archive")
            .await
            .unwrap();
        drop(session);
        server.await.unwrap();
        assert_eq!(
            relocated,
            [
                FolderRelocation {
                    previous: location("Work", 42, 5),
                    locations: vec![location("Archive", 99, 31)],
                },
                FolderRelocation {
                    previous: location("Work", 42, 7),
                    locations: vec![location("Archive", 99, 30)],
                },
            ]
        );
    }
}
