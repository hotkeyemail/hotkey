use std::fmt;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointError {
    Malformed,
    NotHttp,
    NotLoopback,
}

impl fmt::Display for EndpointError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Malformed => "the endpoint address is not valid",
            Self::NotHttp => "the endpoint must use http on this device",
            Self::NotLoopback => "the endpoint must be on this device",
        })
    }
}

impl std::error::Error for EndpointError {}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Host {
    Localhost,
    Address(IpAddr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    host: Host,
    port: u16,
    base_path: String,
}

impl Endpoint {
    pub fn parse(text: &str) -> Result<Self, EndpointError> {
        let rest = text.trim();
        if has_prefix(rest, "https://") {
            return Err(EndpointError::NotHttp);
        }
        let rest = strip_prefix(rest, "http://").ok_or(EndpointError::NotHttp)?;
        if rest.contains(['?', '#', '@', '\\']) || rest.chars().any(char::is_whitespace) {
            return Err(EndpointError::Malformed);
        }
        let (authority, path) = match rest.find('/') {
            Some(slash) => rest.split_at(slash),
            None => (rest, ""),
        };
        let (host, port) = split_authority(authority)?;
        Ok(Self {
            host,
            port,
            base_path: path.trim_end_matches('/').to_owned(),
        })
    }

    pub(crate) fn resolve(&self) -> Result<Vec<SocketAddr>, ResolveFailure> {
        let addresses: Vec<SocketAddr> = match &self.host {
            Host::Address(address) => vec![SocketAddr::new(*address, self.port)],
            Host::Localhost => ("localhost", self.port)
                .to_socket_addrs()
                .map_err(|_| ResolveFailure::Unresolved)?
                .collect(),
        };
        if addresses.iter().any(|address| !address.ip().is_loopback()) {
            return Err(ResolveFailure::NotLoopback);
        }
        if addresses.is_empty() {
            return Err(ResolveFailure::Unresolved);
        }
        Ok(addresses)
    }

    pub(crate) fn chat_url(&self, address: SocketAddr) -> String {
        format!("http://{address}{}/chat/completions", self.base_path)
    }
}

impl FromStr for Endpoint {
    type Err = EndpointError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolveFailure {
    Unresolved,
    NotLoopback,
}

fn has_prefix(text: &str, prefix: &str) -> bool {
    strip_prefix(text, prefix).is_some()
}

fn strip_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

fn split_authority(authority: &str) -> Result<(Host, u16), EndpointError> {
    let (host_text, port_text) = if let Some(inner) = authority.strip_prefix('[') {
        let (address, after) = inner.split_once(']').ok_or(EndpointError::Malformed)?;
        match after {
            "" => (address, None),
            _ => (
                address,
                Some(after.strip_prefix(':').ok_or(EndpointError::Malformed)?),
            ),
        }
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    let port = match port_text {
        Some(text) => text.parse().map_err(|_| EndpointError::Malformed)?,
        None => 80,
    };
    if host_text.eq_ignore_ascii_case("localhost") {
        return Ok((Host::Localhost, port));
    }
    let address: IpAddr = host_text.parse().map_err(|_| EndpointError::NotLoopback)?;
    if address.is_loopback() {
        Ok((Host::Address(address), port))
    } else {
        Err(EndpointError::NotLoopback)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Endpoint {
        Endpoint::parse(text).unwrap()
    }

    #[test]
    fn accepts_loopback_hosts() {
        for text in [
            "http://localhost:11434/v1",
            "http://LOCALHOST/v1",
            "http://127.0.0.1:1234/v1",
            "http://127.9.9.9:8080",
            "http://[::1]:8080/v1",
        ] {
            assert!(Endpoint::parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn rejects_hosts_off_this_device() {
        for text in [
            "http://192.168.1.5:11434/v1",
            "http://10.0.0.1/v1",
            "http://example.com/v1",
            "http://[2001:db8::1]/v1",
            "http://0.0.0.0:8080/v1",
        ] {
            assert_eq!(
                Endpoint::parse(text),
                Err(EndpointError::NotLoopback),
                "{text}"
            );
        }
    }

    #[test]
    fn rejects_other_schemes() {
        assert_eq!(
            Endpoint::parse("https://localhost/v1"),
            Err(EndpointError::NotHttp)
        );
        assert_eq!(
            Endpoint::parse("localhost:11434"),
            Err(EndpointError::NotHttp)
        );
        assert_eq!(
            Endpoint::parse("ftp://localhost"),
            Err(EndpointError::NotHttp)
        );
    }

    #[test]
    fn rejects_disguised_authorities() {
        for text in [
            "http://localhost@evil.example/v1",
            "http://127.0.0.1:80@evil.example/",
            "http://localhost:abc/v1",
            "http://localhost/v1?x=1",
            "http://localhost/v1#frag",
            "http://[::1/v1",
            "http://local host/v1",
        ] {
            assert!(Endpoint::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn builds_the_chat_url_from_the_resolved_address() {
        let endpoint = parsed("http://127.0.0.1:1234/v1/");
        let address = endpoint.resolve().unwrap()[0];

        assert_eq!(
            endpoint.chat_url(address),
            "http://127.0.0.1:1234/v1/chat/completions"
        );
    }

    #[test]
    fn brackets_ipv6_addresses_in_the_url() {
        let endpoint = parsed("http://[::1]:8080");
        let address = endpoint.resolve().unwrap()[0];

        assert_eq!(
            endpoint.chat_url(address),
            "http://[::1]:8080/chat/completions"
        );
    }

    #[test]
    fn a_bracketed_address_takes_only_an_optional_port() {
        assert!(Endpoint::parse("http://[::1]").is_ok());
        assert!(Endpoint::parse("http://[::1]:8080/v1").is_ok());
        assert_eq!(
            Endpoint::parse("http://[::1]junk:8080/v1"),
            Err(EndpointError::Malformed)
        );
    }

    #[test]
    fn defaults_to_port_80() {
        let endpoint = parsed("http://127.0.0.1/v1");

        assert_eq!(endpoint.resolve().unwrap()[0].port(), 80);
    }
}
