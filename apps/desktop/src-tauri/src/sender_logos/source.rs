//! Where logos come from: the Glyphs service, over a blocking client that runs on the
//! blocking pool. The service sees a domain and a network address and nothing else;
//! the request carries no cookie, referrer or account.
use std::time::Duration;

/// The official service. `HOTKEY_GLYPHS_URL` replaces it, for a self-hosted server or
/// the local one (`cargo run -p hotkey-glyphs`).
pub const DEFAULT_GLYPHS_URL: &str = "https://glyphs.hotkey.email";
const URL_VARIABLE: &str = "HOTKEY_GLYPHS_URL";

/// A logo is a 128 by 128 PNG of a few kilobytes; anything near this is not one.
const MAX_LOGO_BYTES: u64 = 256 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// What one lookup found.
#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    /// A PNG.
    Logo(Vec<u8>),
    /// The service has no logo for this domain: the monogram stays.
    NoLogo,
    /// The service could not be asked or did not answer well (offline, refused,
    /// overloaded, wrong shape): worth asking again later.
    Unavailable,
}

/// Looks up one domain. Blocking, so callers run it on the blocking pool.
pub trait LogoSource: Send + Sync + 'static {
    fn fetch(&self, domain: &str) -> Fetched;
}

/// The Glyphs service.
pub struct GlyphsSource {
    agent: ureq::Agent,
    base_url: String,
}

impl GlyphsSource {
    /// A source for the service named by `HOTKEY_GLYPHS_URL`, else the default.
    pub fn from_environment() -> Self {
        let configured = std::env::var(URL_VARIABLE).ok();
        Self::new(
            configured
                .as_deref()
                .and_then(accepted_base_url)
                .unwrap_or(DEFAULT_GLYPHS_URL),
        )
    }

    fn new(base_url: &str) -> Self {
        let secure = base_url.starts_with("https://");
        let agent = ureq::Agent::config_builder()
            // The service tells clients apart by this product token. It is a courtesy
            // wall, not a credential.
            .user_agent(concat!("Hotkey Email/", env!("CARGO_PKG_VERSION")))
            .https_only(secure)
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(8)))
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .build(),
            )
            .build()
            .into();
        Self {
            agent,
            base_url: base_url.trim_end_matches('/').to_owned(),
        }
    }
}

impl LogoSource for GlyphsSource {
    fn fetch(&self, domain: &str) -> Fetched {
        let url = format!("{}/v1/{domain}", self.base_url);
        let Ok(mut response) = self.agent.get(&url).call() else {
            return Fetched::Unavailable;
        };
        match response.status().as_u16() {
            200 => {}
            404 => return Fetched::NoLogo,
            _ => return Fetched::Unavailable,
        }
        match response
            .body_mut()
            .with_config()
            .limit(MAX_LOGO_BYTES)
            .read_to_vec()
        {
            Ok(bytes) if bytes.starts_with(PNG_SIGNATURE) => Fetched::Logo(bytes),
            _ => Fetched::Unavailable,
        }
    }
}

