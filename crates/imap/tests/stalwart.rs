#![allow(clippy::unwrap_used)]

use hotkey_engine::{
    Role,
    provider::{MailProvider, ProviderError},
};
use hotkey_imap::{Connection, Credentials, ImapAccount, ImapError, Security, ServerSettings};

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
async fn provider_reports_an_empty_mailbox_through_its_read_interface() {
    let (security, port) = SECURITY_MODES[0];
    let account = ImapAccount::new(server(security, port), credentials());

    let mailboxes = account.mailboxes().await.unwrap();
    let inbox = mailboxes
        .iter()
        .find(|mailbox| mailbox.role == Some(Role::Inbox))
        .unwrap();
    let scopes = account.scopes().await.unwrap();
    assert!(scopes.contains(&inbox.reference));

    let cursor = account.current_cursor(&inbox.reference).await.unwrap();
    let changes = account
        .changes_since(&inbox.reference, &cursor)
        .await
        .unwrap();
    assert!(changes.changed.is_empty());
    assert!(changes.removed.is_empty());
    assert_eq!(changes.cursor, cursor);

    let listed = account.list(&inbox.reference, None, 10).await.unwrap();
    assert!(listed.references.is_empty());
    assert_eq!(listed.next_page, None);

    let counts = account
        .mailbox_counts(&inbox.reference)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(counts.messages, 0);
    assert_eq!(counts.messages_unread, 0);

    let uid_validity = cursor.split_once(':').unwrap().0;
    let absent = format!("{uid_validity}:1");
    assert!(
        account
            .states(&inbox.reference, std::slice::from_ref(&absent))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        account.raw(&inbox.reference, &absent).await,
        Err(ProviderError::MessageMissing)
    );
    assert_eq!(
        account.changes_since(&inbox.reference, "1:0").await,
        Err(ProviderError::CursorExpired)
    );
}

#[tokio::test]
#[ignore = "needs the local Stalwart server"]
async fn manages_folders_through_the_provider_interface() {
    let (security, port) = SECURITY_MODES[0];
    let account = ImapAccount::new(server(security, port), credentials());

    let created = account.create_folder("Receipts").await.unwrap();
    assert_eq!(created.name, "Receipts");
    assert_eq!(created.role, None);
    assert!(
        account
            .mailboxes()
            .await
            .unwrap()
            .iter()
            .any(|mailbox| mailbox.reference == created.reference)
    );

    let renamed = account
        .rename_folder(&created.reference, "Invoices")
        .await
        .unwrap();
    assert_eq!(renamed.name, "Invoices");
    let mailboxes = account.mailboxes().await.unwrap();
    assert!(
        mailboxes
            .iter()
            .any(|mailbox| mailbox.reference == renamed.reference)
    );
    assert!(
        !mailboxes
            .iter()
            .any(|mailbox| mailbox.reference == created.reference)
    );

    let mut connection = Connection::open(&server(security, port), &credentials())
        .await
        .unwrap();
    connection.delete_mailbox(&renamed.reference).await.unwrap();
    connection.close().await.unwrap();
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
