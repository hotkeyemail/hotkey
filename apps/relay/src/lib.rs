mod google;
mod server;
pub use server::{Config, ConfigError, run};

use std::collections::HashMap;
use std::num::NonZeroUsize;
use tokio::sync::mpsc::{Sender, error::TrySendError};

#[derive(Clone, Eq, Hash, PartialEq)]
pub struct Mailbox(String);

impl Mailbox {
    pub fn parse(value: &str) -> Option<Self> {
        if value.is_empty()
            || value.len() > 320
            || !value.is_ascii()
            || value
                .bytes()
                .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
        {
            return None;
        }
        let (local, domain) = value.split_once('@')?;
        if local.is_empty() || domain.is_empty() || domain.contains('@') {
            return None;
        }
        Some(Self(value.to_ascii_lowercase()))
    }
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub enum Provider {
    Gmail,
    Outlook,
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub struct RoutingKey {
    provider: Provider,
    identity: String,
}

impl RoutingKey {
    pub fn gmail(mailbox: Mailbox) -> Self {
        Self {
            provider: Provider::Gmail,
            identity: mailbox.0,
        }
    }

    pub fn outlook(identity: &str) -> Option<Self> {
        if identity.is_empty() || identity.len() > 512 || identity.chars().any(char::is_control) {
            return None;
        }
        Some(Self {
            provider: Provider::Outlook,
            identity: identity.to_owned(),
        })
    }
}

#[derive(Clone, Copy)]
pub struct SessionLimits {
    total: NonZeroUsize,
    per_account: NonZeroUsize,
}

impl SessionLimits {
    pub fn new(total: NonZeroUsize, per_account: NonZeroUsize) -> Option<Self> {
        (per_account <= total).then_some(Self { total, per_account })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistrationError {
    DuplicateSession,
    Capacity,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub struct SessionId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Changed;

pub struct Sessions {
    mailboxes: HashMap<RoutingKey, HashMap<SessionId, Sender<Changed>>>,
    limits: SessionLimits,
}

impl Sessions {
    pub fn new(limits: SessionLimits) -> Self {
        Self {
            mailboxes: HashMap::new(),
            limits,
        }
    }

    pub fn register(
        &mut self,
        mailbox: RoutingKey,
        id: SessionId,
        sender: Sender<Changed>,
    ) -> Result<(), RegistrationError> {
        if self
            .mailboxes
            .values()
            .any(|sessions| sessions.contains_key(&id))
        {
            return Err(RegistrationError::DuplicateSession);
        }
        let total: usize = self.mailboxes.values().map(HashMap::len).sum();
        let account = self.mailboxes.get(&mailbox).map_or(0, HashMap::len);
        if total >= self.limits.total.get() || account >= self.limits.per_account.get() {
            return Err(RegistrationError::Capacity);
        }
        self.mailboxes
            .entry(mailbox)
            .or_default()
            .insert(id, sender);
        Ok(())
    }

    pub fn remove(&mut self, mailbox: &RoutingKey, id: SessionId) {
        if let Some(sessions) = self.mailboxes.get_mut(mailbox) {
            sessions.remove(&id);
            if sessions.is_empty() {
                self.mailboxes.remove(mailbox);
            }
        }
    }

    pub fn notify(&mut self, mailbox: &RoutingKey) {
        if let Some(sessions) = self.mailboxes.get_mut(mailbox) {
            sessions.retain(|_, sender| match sender.try_send(Changed) {
                Ok(()) | Err(TrySendError::Full(_)) => true,
                Err(TrySendError::Closed(_)) => false,
            });
            if sessions.is_empty() {
                self.mailboxes.remove(mailbox);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Changed, Mailbox, RegistrationError, RoutingKey, SessionId, SessionLimits, Sessions,
    };
    use std::num::NonZeroUsize;
    use tokio::sync::mpsc::{channel, error::TryRecvError};

    fn sessions(total: usize, per_account: usize) -> Sessions {
        Sessions::new(
            SessionLimits::new(
                NonZeroUsize::new(total).expect("valid synthetic fixture"),
                NonZeroUsize::new(per_account).expect("valid synthetic fixture"),
            )
            .expect("valid synthetic fixture"),
        )
    }

    fn gmail(value: &str) -> RoutingKey {
        RoutingKey::gmail(Mailbox::parse(value).expect("valid synthetic fixture"))
    }

    #[test]
    fn routes_to_matching_sessions_and_coalesces_bursts() {
        let mailbox = gmail("Alice@example.test");
        let same = gmail("alice@EXAMPLE.test");
        let other = gmail("bob@example.test");
        let (first, mut first_rx) = channel(1);
        let (second, mut second_rx) = channel(1);
        let (unrelated, mut unrelated_rx) = channel(1);
        let mut sessions = sessions(10, 3);
        assert_eq!(
            sessions.register(mailbox.clone(), SessionId(1), first),
            Ok(())
        );
        assert_eq!(
            sessions.register(mailbox.clone(), SessionId(2), second),
            Ok(())
        );
        assert_eq!(sessions.register(other, SessionId(3), unrelated), Ok(()));
        sessions.notify(&same);
        sessions.notify(&same);
        assert_eq!(first_rx.try_recv(), Ok(Changed));
        assert_eq!(first_rx.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(second_rx.try_recv(), Ok(Changed));
        assert_eq!(unrelated_rx.try_recv(), Err(TryRecvError::Empty));
        sessions.remove(&mailbox, SessionId(1));
        sessions.notify(&mailbox);
        assert_eq!(first_rx.try_recv(), Err(TryRecvError::Disconnected));
        assert_eq!(second_rx.try_recv(), Ok(Changed));
    }

    #[test]
    fn rejects_invalid_mailboxes_and_duplicate_session_ids() {
        for value in [
            "",
            "a@",
            "@example.test",
            "a@b@c",
            "a b@example.test",
            "é@example.test",
        ] {
            assert!(Mailbox::parse(value).is_none());
        }
        let mailbox = gmail("a@example.test");
        let (sender, mut receiver) = channel(1);
        let (duplicate, _) = channel(1);
        let mut sessions = sessions(10, 3);
        assert_eq!(
            sessions.register(mailbox.clone(), SessionId(1), sender),
            Ok(())
        );
        assert_eq!(
            sessions.register(mailbox.clone(), SessionId(1), duplicate),
            Err(RegistrationError::DuplicateSession)
        );
        sessions.notify(&mailbox);
        assert_eq!(receiver.try_recv(), Ok(Changed));
    }
    #[test]
    fn isolates_providers_and_releases_capacity_after_disconnect() {
        let gmail = gmail("alice@example.test");
        let outlook = RoutingKey::outlook("alice@example.test").expect("valid synthetic fixture");
        let mut sessions = sessions(2, 1);
        let (google_tx, mut google_rx) = channel(1);
        let (microsoft_tx, mut microsoft_rx) = channel(1);
        assert_eq!(
            sessions.register(gmail.clone(), SessionId(1), google_tx),
            Ok(())
        );
        let (extra, _) = channel(1);
        assert_eq!(
            sessions.register(gmail.clone(), SessionId(2), extra),
            Err(RegistrationError::Capacity)
        );
        let (duplicate, _) = channel(1);
        assert_eq!(
            sessions.register(outlook.clone(), SessionId(1), duplicate),
            Err(RegistrationError::DuplicateSession)
        );
        assert_eq!(
            sessions.register(outlook.clone(), SessionId(2), microsoft_tx),
            Ok(())
        );
        sessions.notify(&gmail);
        assert_eq!(google_rx.try_recv(), Ok(Changed));
        assert_eq!(microsoft_rx.try_recv(), Err(TryRecvError::Empty));
        drop(google_rx);
        sessions.notify(&gmail);
        let (replacement, mut replacement_rx) = channel(1);
        assert_eq!(
            sessions.register(gmail.clone(), SessionId(3), replacement),
            Ok(())
        );
        sessions.notify(&outlook);
        assert_eq!(microsoft_rx.try_recv(), Ok(Changed));
        assert_eq!(replacement_rx.try_recv(), Err(TryRecvError::Empty));
    }
    #[test]
    fn enforces_global_limit_and_reuses_removed_session() {
        let mut sessions = sessions(1, 1);
        let first = gmail("a@example.test");
        let second = gmail("b@example.test");
        let (sender, _receiver) = channel(1);
        assert_eq!(
            sessions.register(first.clone(), SessionId(1), sender),
            Ok(())
        );
        let (extra, _) = channel(1);
        assert_eq!(
            sessions.register(second.clone(), SessionId(2), extra),
            Err(RegistrationError::Capacity)
        );
        sessions.remove(&first, SessionId(1));
        let (sender, _receiver) = channel(1);
        assert_eq!(sessions.register(second, SessionId(1), sender), Ok(()));
    }

    #[test]
    fn validates_limits_and_opaque_outlook_keys() {
        assert!(
            SessionLimits::new(
                NonZeroUsize::new(1).expect("valid synthetic fixture"),
                NonZeroUsize::new(2).expect("valid synthetic fixture")
            )
            .is_none()
        );
        for invalid in ["", "identity\n", &"x".repeat(513)] {
            assert!(RoutingKey::outlook(invalid).is_none());
        }
        assert!(RoutingKey::outlook("Tenant:Subject") != RoutingKey::outlook("tenant:subject"));
    }
}
