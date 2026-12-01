use std::{collections::HashSet, fmt::Debug};

use async_imap::{
    Session,
    imap_proto::NameAttribute,
    types::{Capabilities, Capability, Name},
};
use futures_util::TryStreamExt;
use hotkey_engine::{MailboxKind, Role, provider::RemoteMailbox};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::{ImapError, mailbox_name::display_name};

const ROLE_PRIORITY: [Role; 8] = [
    Role::Inbox,
    Role::Sent,
    Role::Drafts,
    Role::Archive,
    Role::Spam,
    Role::Trash,
    Role::All,
    Role::Starred,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListedFolder {
    wire_name: String,
    special_use: Option<Role>,
    selectable: bool,
}

impl ListedFolder {
    fn read(name: &Name) -> Self {
        Self {
            wire_name: name.name().to_owned(),
            special_use: name.attributes().iter().find_map(special_use),
            selectable: !name.attributes().iter().any(is_unselectable),
        }
    }

    fn role(&self) -> Option<Role> {
        if self.wire_name.eq_ignore_ascii_case("INBOX") {
            Some(Role::Inbox)
        } else {
            self.special_use
        }
    }
}

fn special_use(attribute: &NameAttribute<'_>) -> Option<Role> {
    match attribute {
        NameAttribute::Sent => Some(Role::Sent),
        NameAttribute::Drafts => Some(Role::Drafts),
        NameAttribute::Archive => Some(Role::Archive),
        NameAttribute::Junk => Some(Role::Spam),
        NameAttribute::Trash => Some(Role::Trash),
        NameAttribute::All => Some(Role::All),
        NameAttribute::Flagged => Some(Role::Starred),
        _ => None,
    }
}

fn is_unselectable(attribute: &NameAttribute<'_>) -> bool {
    match attribute {
        NameAttribute::NoSelect => true,
        NameAttribute::Extension(name) => name.eq_ignore_ascii_case("\\NonExistent"),
        _ => false,
    }
}

const LIST_ALL: &str = "\"*\"";
const LIST_ALL_WITH_SPECIAL_USE: &str = "\"*\" RETURN (SPECIAL-USE)";

pub(crate) async fn discover<T>(session: &mut Session<T>) -> Result<Vec<RemoteMailbox>, ImapError>
where
    T: AsyncRead + AsyncWrite + Unpin + Debug + Send,
{
    let capabilities = session
        .capabilities()
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let pattern =
        if advertises(&capabilities, "SPECIAL-USE") && advertises(&capabilities, "LIST-EXTENDED") {
            LIST_ALL_WITH_SPECIAL_USE
        } else {
            LIST_ALL
        };
    let listed: Vec<Name> = session
        .list(Some(""), Some(pattern))
        .await
        .map_err(|error| ImapError::from_session(&error))?
        .try_collect()
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    let subscribed: HashSet<String> = session
        .lsub(Some(""), Some("*"))
        .await
        .map_err(|error| ImapError::from_session(&error))?
        .map_ok(|name| name.name().to_owned())
        .try_collect()
        .await
        .map_err(|error| ImapError::from_session(&error))?;
    Ok(select(
        listed.iter().map(ListedFolder::read).collect(),
        &subscribed,
    ))
}

pub(crate) fn advertises(capabilities: &Capabilities, wanted: &str) -> bool {
    capabilities.iter().any(|capability| {
        matches!(capability, Capability::Atom(name) if name.eq_ignore_ascii_case(wanted))
    })
}

fn select(mut listed: Vec<ListedFolder>, subscribed: &HashSet<String>) -> Vec<RemoteMailbox> {
    listed.sort_by(|a, b| a.wire_name.cmp(&b.wire_name));
    let mut claimed = Vec::new();
    let mut selected: Vec<(usize, RemoteMailbox)> = Vec::new();
    for folder in listed.into_iter().filter(|folder| folder.selectable) {
        if folder.role().is_none() && !subscribed.contains(&folder.wire_name) {
            continue;
        }
        let role = folder.role().filter(|role| !claimed.contains(role));
        claimed.extend(role);
        let priority = role
            .and_then(|role| ROLE_PRIORITY.iter().position(|&ranked| ranked == role))
            .unwrap_or(ROLE_PRIORITY.len());
        selected.push((
            priority,
            RemoteMailbox {
                name: display_name(&folder.wire_name),
                reference: folder.wire_name,
                role,
                kind: MailboxKind::Label,
                color: None,
            },
        ));
    }
    selected.sort_by_key(|(priority, _)| *priority);
    selected.into_iter().map(|(_, mailbox)| mailbox).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::HashSet;

    use async_imap::Client;
    use hotkey_engine::Role;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

    use super::{ListedFolder, discover, select};

    async fn scripted_server(stream: DuplexStream) -> Vec<String> {
        let mut stream = BufReader::new(stream);
        let mut commands = Vec::new();
        let mut line = String::new();
        while stream.read_line(&mut line).await.unwrap() > 0 {
            let (tag, command) = line.trim_end().split_once(' ').unwrap();
            let untagged = match command.split(' ').next().unwrap() {
                "CAPABILITY" => "* CAPABILITY IMAP4rev1 List-Extended special-use\r\n",
                "LIST" => concat!(
                    "* LIST () \"/\" INBOX\r\n",
                    "* LIST () \"/\" Work\r\n",
                    "* LIST (\\Sent) \"/\" Outgoing\r\n",
                ),
                "LSUB" => "* LSUB (\\Noselect) \"/\" Work\r\n",
                _ => "",
            };
            let reply = format!("{untagged}{tag} OK done\r\n");
            stream.write_all(reply.as_bytes()).await.unwrap();
            commands.push(command.to_owned());
            line.clear();
        }
        commands
    }

    #[tokio::test]
    async fn takes_selectability_from_list_and_asks_for_special_use() {
        let (client, server) = tokio::io::duplex(4096);
        let server = tokio::spawn(scripted_server(server));
        let mut session = Client::new(client)
            .login("alice", "synthetic-password")
            .await
            .map_err(|(error, _)| error)
            .unwrap();

        let mailboxes = discover(&mut session).await.unwrap();
        drop(session);

        let references: Vec<_> = mailboxes
            .iter()
            .map(|mailbox| mailbox.reference.as_str())
            .collect();
        assert_eq!(references, ["INBOX", "Outgoing", "Work"]);
        assert!(
            server
                .await
                .unwrap()
                .contains(&"LIST \"\" \"*\" RETURN (SPECIAL-USE)".to_owned())
        );
    }

    fn folder(wire_name: &str, special_use: Option<Role>) -> ListedFolder {
        ListedFolder {
            wire_name: wire_name.to_owned(),
            special_use,
            selectable: true,
        }
    }

    fn summary(listed: Vec<ListedFolder>, subscribed: &[&str]) -> Vec<(String, Option<Role>)> {
        let subscribed: HashSet<String> = subscribed.iter().map(|&name| name.to_owned()).collect();
        select(listed, &subscribed)
            .into_iter()
            .map(|mailbox| (mailbox.reference, mailbox.role))
            .collect()
    }

    #[test]
    fn keeps_inbox_special_use_and_subscribed_folders_in_priority_order() {
        let listed = vec![
            folder("Work", None),
            folder("Bin", Some(Role::Trash)),
            folder("Old", None),
            folder("Sent Items", Some(Role::Sent)),
            folder("Inbox", None),
            folder("Apples", None),
        ];
        assert_eq!(
            summary(listed, &["Work", "Apples"]),
            [
                ("Inbox".to_owned(), Some(Role::Inbox)),
                ("Sent Items".to_owned(), Some(Role::Sent)),
                ("Bin".to_owned(), Some(Role::Trash)),
                ("Apples".to_owned(), None),
                ("Work".to_owned(), None),
            ]
        );
    }

    #[test]
    fn skips_unselectable_folders_even_when_subscribed() {
        let mut parent = folder("Archive", Some(Role::Archive));
        parent.selectable = false;
        assert_eq!(summary(vec![parent], &["Archive"]), []);
    }

    #[test]
    fn keeps_every_special_use_folder_but_gives_a_role_to_only_one() {
        let listed = vec![
            folder("Sent B", Some(Role::Sent)),
            folder("Sent A", Some(Role::Sent)),
        ];
        assert_eq!(
            summary(listed, &[]),
            [
                ("Sent A".to_owned(), Some(Role::Sent)),
                ("Sent B".to_owned(), None),
            ]
        );
    }
}
