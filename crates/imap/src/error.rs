const UNAVAILABLE_REPLY: &str = "code: None, info: Some(\"[UNAVAILABLE]";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImapError {
    Unreachable,
    TimedOut,
    ConnectionLost,
    ServerUnavailable,
    UntrustedConnection,
    StartTlsUnavailable,
    LoginDisabled,
    AuthenticationRejected,
    StaleGeneration,
    WriteRefused,
    WriteUnsupported,
    Protocol,
}

impl std::fmt::Display for ImapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unreachable => "the mail server could not be reached",
            Self::TimedOut => "the mail server did not answer in time",
            Self::ConnectionLost => "the connection to the mail server was lost",
            Self::ServerUnavailable => "the mail server is temporarily unavailable",
            Self::UntrustedConnection => "a trusted encrypted connection could not be established",
            Self::StartTlsUnavailable => "the mail server did not start encryption",
            Self::LoginDisabled => "the mail server does not allow signing in",
            Self::AuthenticationRejected => "the mail server rejected the sign-in",
            Self::StaleGeneration => "the mailbox was replaced on the mail server",
            Self::WriteRefused => "the mail server refused the change",
            Self::WriteUnsupported => "the mail server cannot move or delete messages",
            Self::Protocol => "the mail server sent an unexpected reply",
        })
    }
}

impl std::error::Error for ImapError {}

impl ImapError {
    pub(crate) fn from_session(error: &async_imap::error::Error) -> Self {
        use async_imap::error::Error;
        match error {
            Error::Io(_) | Error::ConnectionLost => Self::ConnectionLost,
            _ => Self::Protocol,
        }
    }

    pub(crate) fn from_login(error: &async_imap::error::Error) -> Self {
        use async_imap::error::Error;
        match error {
            Error::No(reply) if says_unavailable(reply) => Self::ServerUnavailable,
            Error::No(_) => Self::AuthenticationRejected,
            other => Self::from_session(other),
        }
    }
}

fn says_unavailable(reply: &str) -> bool {
    reply
        .as_bytes()
        .get(..UNAVAILABLE_REPLY.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(UNAVAILABLE_REPLY.as_bytes()))
}

#[cfg(test)]
mod tests {
    use async_imap::{error::Error, imap_proto::Response};

    use super::ImapError;

    fn refusal(line: &[u8]) -> Error {
        let Ok((_, Response::Done { outcome, .. })) = Response::parse(line) else {
            panic!("not a tagged reply");
        };
        Error::No(format!(
            "code: {:?}, info: {:?}",
            outcome.code,
            outcome.information.as_deref()
        ))
    }

    #[test]
    fn only_the_unavailable_response_code_makes_a_refused_login_temporary() {
        for line in [
            b"a1 NO [UNAVAILABLE] try later\r\n".as_slice(),
            b"a1 NO [unavailable] try later\r\n",
            b"a1 NO [Unavailable] try later\r\n",
        ] {
            assert_eq!(
                ImapError::from_login(&refusal(line)),
                ImapError::ServerUnavailable
            );
        }
        for line in [
            b"a1 NO [AUTHENTICATIONFAILED] bad password\r\n".as_slice(),
            b"a1 NO Invalid credentials for unavailable@example.org\r\n",
            b"a1 NO account marked [UNAVAILABLE] by an administrator\r\n",
        ] {
            assert_eq!(
                ImapError::from_login(&refusal(line)),
                ImapError::AuthenticationRejected
            );
        }
    }

    #[test]
    fn a_lost_connection_is_not_a_rejection() {
        assert_eq!(
            ImapError::from_login(&Error::ConnectionLost),
            ImapError::ConnectionLost
        );
    }
}
