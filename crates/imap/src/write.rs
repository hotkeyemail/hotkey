use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Debug,
    num::NonZeroU32,
};

use async_imap::{
    Session,
    imap_proto::{MailboxDatum, Response, ResponseCode, Status, rfc4315::UidSetMember},
};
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
        // Set the flag on the source before it moves: the copy carries it to a
        // destination the server may not report, while setting it afterwards
        // would need a mapping that can be missing.
        if let Some(unread) = unread {
            set_unread(session, source, unread).await?;
        }
        match transfer(session, source, target, support).await? {
            Transfer::Copied {
                location,
                source_removed,
            } => {
                if source_removed {
                    consumed.insert(source.clone());
                    remaining.retain(|copy| copy != source);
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
            expunge_source(session, copy, capabilities.ok_or(ImapError::Protocol)?).await?;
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
        return Ok(if additions.is_empty() || unknown_destination {
            ApplyResult::Applied
        } else {
            ApplyResult::Obsolete
        });
    }
    let desired: BTreeSet<&str> = remaining
        .iter()
        .map(|copy| copy.scope.as_str())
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
    select_generation(
        session,
        &source.scope,
        Access::ReadOnly,
        source.uid_validity,
    )
    .await?;
    if !source_exists(session, source).await? {
        return Ok(Transfer::SourceVanished);
    }
    if !capabilities.atomic_move && !capabilities.uid_expunge {
        return Err(ImapError::WriteUnsupported);
    }
    select_generation(
        session,
        &source.scope,
        Access::ReadWrite,
        source.uid_validity,
    )
    .await?;
    let uid = source.uid.to_string();
    let quoted = quote(target).ok_or(ImapError::Protocol)?;
    let command = if capabilities.atomic_move {
        format!("UID MOVE {uid} {quoted}")
    } else {
        format!("UID COPY {uid} {quoted}")
    };
    let (copy, refused) = match transfer_command(session, command, 1).await? {
        CommandEnd::Ok(copy) => (copy, false),
        CommandEnd::Refused(copy) => (copy, true),
    };
    if capabilities.atomic_move {
        if refused && source_exists(session, source).await? {
            return Err(ImapError::WriteRefused);
        }
    } else {
        if refused {
            return Err(ImapError::WriteRefused);
        }
        store_flags(session, &uid, "+FLAGS.SILENT (\\Deleted)").await?;
        expunge(session, &uid).await?;
    }
    let location = copy.and_then(|copy| {
        copy.destinations
            .get(&source.uid.get())
            .and_then(|uid| NonZeroU32::new(*uid))
            .map(|uid| (copy.uid_validity, uid))
    });
    Ok(Transfer::Copied {
        location,
        source_removed: true,
    })
}

async fn expunge_source<T>(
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
    select_generation(session, &copy.scope, Access::ReadWrite, copy.uid_validity).await?;
    let uid = copy.uid.to_string();
    store_flags(session, &uid, "+FLAGS.SILENT (\\Deleted)").await?;
    expunge(session, &uid).await
}

async fn set_unread<T>(
    session: &mut Session<T>,
    copy: &StoredCopy,
    unread: bool,
) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    select_generation(session, &copy.scope, Access::ReadWrite, copy.uid_validity).await?;
    let query = if unread {
        "-FLAGS.SILENT (\\Seen)"
    } else {
        "+FLAGS.SILENT (\\Seen)"
    };
    store_flags(session, &copy.uid.to_string(), query).await
}

async fn store_flags<T>(session: &mut Session<T>, uids: &str, query: &str) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    session
        .run_command_and_check_ok(format!("UID STORE {uids} {query}"))
        .await
        .map_err(write_failure)
}

async fn expunge<T>(session: &mut Session<T>, uids: &str) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    session
        .run_command_and_check_ok(format!("UID EXPUNGE {uids}"))
        .await
        .map_err(write_failure)
}

