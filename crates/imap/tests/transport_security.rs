#![allow(clippy::unwrap_used)]

use hotkey_imap::{Connection, Credentials, ImapError, Security, ServerSettings};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};

fn credentials() -> Credentials {
    Credentials {
        username: "alice@hotkey.test".to_owned(),
        password: "synthetic-password".to_owned(),
    }
}

async fn scripted_server(
    greeting: &'static str,
    reply: &'static str,
) -> (ServerSettings, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let received = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        stream.write_all(greeting.as_bytes()).await.unwrap();
        let mut received = String::new();
        let mut line = String::new();
        while stream.read_line(&mut line).await.unwrap_or(0) > 0 {
            received.push_str(&line);
            if let Some((tag, _)) = line.split_once(' ') {
                let _ = stream
                    .write_all(format!("{tag} {reply}\r\n").as_bytes())
                    .await;
            }
            line.clear();
        }
        received
    });
    let settings = ServerSettings {
        host: "127.0.0.1".to_owned(),
        port,
        security: Security::StartTls,
        extra_root_certificate: None,
    };
    (settings, received)
}

#[tokio::test]
async fn a_stripped_starttls_fails_without_sending_credentials() {
    let (settings, received) = scripted_server("* OK ready\r\n", "NO not available").await;

    let error = Connection::open(&settings, &credentials())
        .await
        .unwrap_err();

    assert_eq!(error, ImapError::StartTlsUnavailable);
    let received = received.await.unwrap();
    assert!(received.contains("STARTTLS"));
    assert!(!received.contains("LOGIN"));
    assert!(!received.contains("synthetic-password"));
}

#[tokio::test]
async fn a_preauthenticated_plaintext_greeting_is_refused() {
    let (settings, received) = scripted_server("* PREAUTH hello\r\n", "OK done").await;

    let error = Connection::open(&settings, &credentials())
        .await
        .unwrap_err();

    assert_eq!(error, ImapError::Protocol);
    assert_eq!(received.await.unwrap(), "");
}

#[tokio::test]
async fn a_server_that_accepts_starttls_but_stays_plaintext_is_refused() {
    let (settings, received) = scripted_server("* OK ready\r\n", "OK begin").await;

    let error = Connection::open(&settings, &credentials())
        .await
        .unwrap_err();

    assert_eq!(error, ImapError::UntrustedConnection);
    assert!(!received.await.unwrap().contains("synthetic-password"));
}
