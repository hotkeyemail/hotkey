#![allow(clippy::unwrap_used)]

use async_imap::Client;
use futures_util::TryStreamExt;
use hotkey_engine::Role;
use hotkey_imap::{Connection, Credentials, ImapError, MessageContent, Security, ServerSettings};
use tokio::net::TcpStream;
use tokio_native_tls::{TlsConnector, native_tls};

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

#[tokio::test]
#[ignore = "needs the local Stalwart server"]
async fn reads_a_seeded_message_without_marking_it_seen() {
    const FOLDER: &str = "Hotkey Fetch Fixture";
    const HEADERS: &[u8] = b"From: sender@example.test\r\nSubject: Synthetic fixture\r\n\r\n";
    const TEXT: &[u8] = b"Synthetic body\r\n";
    let raw = [HEADERS, TEXT].concat();
    let (security, port) = SECURITY_MODES[0];
    let settings = server(security, port);
    let credentials = credentials();
    let ca = std::fs::read(variable("HOTKEY_STALWART_CA")).unwrap();
    let connector = native_tls::TlsConnector::builder()
        .add_root_certificate(native_tls::Certificate::from_pem(&ca).unwrap())
        .build()
        .unwrap();
    let tcp = TcpStream::connect((settings.host.as_str(), settings.port))
        .await
        .unwrap();
    let stream = TlsConnector::from(connector)
        .connect(&settings.host, tcp)
        .await
        .unwrap();
    let mut fixture_client = Client::new(stream);
    assert!(fixture_client.read_response().await.unwrap().is_some());
    let mut fixture = fixture_client
        .login(&credentials.username, &credentials.password)
        .await
        .map_err(|(error, _)| error)
        .unwrap();
    fixture.create(FOLDER).await.unwrap();
    fixture.append(FOLDER, None, None, &raw).await.unwrap();

    let mut connection = Connection::open(&settings, &credentials).await.unwrap();
    let snapshot = connection.mailbox_snapshot(FOLDER).await.unwrap();
    let uid = snapshot.uids_newest_first[0];
    let headers = connection
        .fetch_message(FOLDER, snapshot.uid_validity, uid, MessageContent::Headers)
        .await
        .unwrap();
    let fetched = connection
        .fetch_message(FOLDER, snapshot.uid_validity, uid, MessageContent::Raw)
        .await
        .unwrap();
    connection.close().await.unwrap();

    fixture.examine(FOLDER).await.unwrap();
    let flags: Vec<_> = fixture
        .uid_fetch(uid.to_string(), "(UID FLAGS)")
        .await
        .unwrap()
        .try_collect()
        .await
        .unwrap();
    fixture.delete(FOLDER).await.unwrap();
    fixture.logout().await.unwrap();

    assert_eq!(headers, HEADERS);
    assert_eq!(fetched, raw);
    assert_eq!(flags.len(), 1);
    assert!(
        !flags[0]
            .flags()
            .any(|flag| flag == async_imap::types::Flag::Seen)
    );
}
