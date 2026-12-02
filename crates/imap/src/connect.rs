use std::{num::NonZeroU32, time::Duration};

use async_imap::{
    Client, Session,
    imap_proto::{Capability, Response, Status},
};
use hotkey_engine::provider::{ApplyResult, FolderRelocation, RemoteMailbox, RemoteOperation};
use tokio::{io::AsyncWriteExt, net::TcpStream, time::timeout};
use tokio_native_tls::{TlsConnector, TlsStream, native_tls};

use crate::{
    ImapError, MailboxSnapshot,
    fetch::{self, FetchedHead, FetchedMessage, MailboxCounts, Summary},
    folders, snapshot, write,
};

const SETUP_TIMEOUT: Duration = Duration::from_secs(30);
const TEARDOWN_TIMEOUT: Duration = Duration::from_secs(10);
const PRE_LOGIN_TAG: &str = "hk1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    ImplicitTls,
    StartTls,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub extra_root_certificate: Option<Vec<u8>>,
}

#[derive(Clone)]
pub struct Credentials {
    pub username: String,
    pub password: String,
}

#[derive(Debug)]
pub struct Connection {
    pub session: Session<TlsStream<TcpStream>>,
}

impl Connection {
    pub async fn open(
        server: &ServerSettings,
        credentials: &Credentials,
    ) -> Result<Self, ImapError> {
        timeout(SETUP_TIMEOUT, Self::establish(server, credentials))
            .await
            .map_err(|_| ImapError::TimedOut)?
    }

    async fn establish(
        server: &ServerSettings,
        credentials: &Credentials,
    ) -> Result<Self, ImapError> {
        let connector = connector(server)?;
        let tcp = TcpStream::connect((server.host.as_str(), server.port))
            .await
            .map_err(|_| ImapError::Unreachable)?;
        let mut client = match server.security {
            Security::ImplicitTls => {
                let mut client = Client::new(encrypt(&connector, &server.host, tcp).await?);
                read_greeting(&mut client).await?;
                client
            }
            Security::StartTls => {
                let mut plaintext = Client::new(tcp);
                read_greeting(&mut plaintext).await?;
                plaintext
                    .run_command_and_check_ok("STARTTLS", None)
                    .await
                    .map_err(|_| ImapError::StartTlsUnavailable)?;
                Client::new(encrypt(&connector, &server.host, plaintext.into_inner()).await?)
            }
        };
        refuse_disabled_login(&mut client).await?;
        let session = client
            .login(&credentials.username, &credentials.password)
            .await
            .map_err(|(error, _)| ImapError::from_login(&error))?;
        Ok(Self { session })
    }

    pub async fn mailboxes(&mut self) -> Result<Vec<RemoteMailbox>, ImapError> {
        folders::discover(&mut self.session).await
    }

    pub async fn mailbox_snapshot(&mut self, mailbox: &str) -> Result<MailboxSnapshot, ImapError> {
        snapshot::read(&mut self.session, mailbox).await
    }

    pub async fn uid_page(
        &mut self,
        mailbox: &str,
        before: Option<NonZeroU32>,
        limit: usize,
    ) -> Result<MailboxSnapshot, ImapError> {
        snapshot::page(&mut self.session, mailbox, before, limit).await
    }

    pub async fn summaries(
        &mut self,
        mailbox: &str,
        uid_validity: NonZeroU32,
        uids: &[NonZeroU32],
    ) -> Result<Vec<Summary>, ImapError> {
        fetch::summaries(&mut self.session, mailbox, uid_validity, uids).await
    }

    pub async fn heads(
        &mut self,
        mailbox: &str,
        uid_validity: NonZeroU32,
        uids: &[NonZeroU32],
    ) -> Result<Vec<FetchedHead>, ImapError> {
        fetch::heads(&mut self.session, mailbox, uid_validity, uids).await
    }

    pub async fn message(
        &mut self,
        mailbox: &str,
        uid_validity: NonZeroU32,
        uid: NonZeroU32,
    ) -> Result<Option<FetchedMessage>, ImapError> {
        fetch::message(&mut self.session, mailbox, uid_validity, uid).await
    }

    pub async fn raw(
        &mut self,
        mailbox: &str,
        uid_validity: NonZeroU32,
        uid: NonZeroU32,
    ) -> Result<Option<Vec<u8>>, ImapError> {
        fetch::raw(&mut self.session, mailbox, uid_validity, uid).await
    }

    pub async fn mailbox_counts(&mut self, mailbox: &str) -> Result<MailboxCounts, ImapError> {
        fetch::counts(&mut self.session, mailbox).await
    }

    pub async fn flags(
        &mut self,
        mailbox: &str,
        uid_validity: NonZeroU32,
        uids: &[NonZeroU32],
    ) -> Result<Vec<(NonZeroU32, bool)>, ImapError> {
        fetch::flags(&mut self.session, mailbox, uid_validity, uids).await
    }