/// `value` when it is an `https` address, or plain `http` whose host is this machine
/// (a local development server). A logo request to anything else could leave a domain
/// in the clear. The host is read from the authority, and userinfo is refused: in
/// `http://localhost:80@example.com` the host is `example.com`.
fn accepted_base_url(value: &str) -> Option<&str> {
    let value = value.trim();
    let (secure, rest) = match (
        value.strip_prefix("https://"),
        value.strip_prefix("http://"),
    ) {
        (Some(rest), _) => (true, rest),
        (None, Some(rest)) => (false, rest),
        (None, None) => return None,
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains(['@', '\\']) {
        return None;
    }
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => {
            let (address, port) = bracketed.split_once(']')?;
            valid_port(port)?;
            return (secure || address == "::1").then_some(value);
        }
        None => match authority.split_once(':') {
            Some((host, port)) => {
                valid_port(&format!(":{port}"))?;
                host
            }
            None => authority,
        },
    };
    (secure || host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1").then_some(value)
}

/// An empty remainder, or `:` and digits.
fn valid_port(rest: &str) -> Option<()> {
    if rest.is_empty() {
        return Some(());
    }
    let digits = rest.strip_prefix(':')?;
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())).then_some(())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    #[test]
    fn only_secure_or_local_addresses_are_accepted() {
        assert_eq!(
            accepted_base_url("https://glyphs.example"),
            Some("https://glyphs.example")
        );
        assert_eq!(
            accepted_base_url(" http://127.0.0.1:8080 "),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(
            accepted_base_url("http://localhost"),
            Some("http://localhost")
        );
        for rejected in [
            "http://glyphs.example",
            "http://localhost.evil.example",
            "http://localhost:80@glyphs.example",
            "http://127.0.0.1@glyphs.example",
            "http://user:pass@localhost",
            "http://localhost:80\\@glyphs.example",
            "http://localhost:port",
            "http://localhost:",
            "http://[::1]x",
            "http://[::2]",
            "https://",
            "https://user@glyphs.example",
            "http://127.0.0.1.evil.example",
            "ftp://glyphs.example",
            "glyphs.example",
            "",
        ] {
            assert_eq!(accepted_base_url(rejected), None, "{rejected:?}");
        }
    }

    /// Serves one canned response to the first request and returns what was asked.
    fn serve_once(response: Vec<u8>) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut request = [0_u8; 2048];
            let read = stream.read(&mut request).expect("read");
            stream.write_all(&response).expect("write");
            String::from_utf8_lossy(&request[..read]).into_owned()
        });
        (format!("http://{address}"), handle)
    }

    fn png_response() -> Vec<u8> {
        b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 12\r\nConnection: close\r\n\r\n\x89PNG\r\n\x1a\nabcd".to_vec()
    }

    #[test]
    fn a_png_answer_is_a_logo_and_the_request_carries_the_client_token_and_nothing_else() {
        let (base, request) = serve_once(png_response());
        let found = GlyphsSource::new(&base).fetch("example.com");
        assert_eq!(found, Fetched::Logo(b"\x89PNG\r\n\x1a\nabcd".to_vec()));
        let request = request.join().expect("request").to_ascii_lowercase();
        assert!(
            request.starts_with("get /v1/example.com http/1.1"),
            "{request}"
        );
        assert!(request.contains("user-agent: hotkey email/"), "{request}");
        for header in ["cookie", "referer", "authorization"] {
            assert!(!request.contains(header), "{header} was sent");
        }
    }

    #[test]
    fn the_answers_map_to_no_logo_or_unavailable() {
        for (response, expected) in [
            (
                &b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"[..],
                Fetched::NoLogo,
            ),
            (
                &b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"[..],
                Fetched::Unavailable,
            ),
            (
                &b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"[..],
                Fetched::Unavailable,
            ),
            // A redirect is never followed.
            (
                &b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"[..],
                Fetched::Unavailable,
            ),
            // A 200 that is not a PNG is not a logo.
            (
                &b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n<svg>"[..],
                Fetched::Unavailable,
            ),
        ] {
            let (base, request) = serve_once(response.to_vec());
            assert_eq!(GlyphsSource::new(&base).fetch("example.com"), expected);
            request.join().expect("request");
        }
    }

    #[test]
    fn an_oversized_body_and_an_unreachable_server_are_unavailable() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut request = [0_u8; 2048];
            let _ = stream.read(&mut request).expect("read");
            let body_length = usize::try_from(MAX_LOGO_BYTES).expect("size") + 1024;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {body_length}\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(header.as_bytes()).expect("header");
            stream.write_all(PNG_SIGNATURE).expect("signature");
            // The client may stop reading once past its limit.
            let _ = stream.write_all(&vec![0; body_length]);
        });
        let base = format!("http://{address}");
        assert_eq!(
            GlyphsSource::new(&base).fetch("example.com"),
            Fetched::Unavailable
        );
        handle.join().expect("server");
        // Nothing listens here any more.
        assert_eq!(
            GlyphsSource::new(&base).fetch("example.com"),
            Fetched::Unavailable
        );
    }
}
