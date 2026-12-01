use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

use hotkey_engine::AccountId;
use hotkey_mail::{MailRuntime, PushChannel};
use hotkey_relay_client::{ConnectError, RelayEndpoint, RelayEvent, RelaySession, SessionEnd};

pub type PortFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait SessionPort: Send {
    fn next_event(&mut self) -> PortFuture<'_, Result<RelayEvent, SessionEnd>>;
}

pub trait Connector: Send + Sync + 'static {
    fn connect(
        &self,
        id_token: String,
    ) -> PortFuture<'_, Result<Box<dyn SessionPort>, ConnectError>>;
}

pub trait Mailboxes: Send + Sync + 'static {
    fn push_channel(&self, account: AccountId) -> Option<Arc<dyn PushChannel>>;
    fn request_sync(&self, account: AccountId) -> PortFuture<'_, ()>;
}

impl SessionPort for RelaySession {
    fn next_event(&mut self) -> PortFuture<'_, Result<RelayEvent, SessionEnd>> {
        Box::pin(RelaySession::next_event(self))
    }
}

pub struct RelayConnector {
    endpoint: RelayEndpoint,
    heartbeat_timeout: Duration,
}

impl RelayConnector {
    pub fn new(endpoint: RelayEndpoint, heartbeat_timeout: Duration) -> Self {
        Self {
            endpoint,
            heartbeat_timeout,
        }
    }
}

impl Connector for RelayConnector {
    fn connect(
        &self,
        id_token: String,
    ) -> PortFuture<'_, Result<Box<dyn SessionPort>, ConnectError>> {
        Box::pin(async move {
            let session =
                RelaySession::connect(&self.endpoint, &id_token, self.heartbeat_timeout).await?;
            Ok(Box::new(session) as Box<dyn SessionPort>)
        })
    }
}

pub struct RuntimeMailboxes {
    mail: Arc<MailRuntime>,
}

impl RuntimeMailboxes {
    pub fn new(mail: Arc<MailRuntime>) -> Self {
        Self { mail }
    }
}

impl Mailboxes for RuntimeMailboxes {
    fn push_channel(&self, account: AccountId) -> Option<Arc<dyn PushChannel>> {
        self.mail.accounts().push_channel(account)
    }

    fn request_sync(&self, account: AccountId) -> PortFuture<'_, ()> {
        Box::pin(self.mail.engine().sync_now(account))
    }
}