#[derive(Debug, Clone, Copy)]
enum Access {
    ReadOnly,
    ReadWrite,
}

async fn select_generation<T>(
    session: &mut Session<T>,
    folder: &str,
    access: Access,
    expected: NonZeroU32,
) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    match access {
        Access::ReadOnly => {
            let mailbox = session
                .examine(folder)
                .await
                .map_err(|error| ImapError::from_session(&error))?;
            let uid_validity = mailbox
                .uid_validity
                .and_then(NonZeroU32::new)
                .ok_or(ImapError::Protocol)?;
            if uid_validity != expected {
                return Err(ImapError::StaleGeneration);
            }
            Ok(())
        }
        Access::ReadWrite => select_read_write(session, folder, expected).await,
    }
}

/// Selects a mailbox for writing, requiring both the expected generation and a
/// writable selection. `async-imap` discards the `[READ-ONLY]` code, so the
/// tagged completion is parsed here.
async fn select_read_write<T>(
    session: &mut Session<T>,
    folder: &str,
    expected: NonZeroU32,
) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let quoted = quote(folder).ok_or(ImapError::Protocol)?;
    session
        .run_command(format!("SELECT {quoted}"))
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let mut uid_validity = None;
    loop {
        let Some(data) = session
            .read_response()
            .await
            .map_err(|_| ImapError::ConnectionLost)?
        else {
            return Err(ImapError::ConnectionLost);
        };
        match data.parsed() {
            Response::Done {
                status, outcome, ..
            } => {
                return match status {
                    Status::Ok => {
                        if matches!(outcome.code.as_ref(), Some(ResponseCode::ReadOnly)) {
                            return Err(ImapError::WriteRefused);
                        }
                        let selected = uid_validity.ok_or(ImapError::Protocol)?;
                        if selected != expected {
                            Err(ImapError::StaleGeneration)
                        } else {
                            Ok(())
                        }
                    }
                    Status::No | Status::Bad => Err(ImapError::WriteRefused),
                    _ => Err(ImapError::Protocol),
                };
            }
            Response::Data {
                status: Status::Ok,
                outcome,
                ..
            } => {
                if let Some(ResponseCode::UidValidity(value)) = outcome.code.as_ref() {
                    uid_validity = NonZeroU32::new(*value);
                }
            }
            _ => {}
        }
    }
}

async fn fingerprint<T>(
    session: &mut Session<T>,
    folder: &str,
) -> Result<(Option<u32>, Option<u32>, u32), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let mailbox = session
        .examine(folder)
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    Ok((mailbox.uid_validity, mailbox.uid_next, mailbox.exists))
}

async fn source_exists<T>(session: &mut Session<T>, copy: &StoredCopy) -> Result<bool, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let found = snapshot::search(session, &format!("UID SEARCH UID {}", copy.uid)).await?;
    Ok(found.contains(&copy.uid))
}

#[derive(Debug, Clone)]
struct CopyUid {
    uid_validity: NonZeroU32,
    destinations: BTreeMap<u32, u32>,
}

enum CommandEnd {
    Ok(Option<CopyUid>),
    Refused(Option<CopyUid>),
}

async fn transfer_command<T>(
    session: &mut Session<T>,
    command: String,
    requested: usize,
) -> Result<CommandEnd, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    session
        .run_command(command)
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let mut copy = None;
    loop {
        let Some(data) = session
            .read_response()
            .await
            .map_err(|_| ImapError::ConnectionLost)?
        else {
            return Err(ImapError::ConnectionLost);
        };
        match data.parsed() {
            Response::Done {
                status, outcome, ..
            } => {
                if copy.is_none() {
                    copy = copy_uid(outcome.code.as_ref(), requested);
                }
                return match status {
                    Status::Ok => Ok(CommandEnd::Ok(copy)),
                    Status::No | Status::Bad => Ok(CommandEnd::Refused(copy)),
                    _ => Err(ImapError::Protocol),
                };
            }
            Response::Data {
                status: Status::Ok,
                outcome,
                ..
            } if copy.is_none() => {
                copy = copy_uid(outcome.code.as_ref(), requested);
            }
            _ => {}
        }
    }
}

