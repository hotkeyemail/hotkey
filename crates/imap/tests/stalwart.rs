#![allow(clippy::unwrap_used)]

use hotkey_engine::Role;
use hotkey_imap::{Connection, Credentials, ImapError, Security, ServerSettings};

const SECURITY_MODES: [(Security, &str); 2] = [
    (Security::ImplicitTls, "HOTKEY_STALWART_IMAP_TLS_PORT"),
    (Security::StartTls, "HOTKEY_STALWART_IMAP_STARTTLS_PORT"),
];

fn variable(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("run with `bun run test:imap`: {name} is unset"))
}

fn server(security: Security, port_variable: &str) -> ServerSettings {
    ServerSettings {
        host: "localhost".to_owned(),
        port: variable(port_variable).parse().unwrap(),
        security,
        extra_root_certificate: Some(std::fs::read(variable("HOTKEY_STALWART_CA")).unwrap()),
    }
}

fn credentials() -> Credentials {
    Credentials {
        username: variable("HOTKEY_STALWART_USERNAME"),
        password: variable("HOTKEY_STALWART_PASSWORD"),
    }
}

#[tokio::test]
#[ignore = "needs the local Stalwart server"]
async fn signs_in_and_discovers_folders_over_both_tls_modes() {
    for (security, port) in SECURITY_MODES {
        let mut connection = Connection::open(&server(security, port), &credentials())
            .await
            .unwrap();

        let mailboxes = connection.mailboxes().await.unwrap();

        assert_eq!(
            mailboxes.first().and_then(|mailbox| mailbox.role),
            Some(Role::Inbox)
        );
        for role in [Role::Sent, Role::Drafts, Role::Trash, Role::Spam] {
            assert!(
                mailboxes.iter().any(|mailbox| mailbox.role == Some(role)),
                "no folder has the {role:?} role"
            );
        }
        connection
            .mailbox_snapshot(&mailboxes[0].reference)
            .await
            .unwrap();
        connection.close().await.unwrap();
    }
}

#[tokio::test]
#[ignore = "needs the local Stalwart server"]
async fn rejects_a_wrong_password() {
    let (security, port) = SECURITY_MODES[0];
    let mut wrong = credentials();
    wrong.password.push_str("-wrong");

    let error = Connection::open(&server(security, port), &wrong)
        .await
        .unwrap_err();

    assert_eq!(error, ImapError::AuthenticationRejected);
}

#[tokio::test]
#[ignore = "needs the local Stalwart server"]
async fn refuses_an_untrusted_certificate_and_a_wrong_host_name() {
    for (security, port) in SECURITY_MODES {
        let mut untrusted = server(security, port);
        untrusted.extra_root_certificate = None;
        let mut wrong_host = server(security, port);
        wrong_host.host = "127.0.0.1".to_owned();

        for settings in [untrusted, wrong_host] {
            let error = Connection::open(&settings, &credentials())
                .await
                .unwrap_err();
            assert_eq!(error, ImapError::UntrustedConnection);
        }
    }
}
