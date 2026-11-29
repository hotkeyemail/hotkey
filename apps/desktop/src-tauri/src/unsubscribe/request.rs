use std::io;
use std::time::Duration;

use ureq::http::Uri;
use ureq::unversioned::transport::DefaultConnector;
use ureq::{Agent, Error};

use super::network::PublicAddressResolver;

const HTTPS_PORT: u16 = 443;
const CONNECT_SECONDS: u64 = 5;
const TOTAL_SECONDS: u64 = 10;
const CONTENT_TYPE: &str = "application/x-www-form-urlencoded";
const ONE_CLICK_BODY: &str = "List-Unsubscribe=One-Click";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Posted {
    Accepted,
    Rejected,
    Refused,
    Unreachable,
}

pub(super) struct OneClickClient {
    agent: Agent,
}

impl OneClickClient {
    pub(super) fn new() -> Self {
        Self::with_resolver(PublicAddressResolver::new())
    }

    pub(super) fn with_resolver(resolver: PublicAddressResolver) -> Self {
        let config = Agent::config_builder()
            .user_agent(concat!("Hotkey Email/", env!("CARGO_PKG_VERSION")))
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(CONNECT_SECONDS)))
            .timeout_global(Some(Duration::from_secs(TOTAL_SECONDS)))
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .build(),
            )
            .build();
        Self {
            agent: Agent::with_parts(config, DefaultConnector::default(), resolver),
        }
    }

    pub(super) fn post(&self, url: &str) -> Posted {
        if !is_acceptable_target(url) {
            return Posted::Refused;
        }
        self.send(url)
    }

    fn send(&self, url: &str) -> Posted {
        match self
            .agent
            .post(url)
            .header("Content-Type", CONTENT_TYPE)
            .send(ONE_CLICK_BODY)
        {
            Ok(response) if response.status().is_success() => Posted::Accepted,
            Ok(_) => Posted::Rejected,
            Err(Error::Io(error)) if error.kind() == io::ErrorKind::PermissionDenied => {
                Posted::Refused
            }
            Err(_) => Posted::Unreachable,
        }
    }
}

pub(super) fn is_acceptable_target(url: &str) -> bool {
    let Ok(uri) = url.parse::<Uri>() else {
        return false;
    };
    let Some(authority) = uri.authority() else {
        return false;
    };
    uri.scheme_str()
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https"))
        && !authority.as_str().contains('@')
        && !authority.host().is_empty()
        && authority.port_u16().is_none_or(|port| port == HTTPS_PORT)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    use super::super::network::PublicAddressResolver;
    use super::{OneClickClient, Posted, is_acceptable_target};

    fn anywhere() -> OneClickClient {
        OneClickClient::with_resolver(PublicAddressResolver::allowing(|_| true))
    }

    fn serve(listener: &TcpListener, status_line: &str, extra: &str) -> String {
        let (mut stream, _) = listener.accept().expect("a connection");
        let request = read_request(&mut stream);
        let reply =
            format!("{status_line}\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n");
        stream.write_all(reply.as_bytes()).expect("a reply");
        request
    }

    fn read_request(stream: &mut TcpStream) -> String {
        let mut received = Vec::new();
        let mut buffer = [0u8; 1024];
        loop {
            let read = stream.read(&mut buffer).expect("request bytes");
            received.extend_from_slice(&buffer[..read]);
            let text = String::from_utf8_lossy(&received);
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let wanted = head
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                if body.len() >= wanted {
                    return text.into_owned();
                }
            }
            if read == 0 {
                return String::from_utf8_lossy(&received).into_owned();
            }
        }
    }

    fn listener() -> (TcpListener, String) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
        let url = format!(
            "http://127.0.0.1:{}/u/abc",
            listener.local_addr().expect("an address").port()
        );
        (listener, url)
    }

    #[test]
    fn a_one_click_post_sends_the_rfc_8058_body_and_accepts_a_success() {
        let (listener, url) = listener();
        let server = thread::spawn(move || serve(&listener, "HTTP/1.1 200 OK", ""));

        assert_eq!(anywhere().send(&url), Posted::Accepted);

        let request = server.join().expect("the server");
        assert!(request.starts_with("POST /u/abc HTTP/1.1"), "{request}");
        assert!(
            request
                .to_ascii_lowercase()
                .contains("content-type: application/x-www-form-urlencoded")
        );
        assert!(request.ends_with("List-Unsubscribe=One-Click"), "{request}");
    }

    #[test]
    fn a_redirect_is_not_followed_and_counts_as_rejected() {
        let (listener, url) = listener();
        let server = thread::spawn(move || {
            serve(
                &listener,
                "HTTP/1.1 302 Found",
                "Location: http://127.0.0.1:1/elsewhere\r\n",
            );
            listener.set_nonblocking(true).expect("nonblocking");
            listener.accept().is_err()
        });

        assert_eq!(anywhere().send(&url), Posted::Rejected);
        assert!(
            server.join().expect("the server"),
            "a second request was made"
        );
    }

    #[test]
    fn a_server_error_is_rejected() {
        let (listener, url) = listener();
        let server =
            thread::spawn(move || serve(&listener, "HTTP/1.1 500 Internal Server Error", ""));

        assert_eq!(anywhere().send(&url), Posted::Rejected);
        server.join().expect("the server");
    }

    #[test]
    fn a_private_address_is_refused_before_any_connection_is_made() {
        let (listener, url) = listener();
        listener.set_nonblocking(true).expect("nonblocking");

        assert_eq!(OneClickClient::new().send(&url), Posted::Refused);
        assert!(listener.accept().is_err(), "the server was contacted");
    }

    #[test]
    fn an_unreachable_server_is_reported_as_unreachable() {
        let (listener, url) = listener();
        drop(listener);

        assert_eq!(anywhere().send(&url), Posted::Unreachable);
    }

    #[test]
    fn an_unacceptable_target_is_refused_without_a_request() {
        assert_eq!(
            OneClickClient::new().post("http://example.test/u"),
            Posted::Refused
        );
        assert_eq!(
            OneClickClient::new().post("https://example.test:8443/u"),
            Posted::Refused
        );
    }

    #[test]
    fn only_plain_https_addresses_on_the_default_port_are_acceptable() {
        for url in [
            "https://lists.example.test/u/abc?x=1",
            "https://lists.example.test:443/u",
            "HTTPS://lists.example.test/u",
        ] {
            assert!(is_acceptable_target(url), "{url}");
        }
        for url in [
            "http://lists.example.test/u",
            "https://lists.example.test:8443/u",
            "https://user@lists.example.test/u",
            "https://user:pass@lists.example.test/u",
            "ftp://lists.example.test/u",
            "mailto:off@example.test",
            "/relative",
            "https://",
            "",
        ] {
            assert!(!is_acceptable_target(url), "{url}");
        }
    }
}