fn copy_uid(code: Option<&ResponseCode<'_>>, requested: usize) -> Option<CopyUid> {
    let ResponseCode::CopyUid(uid_validity, sources, destinations) = code? else {
        return None;
    };
    let sources = expand(sources, requested)?;
    let destinations = expand(destinations, requested)?;
    if sources.len() != destinations.len() {
        return None;
    }
    Some(CopyUid {
        uid_validity: NonZeroU32::new(*uid_validity)?,
        destinations: sources.into_iter().zip(destinations).collect(),
    })
}

/// Expands a server-provided UID set, refusing one larger than the UIDs the client
/// requested. The server controls these ranges, so an oversized set must not
/// allocate.
fn expand(set: &[UidSetMember], requested: usize) -> Option<Vec<u32>> {
    let mut values = Vec::new();
    for member in set {
        match member {
            UidSetMember::Uid(uid) => {
                if values.len() >= requested.max(1) {
                    return None;
                }
                values.push(*uid);
            }
            UidSetMember::UidRange(range) => {
                let count = range.clone().count();
                if values.len() + count > requested.max(1) {
                    return None;
                }
                values.extend(range.clone());
            }
        }
    }
    Some(values)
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
    let quoted = quote(destination).ok_or(ImapError::Protocol)?;
    let mut relocated = Vec::new();
    let mut source_validity = None;
    let mut checked_support = false;
    for _ in 0..DELETE_ROUNDS {
        let snapshot = snapshot::read(session, folder).await?;
        if snapshot.uids_newest_first.is_empty() {
            return Ok(relocated);
        }
        // Without UIDPLUS the server returns no COPYUID, so a moved message
        // cannot be recorded at its destination. An empty folder needs no
        // capability at all.
        if !checked_support {
            if !capabilities.uid_expunge {
                return Err(ImapError::WriteUnsupported);
            }
            checked_support = true;
        }
        match source_validity {
            None => source_validity = Some(snapshot.uid_validity),
            Some(validity) if validity != snapshot.uid_validity => {
                return Err(ImapError::StaleGeneration);
            }
            Some(_) => {}
        }
        let uid_validity = snapshot.uid_validity;
        select_generation(session, folder, Access::ReadWrite, uid_validity).await?;
        let mut pending = snapshot.uids_newest_first;
        while !pending.is_empty() {
            let take = pending.len().min(fetch::UID_COMMAND_CHUNK);
            let batch: Vec<NonZeroU32> = pending.drain(..take).collect();
            let set = uid_set(&batch);
            let command = if capabilities.atomic_move {
                format!("UID MOVE {set} {quoted}")
            } else {
                format!("UID COPY {set} {quoted}")
            };
            let (copy, refused) = match transfer_command(session, command, batch.len()).await? {
                CommandEnd::Ok(copy) => (copy, false),
                CommandEnd::Refused(copy) => (copy, true),
            };
            if refused {
                return Err(ImapError::WriteRefused);
            }
            // Check the mapping before the source is touched: a move the client
            // cannot record must fail while the mail is still where it was.
            let copy = copy.ok_or(ImapError::WriteRefused)?;
            if !capabilities.atomic_move {
                store_flags(session, &set, "+FLAGS.SILENT (\\Deleted)").await?;
                expunge(session, &set).await?;
            }
            for uid in &batch {
                let destination_uid = copy
                    .destinations
                    .get(&uid.get())
                    .and_then(|uid| NonZeroU32::new(*uid))
                    .ok_or(ImapError::WriteRefused)?;
                relocated.push(FolderRelocation {
                    previous: RemoteLocation {
                        scope: folder.to_owned(),
                        reference: encode_reference(uid_validity, *uid),
                    },
                    locations: vec![RemoteLocation {
                        scope: destination.to_owned(),
                        reference: encode_reference(copy.uid_validity, destination_uid),
                    }],
                });
            }
        }
    }
    if snapshot::read(session, folder)
        .await?
        .uids_newest_first
        .is_empty()
    {
        return Ok(relocated);
    }
    Err(ImapError::WriteRefused)
}

