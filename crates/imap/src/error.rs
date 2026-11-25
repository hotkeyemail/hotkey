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
            Error::No(reply) if reply.to_ascii_uppercase().contains("UNAVAILABLE") => {
                Self::ServerUnavailable
            }
            Error::No(_) => Self::AuthenticationRejected,
            other => Self::from_session(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use async_imap::error::Error;

    use super::ImapError;

    #[test]
    fn a_refused_login_is_a_rejection_unless_the_server_says_it_is_unavailable() {
        assert_eq!(
            ImapError::from_login(&Error::No(
                "code: None, info: Some(\"bad password\")".into()
            )),
            ImapError::AuthenticationRejected
        );
        assert_eq!(
            ImapError::from_login(&Error::No("[UNAVAILABLE] try later".into())),
            ImapError::ServerUnavailable
        );
    }

    #[test]
    fn a_lost_connection_is_not_a_rejection() {
        assert_eq!(
            ImapError::from_login(&Error::ConnectionLost),
            ImapError::ConnectionLost
        );
    }
}