    pub async fn apply(&mut self, operation: &RemoteOperation) -> Result<ApplyResult, ImapError> {
        write::apply(&mut self.session, operation).await
    }

    pub async fn create_folder(&mut self, name: &str) -> Result<RemoteMailbox, ImapError> {
        write::create_mailbox(&mut self.session, name).await
    }

    pub async fn subscribe_mailbox(&mut self, reference: &str) -> Result<(), ImapError> {
        write::subscribe_mailbox(&mut self.session, reference).await
    }

    pub async fn mailbox_exists(&mut self, reference: &str) -> Result<bool, ImapError> {
        write::mailbox_exists(&mut self.session, reference).await
    }

    pub async fn mailbox_has_children(&mut self, reference: &str) -> Result<bool, ImapError> {
        write::mailbox_has_children(&mut self.session, reference).await
    }

    pub async fn rename_folder(
        &mut self,
        reference: &str,
        name: &str,
    ) -> Result<RemoteMailbox, ImapError> {
        write::rename_mailbox(&mut self.session, reference, name).await
    }

    pub async fn rename_mailbox_raw(&mut self, from: &str, to: &str) -> Result<(), ImapError> {
        write::rename_raw(&mut self.session, from, to).await
    }

    pub async fn deselect(&mut self) -> Result<(), ImapError> {
        write::deselect(&mut self.session).await
    }

    pub async fn delete_mailbox(&mut self, reference: &str) -> Result<(), ImapError> {
        write::delete_mailbox(&mut self.session, reference).await
    }

    pub async fn move_folder_contents(
        &mut self,
        folder: &str,
        destination: &str,
    ) -> Result<Vec<FolderRelocation>, ImapError> {
        write::move_folder_contents(&mut self.session, folder, destination).await
    }

    pub async fn close(mut self) -> Result<(), ImapError> {
        timeout(TEARDOWN_TIMEOUT, self.session.logout())
            .await
            .map_err(|_| ImapError::TimedOut)?
            .map_err(|error| ImapError::from_session(&error))
    }
}

fn connector(server: &ServerSettings) -> Result<TlsConnector, ImapError> {
    let mut builder = native_tls::TlsConnector::builder();
    builder.min_protocol_version(Some(native_tls::Protocol::Tlsv12));
    if let Some(pem) = &server.extra_root_certificate {
        builder.add_root_certificate(
            native_tls::Certificate::from_pem(pem).map_err(|_| ImapError::UntrustedConnection)?,
        );
    }
    builder
        .build()
        .map(TlsConnector::from)
        .map_err(|_| ImapError::UntrustedConnection)
}

async fn encrypt(
    connector: &TlsConnector,
    host: &str,
    tcp: TcpStream,
) -> Result<TlsStream<TcpStream>, ImapError> {
    connector
        .connect(host, tcp)
        .await
        .map_err(|_| ImapError::UntrustedConnection)
}

async fn read_greeting<T>(client: &mut Client<T>) -> Result<(), ImapError>
where
    T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + std::fmt::Debug + Send,
{
    let greeting = client
        .read_response()
        .await
        .map_err(|_| ImapError::ConnectionLost)?
        .ok_or(ImapError::ConnectionLost)?;
    match greeting.parsed() {
        Response::Data {
            status: Status::Ok, ..
        } => Ok(()),
        Response::Data {
            status: Status::Bye,
            ..
        } => Err(ImapError::ServerUnavailable),
        _ => Err(ImapError::Protocol),
    }
}

async fn refuse_disabled_login(client: &mut Client<TlsStream<TcpStream>>) -> Result<(), ImapError> {
    let command = format!("{PRE_LOGIN_TAG} CAPABILITY\r\n");
    let stream = client.get_mut();
    stream
        .write_all(command.as_bytes())
        .await
        .map_err(|_| ImapError::ConnectionLost)?;
    stream
        .flush()
        .await
        .map_err(|_| ImapError::ConnectionLost)?;
    let mut disabled = false;
    loop {
        let reply = client
            .read_response()
            .await
            .map_err(|_| ImapError::ConnectionLost)?
            .ok_or(ImapError::ConnectionLost)?;
        match reply.parsed() {
            Response::Capabilities(capabilities) => {
                disabled |= capabilities.iter().any(|capability| {
                    matches!(capability, Capability::Atom(name) if name.eq_ignore_ascii_case("LOGINDISABLED"))
                });
            }
            Response::Done { tag, status, .. } if tag.0 == PRE_LOGIN_TAG => {
                return match status {
                    Status::Ok if disabled => Err(ImapError::LoginDisabled),
                    Status::Ok => Ok(()),
                    _ => Err(ImapError::Protocol),
                };
            }
            _ => {}
        }
    }
}