fn mailbox(reference: &str, name: &str) -> RemoteMailbox {
    RemoteMailbox {
        reference: reference.to_owned(),
        name: name.to_owned(),
        role: None,
        kind: MailboxKind::Label,
        color: None,
    }
}

pub(crate) async fn create_mailbox<T>(
    session: &mut Session<T>,
    name: &str,
) -> Result<RemoteMailbox, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let wire = mailbox_name::wire_name(name);
    // A previous attempt may have created the mailbox and then failed to
    // subscribe it; after a restart only the remote state remains.
    if mailbox_exists(session, &wire).await? {
        subscribe_mailbox(session, &wire).await?;
        return Ok(mailbox(&wire, name));
    }
    match session.create(&wire).await {
        Ok(()) => {}
        Err(async_imap::error::Error::No(_)) => return Err(ImapError::WriteRefused),
        Err(error) => return Err(write_failure(error)),
    }
    Ok(mailbox(&wire, name))
}

pub(crate) async fn subscribe_mailbox<T>(
    session: &mut Session<T>,
    reference: &str,
) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    session.subscribe(reference).await.map_err(write_failure)
}

pub(crate) async fn mailbox_exists<T>(
    session: &mut Session<T>,
    reference: &str,
) -> Result<bool, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    Ok(confirmed_names(session)
        .await?
        .iter()
        .any(|listed| listed == reference))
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
    if wire == reference {
        return Ok(mailbox(&wire, name));
    }
    let listing = confirmed_listing(session).await?;
    // A rejected rename is only interpreted as a completed one below, so the
    // target name must be free beforehand.
    if listing.iter().any(|listed| listed.name == wire) {
        return Err(ImapError::WriteRefused);
    }
    // RENAME also renames inferior mailboxes; this adapter does not track the
    // children's references, and the server does not report them, so such a
    // rename is refused rather than leaving children behind.
    if has_children(&listing, reference) {
        return Err(ImapError::WriteRefused);
    }
    let before = fingerprint(session, reference).await?;
    match session.rename(reference, &wire).await {
        Ok(()) => subscribe_after_rename(session, &wire, reference).await?,
        Err(async_imap::error::Error::No(_)) => {
            let after = fingerprint(session, &wire).await.ok();
            let source_gone = !confirmed_names(session)
                .await?
                .iter()
                .any(|listed| listed == reference);
            if after != Some(before) || !source_gone {
                return Err(ImapError::WriteRefused);
            }
            subscribe_after_rename(session, &wire, reference).await?;
        }
        Err(error) => return Err(write_failure(error)),
    }
    Ok(mailbox(&wire, name))
}

/// Subscribes a just-renamed mailbox. A subscription failure would hide the
/// mailbox from discovery while the server keeps it renamed, so the rename is
/// rolled back to keep both sides consistent.
async fn subscribe_after_rename<T>(
    session: &mut Session<T>,
    wire: &str,
    previous: &str,
) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    match subscribe_mailbox(session, wire).await {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = session.rename(wire, previous).await;
            Err(error)
        }
    }
}

/// Renames a mailbox by wire name, without the checks a person-facing rename
/// makes. Used to move a folder away from its live name before deleting it.
pub(crate) async fn rename_raw<T>(
    session: &mut Session<T>,
    from: &str,
    to: &str,
) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    session.rename(from, to).await.map_err(write_failure)
}

pub(crate) async fn deselect<T>(session: &mut Session<T>) -> Result<(), ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    session
        .examine("INBOX")
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    Ok(())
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
            if confirmed_names(session)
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

async fn confirmed_names<T>(session: &mut Session<T>) -> Result<Vec<String>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    Ok(confirmed_listing(session)
        .await?
        .into_iter()
        .map(|listed| listed.name)
        .collect())
}

pub(crate) async fn mailbox_has_children<T>(
    session: &mut Session<T>,
    reference: &str,
) -> Result<bool, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let listing = confirmed_listing(session).await?;
    Ok(has_children(&listing, reference))
}

struct ListedMailbox {
    name: String,
    delimiter: Option<char>,
}

/// Whether a listed mailbox has inferiors, judging by its own hierarchy
/// delimiter: a flat mailbox (`NIL` delimiter) cannot have children, and a
/// listing may mix delimiters.
fn has_children(listing: &[ListedMailbox], reference: &str) -> bool {
    let Some(delimiter) = listing
        .iter()
        .find(|listed| listed.name == reference)
        .and_then(|listed| listed.delimiter)
    else {
        return false;
    };
    let prefix = format!("{reference}{delimiter}");
    listing
        .iter()
        .any(|listed| listed.name.starts_with(&prefix))
}

/// Lists every mailbox, requiring a successful tagged completion. A refusal
/// must not look like an empty mailbox set, because callers treat absence as
/// permission to drop local state.
async fn confirmed_listing<T>(session: &mut Session<T>) -> Result<Vec<ListedMailbox>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    session
        .run_command("LIST \"\" \"*\"")
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let mut listing = Vec::new();
    loop {
        let Some(data) = session
            .read_response()
            .await
            .map_err(|_| ImapError::ConnectionLost)?
        else {
            return Err(ImapError::ConnectionLost);
        };
        match data.parsed() {
            Response::Done { status, .. } => {
                return match status {
                    Status::Ok => Ok(listing),
                    Status::No | Status::Bad => Err(ImapError::WriteRefused),
                    _ => Err(ImapError::Protocol),
                };
            }
            Response::MailboxData(MailboxDatum::List(listed)) => {
                listing.push(ListedMailbox {
                    name: listed.name.as_ref().to_owned(),
                    delimiter: listed
                        .delimiter
                        .as_deref()
                        .and_then(|delimiter| delimiter.chars().next()),
                });
            }
            _ => {}
        }
    }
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
    let values: BTreeSet<u32> = uids.iter().map(|uid| uid.get()).collect();
    let mut parts = Vec::new();
    let mut iter = values.into_iter().peekable();
    while let Some(start) = iter.next() {
        let mut end = start;
        while let Some(next) = iter.peek() {
            if end.checked_add(1) != Some(*next) {
                break;
            }
            end = *next;
            iter.next();
        }
        if start == end {
            parts.push(start.to_string());
        } else {
            parts.push(format!("{start}:{end}"));
        }
    }
    parts.join(",")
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

    fn refused(expected: String, untagged: String) -> Exchange {
        (expected, untagged, "NO")
    }

    fn capabilities(advertised: &str) -> Exchange {
        exchange(
            "CAPABILITY".to_owned(),
            format!("* CAPABILITY IMAP4rev1 {advertised}\r\n"),
        )
    }

    fn examine(folder: &str, validity: u32) -> Exchange {
        exchange(
            format!("EXAMINE \"{folder}\""),
            format!("* OK [UIDVALIDITY {validity}] current generation\r\n"),
        )
    }

    fn select(folder: &str, validity: u32) -> Exchange {
        exchange(
            format!("SELECT \"{folder}\""),
            format!("* OK [UIDVALIDITY {validity}] current generation\r\n"),
        )
    }

    fn found(uid: u32) -> Exchange {
        exchange(
            format!("UID SEARCH UID {uid}"),
            format!("* SEARCH {uid}\r\n"),
        )
    }

    fn vanished(uid: u32) -> Exchange {
        exchange(format!("UID SEARCH UID {uid}"), "* SEARCH\r\n".to_owned())
    }

    fn moved(source: &str, destinations: &str, validity: u32) -> Exchange {
        exchange(
            format!("UID MOVE {source} \"Archive\""),
            format!("* OK [COPYUID {validity} {source} {destinations}] moved\r\n"),
        )
    }

    fn copied(source: &str, destinations: &str, validity: u32) -> Exchange {
        exchange(
            format!("UID COPY {source} \"Archive\""),
            format!("* OK [COPYUID {validity} {source} {destinations}] copied\r\n"),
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

    #[test]
    fn compacts_contiguous_uids_into_ranges() {
        let uids = [1_u32, 2, 3, 7, 9, 10].map(|uid| NonZeroU32::new(uid).unwrap());
        assert_eq!(uid_set(&uids), "1:3,7,9:10");
    }

    #[tokio::test]
    async fn sets_read_state_on_the_source_copy() {
        let (mut session, server) = scripted(vec![
            login(),
            select("Work", 42),
            exchange(
                "UID STORE 7 +FLAGS.SILENT (\\Seen)".to_owned(),
                String::new(),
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
            found(7),
            select("Work", 42),
            moved("7", "3", 99),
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
    async fn copies_and_expunges_using_the_server_uid_mapping() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("UIDPLUS"),
            examine("Work", 42),
            found(7),
            select("Work", 42),
            copied("7", "9", 99),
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
        server.await.unwrap();
        assert_eq!(
            result,
            ApplyResult::Relocated(vec![location("Archive", 99, 9)])
        );
    }

    #[tokio::test]
    async fn refuses_before_copying_when_the_server_cannot_expunge() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("IDLE"),
            examine("Work", 42),
            found(7),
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
        let commands = server.await.unwrap();
        assert_eq!(result, Err(ImapError::WriteUnsupported));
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
            vanished(7),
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
            found(7),
            select("Work", 42),
            refused("UID MOVE 7 \"Archive\"".to_owned(), String::new()),
            found(7),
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
    async fn creates_a_folder_with_an_encoded_name() {
        let (mut session, server) = scripted(vec![
            login(),
            exchange(
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Work\"\r\n".to_owned(),
            ),
            exchange("CREATE \"Entw&APw-rfe\"".to_owned(), String::new()),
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
            refused("DELETE \"Old\"".to_owned(), String::new()),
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
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Entw&APw-rfe\"\r\n".to_owned(),
            ),
            examine("Entw&APw-rfe", 42),
            exchange(
                "RENAME \"Entw&APw-rfe\" \"Entw&APw-rfe 2\"".to_owned(),
                String::new(),
            ),
            exchange("SUBSCRIBE \"Entw&APw-rfe 2\"".to_owned(), String::new()),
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
    async fn recovers_a_rename_the_server_completed_without_saying_so() {
        let (mut session, server) = scripted(vec![
            login(),
            exchange(
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Work\"\r\n".to_owned(),
            ),
            examine("Work", 42),
            refused("RENAME \"Work\" \"Projects\"".to_owned(), String::new()),
            examine("Projects", 42),
            exchange(
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Projects\"\r\n".to_owned(),
            ),
            exchange("SUBSCRIBE \"Projects\"".to_owned(), String::new()),
        ])
        .await;
        let renamed = rename_mailbox(&mut session, "Work", "Projects")
            .await
            .unwrap();
        drop(session);
        server.await.unwrap();
        assert_eq!(renamed.reference, "Projects");
    }

    #[tokio::test]
    async fn refuses_a_rename_it_cannot_verify() {
        let (mut session, server) = scripted(vec![
            login(),
            exchange(
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Work\"\r\n".to_owned(),
            ),
            examine("Work", 42),
            refused("RENAME \"Work\" \"Projects\"".to_owned(), String::new()),
            examine("Projects", 43),
            exchange(
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Work\"\r\n* LIST () \"/\" \"Projects\"\r\n".to_owned(),
            ),
        ])
        .await;
        let result = rename_mailbox(&mut session, "Work", "Projects").await;
        drop(session);
        server.await.unwrap();
        assert_eq!(result, Err(ImapError::WriteRefused));
    }

    #[tokio::test]
    async fn refuses_a_rename_when_the_target_exists() {
        let (mut session, server) = scripted(vec![
            login(),
            exchange(
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Work\"\r\n* LIST () \"/\" \"Projects\"\r\n".to_owned(),
            ),
        ])
        .await;
        let result = rename_mailbox(&mut session, "Work", "Projects").await;
        drop(session);
        server.await.unwrap();
        assert_eq!(result, Err(ImapError::WriteRefused));
    }

    #[tokio::test]
    async fn refuses_a_rename_that_would_rename_children() {
        let (mut session, server) = scripted(vec![
            login(),
            exchange(
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Work\"\r\n* LIST () \"/\" \"Work/2025\"\r\n".to_owned(),
            ),
        ])
        .await;
        let result = rename_mailbox(&mut session, "Work", "Projects").await;
        drop(session);
        server.await.unwrap();
        assert_eq!(result, Err(ImapError::WriteRefused));
    }

    #[tokio::test]
    async fn subscribes_an_existing_mailbox_instead_of_creating_it() {
        let (mut session, server) = scripted(vec![
            login(),
            exchange(
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Entw&APw-rfe\"\r\n".to_owned(),
            ),
            exchange("SUBSCRIBE \"Entw&APw-rfe\"".to_owned(), String::new()),
        ])
        .await;
        let created = create_mailbox(&mut session, "Entwürfe").await.unwrap();
        drop(session);
        let commands = server.await.unwrap();
        assert_eq!(created.reference, "Entw&APw-rfe");
        assert!(!commands.iter().any(|command| command.starts_with("CREATE")));
    }

    #[tokio::test]
    async fn judges_children_by_the_source_mailbox_delimiter() {
        let (mut session, server) = scripted(vec![
            login(),
            exchange(
                "LIST \"\" \"*\"".to_owned(),
                "* LIST () \"/\" \"Work\"\r\n* LIST () \".\" \"Work.x\"\r\n".to_owned(),
            ),
            examine("Work", 42),
            exchange("RENAME \"Work\" \"Projects\"".to_owned(), String::new()),
            exchange("SUBSCRIBE \"Projects\"".to_owned(), String::new()),
        ])
        .await;
        let renamed = rename_mailbox(&mut session, "Work", "Projects")
            .await
            .unwrap();
        drop(session);
        server.await.unwrap();
        assert_eq!(renamed.reference, "Projects");
    }

    #[tokio::test]
    async fn returns_an_empty_receipt_without_uidplus_for_an_empty_folder() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("IDLE"),
            examine("Work", 42),
            exchange("UID SEARCH ALL".to_owned(), "* SEARCH\r\n".to_owned()),
        ])
        .await;
        let relocated = move_folder_contents(&mut session, "Work", "Archive")
            .await
            .unwrap();
        drop(session);
        server.await.unwrap();
        assert!(relocated.is_empty());
    }

    #[tokio::test]
    async fn moves_every_message_out_before_reporting_relocations() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("UIDPLUS MOVE"),
            examine("Work", 42),
            exchange("UID SEARCH ALL".to_owned(), "* SEARCH 7 5\r\n".to_owned()),
            select("Work", 42),
            moved("5,7", "30,31", 99),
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
                    previous: location("Work", 42, 7),
                    locations: vec![location("Archive", 99, 31)],
                },
                FolderRelocation {
                    previous: location("Work", 42, 5),
                    locations: vec![location("Archive", 99, 30)],
                },
            ]
        );
    }

    #[tokio::test]
    async fn reports_relocations_from_the_server_mapping() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("UIDPLUS"),
            examine("Work", 42),
            exchange("UID SEARCH ALL".to_owned(), "* SEARCH 8\r\n".to_owned()),
            select("Work", 42),
            copied("8", "12", 99),
            exchange(
                "UID STORE 8 +FLAGS.SILENT (\\Deleted)".to_owned(),
                String::new(),
            ),
            exchange("UID EXPUNGE 8".to_owned(), String::new()),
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
            [FolderRelocation {
                previous: location("Work", 42, 8),
                locations: vec![location("Archive", 99, 12)],
            }]
        );
    }

    #[tokio::test]
    async fn keeps_the_folder_when_a_move_mapping_is_missing() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("UIDPLUS MOVE"),
            examine("Work", 42),
            exchange("UID SEARCH ALL".to_owned(), "* SEARCH 8\r\n".to_owned()),
            select("Work", 42),
            exchange("UID MOVE 8 \"Archive\"".to_owned(), String::new()),
        ])
        .await;
        let result = move_folder_contents(&mut session, "Work", "Archive").await;
        drop(session);
        let commands = server.await.unwrap();
        assert_eq!(result, Err(ImapError::WriteRefused));
        assert!(
            !commands
                .iter()
                .any(|command| command.starts_with("UID EXPUNGE"))
        );
    }

    #[tokio::test]
    async fn refuses_a_drain_that_changes_generation_between_rounds() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("UIDPLUS MOVE"),
            examine("Work", 42),
            exchange("UID SEARCH ALL".to_owned(), "* SEARCH 8\r\n".to_owned()),
            select("Work", 42),
            moved("8", "12", 99),
            examine("Work", 43),
            exchange("UID SEARCH ALL".to_owned(), "* SEARCH 3\r\n".to_owned()),
        ])
        .await;
        let result = move_folder_contents(&mut session, "Work", "Archive").await;
        drop(session);
        server.await.unwrap();
        assert_eq!(result, Err(ImapError::StaleGeneration));
    }

    #[tokio::test]
    async fn add_only_move_replaces_the_source_location() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("MOVE"),
            examine("Work", 42),
            found(7),
            select("Work", 42),
            moved("7", "3", 99),
        ])
        .await;
        let result = apply(
            &mut session,
            &operation(
                &[location("Work", 42, 7)],
                vec![RemoteDelta::AddMailbox("Archive".to_owned())],
            ),
        )
        .await
        .unwrap();
        drop(session);
        server.await.unwrap();
        assert_eq!(
            result,
            ApplyResult::Relocated(vec![location("Archive", 99, 3)])
        );
    }

    #[tokio::test]
    async fn sets_a_flag_on_the_source_before_an_unmapped_move() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("MOVE"),
            select("Work", 42),
            exchange(
                "UID STORE 7 -FLAGS.SILENT (\\Seen)".to_owned(),
                String::new(),
            ),
            examine("Work", 42),
            found(7),
            select("Work", 42),
            exchange("UID MOVE 7 \"Archive\"".to_owned(), String::new()),
        ])
        .await;
        let result = apply(
            &mut session,
            &operation(
                &[location("Work", 42, 7)],
                vec![
                    RemoteDelta::RemoveMailbox("Work".to_owned()),
                    RemoteDelta::AddMailbox("Archive".to_owned()),
                    RemoteDelta::SetUnread(true),
                ],
            ),
        )
        .await
        .unwrap();
        drop(session);
        let commands = server.await.unwrap();
        assert_eq!(result, ApplyResult::Applied);
        assert!(
            commands
                .iter()
                .position(|command| command.starts_with("UID STORE 7 "))
                < commands
                    .iter()
                    .position(|command| command.starts_with("UID MOVE 7 "))
        );
    }

    #[tokio::test]
    async fn keeps_a_move_without_a_mapping_as_applied() {
        let (mut session, server) = scripted(vec![
            login(),
            capabilities("MOVE"),
            examine("Work", 42),
            found(7),
            select("Work", 42),
            exchange("UID MOVE 7 \"Archive\"".to_owned(), String::new()),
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
        assert_eq!(result, ApplyResult::Applied);
    }
}
