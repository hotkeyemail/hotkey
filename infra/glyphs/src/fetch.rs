//! Outbound fetching with SSRF protection.
//!
//! Every fetch, including each redirect hop, is validated from scratch: only DNS
//! names on the default ports, only globally routable addresses, and a connection
//! pinned to the validated addresses. Production transport details live in
//! [`UreqTransport`]; the policy lives in [`SafeFetcher`] and is tested with fakes.

use std::fmt;
use std::future::Future;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use url::{Host, Url};

use crate::dns::{DnsError, HostResolver};
use crate::domain::Domain;

/// A fetched body and the URL it was finally served from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fetched {
    /// The URL after redirects.
    pub url: Url,
    /// The response body, within the requested cap.
    pub body: Vec<u8>,
}

/// Why a fetch produced no body.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FetchError {
    /// The URL or a resolved address is not allowed.
    Blocked,
    /// A definitive answer: no such host or resource, or a client error status.
    NotFound,
    /// The body exceeded the cap.
    TooLarge,
    /// A timeout, server error or connection failure. Worth retrying later.
    Transient,
    /// A response the fetcher cannot use (bad redirect, too many redirects).
    Invalid,
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Blocked => "fetch blocked by policy",
            Self::NotFound => "resource not found",
            Self::TooLarge => "response exceeds the size cap",
            Self::Transient => "temporary fetch failure",
            Self::Invalid => "unusable response",
        })
    }
}

impl std::error::Error for FetchError {}

/// What to do with a body that is larger than the cap.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BodyLimit {
    /// Fail with [`FetchError::TooLarge`]: an image or logo that big is not usable.
    Reject(usize),
    /// Keep the first bytes and ignore the rest: enough of a page to find its links.
    Truncate(usize),
}

impl BodyLimit {
    /// The most bytes that will be returned.
    #[must_use]
    pub fn max(self) -> usize {
        match self {
            Self::Reject(max) | Self::Truncate(max) => max,
        }
    }
}

/// Fetches a URL over HTTP(S) within a body cap.
pub trait Fetcher: Send + Sync {
    /// Returns the body of `url`, following safe redirects.
    fn get(
        &self,
        url: &Url,
        limit: BodyLimit,
    ) -> impl Future<Output = Result<Fetched, FetchError>> + Send;
}

impl<T: Fetcher + ?Sized> Fetcher for std::sync::Arc<T> {
    fn get(
        &self,
        url: &Url,
        limit: BodyLimit,
    ) -> impl Future<Output = Result<Fetched, FetchError>> + Send {
        (**self).get(url, limit)
    }
}

/// The result of a single request, before any redirect is followed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Hop {
    /// A successful response body.
    Body(Vec<u8>),
    /// A redirect with its raw `Location` value.
    Redirect(String),
    /// Any other status.
    Status(u16),
}

/// Performs one request to already validated socket addresses.
pub trait Transport: Send + Sync {
    /// Requests `url`, connecting only to `addrs`, reading within `limit`.
    fn get(
        &self,
        url: &Url,
        addrs: &[SocketAddr],
        limit: BodyLimit,
    ) -> impl Future<Output = Result<Hop, FetchError>> + Send;
}

fn v4_is_global(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(a == 0
        || a == 10
        || (a == 100 && (64..=127).contains(&b))
        || a == 127
        || (a == 169 && b == 254)
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 0 && c == 2)
        || (a == 192 && b == 88 && c == 99)
        || (a == 192 && b == 168)
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
        || a >= 224)
}

fn v6_is_global(ip: Ipv6Addr) -> bool {
    let segments = ip.segments();
    let [s0, s1, s2, s3, s4, s5, s6, s7] = segments;
    if ip.is_unspecified() || ip.is_loopback() {
        return false;
    }
    // IPv4-mapped (::ffff:a.b.c.d): judge the embedded address.
    if segments[..5] == [0; 5] && s5 == 0xffff {
        return v4_is_global(embedded_v4(s6, s7));
    }
    // IPv4-compatible (::a.b.c.d) is deprecated and never global.
    if segments[..6] == [0; 6] {
        return false;
    }
    // NAT64 (64:ff9b::/96): judge the embedded address; 64:ff9b:1::/48 is local use.
    if s0 == 0x64 && s1 == 0xff9b {
        return s2 == 0 && s3 == 0 && s4 == 0 && s5 == 0 && v4_is_global(embedded_v4(s6, s7));
    }
    // 6to4 (2002::/16) embeds an IPv4 address in bits 16..48.
    if s0 == 0x2002 {
        return v4_is_global(embedded_v4(s1, s2));
    }
    (s0 & 0xe000) == 0x2000 // only global unicast 2000::/3
        && !((s0 == 0x2001 && s1 < 0x0200) // IETF protocol assignments 2001::/23 (includes Teredo)
        || (s0 == 0x2001 && s1 == 0x0db8) // documentation
        || s0 == 0x3fff) // documentation 3fff::/20
}

fn embedded_v4(high: u16, low: u16) -> Ipv4Addr {
    let [a, b] = high.to_be_bytes();
    let [c, d] = low.to_be_bytes();
    Ipv4Addr::new(a, b, c, d)
}

/// True when `ip` is a globally routable unicast address.
#[must_use]
pub fn is_global(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => v4_is_global(ip),
        IpAddr::V6(ip) => v6_is_global(ip),
    }
}

/// Checks the shape of a URL before any DNS or network work.
fn check_url(url: &Url) -> Result<(Domain, u16), FetchError> {
    let default_port = match url.scheme() {
        "http" => 80,
        "https" => 443,
        _ => return Err(FetchError::Blocked),
    };
    if !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return Err(FetchError::Blocked);
    }
    match url.host() {
        Some(Host::Domain(name)) => {
            let domain = Domain::parse(name).map_err(|_| FetchError::Blocked)?;
            Ok((domain, default_port))
        }
        _ => Err(FetchError::Blocked),
    }
}

/// A [`Fetcher`] that enforces the outbound safety policy over a [`Transport`].
pub struct SafeFetcher<R, T> {
    resolver: R,
    transport: T,
    max_redirects: u32,
}

impl<R: HostResolver, T: Transport> SafeFetcher<R, T> {
    /// Builds a fetcher that follows at most `max_redirects` redirects.
    pub fn new(resolver: R, transport: T, max_redirects: u32) -> Self {
        Self {
            resolver,
            transport,
            max_redirects,
        }
    }

    async fn validated_addrs(
        &self,
        domain: &Domain,
        port: u16,
    ) -> Result<Vec<SocketAddr>, FetchError> {
        let ips = self
            .resolver
            .ips(domain.as_str())
            .await
            .map_err(|error| match error {
                DnsError::NotFound => FetchError::NotFound,
                DnsError::Transient => FetchError::Transient,
            })?;
        if ips.is_empty() || !ips.iter().all(|ip| is_global(*ip)) {
            return Err(FetchError::Blocked);
        }
        Ok(ips
            .into_iter()
            .map(|ip| SocketAddr::new(ip, port))
            .collect())
    }
}

impl<R: HostResolver, T: Transport> Fetcher for SafeFetcher<R, T> {
    async fn get(&self, url: &Url, limit: BodyLimit) -> Result<Fetched, FetchError> {
        let mut current = url.clone();
        let mut redirects = 0;
        loop {
            let (domain, port) = check_url(&current)?;
            let addrs = self.validated_addrs(&domain, port).await?;
            match self.transport.get(&current, &addrs, limit).await? {
                Hop::Body(mut body) => {
                    if body.len() > limit.max() {
                        if matches!(limit, BodyLimit::Reject(_)) {
                            return Err(FetchError::TooLarge);
                        }
                        body.truncate(limit.max());
                    }
                    return Ok(Fetched { url: current, body });
                }
                Hop::Redirect(location) => {
                    redirects += 1;
                    if redirects > self.max_redirects {
                        return Err(FetchError::Invalid);
                    }
                    let next = current.join(&location).map_err(|_| FetchError::Invalid)?;
                    if current.scheme() == "https" && next.scheme() != "https" {
                        return Err(FetchError::Blocked);
                    }
                    current = next;
                }
                Hop::Status(404 | 410) => return Err(FetchError::NotFound),
                Hop::Status(429 | 500..=599) => return Err(FetchError::Transient),
                Hop::Status(400..=499) => return Err(FetchError::NotFound),
                Hop::Status(_) => return Err(FetchError::Invalid),
            }
        }
    }
}

/// Production timeouts and identity for [`UreqTransport`].
#[derive(Clone, Debug)]
pub struct TransportConfig {
    /// Time allowed to establish a connection.
    pub connect_timeout: Duration,
    /// Time allowed for the whole request.
    pub total_timeout: Duration,
    /// The `User-Agent` sent to sender domains.
    pub user_agent: String,
}

/// Connects only to the pre-validated addresses, whatever the URL's host resolves to.
#[derive(Debug)]
struct PinnedResolver {
    addrs: Vec<SocketAddr>,
}

impl ureq::unversioned::resolver::Resolver for PinnedResolver {
    fn resolve(
        &self,
        _uri: &ureq::http::Uri,
        _config: &ureq::config::Config,
        _timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let mut resolved = self.empty();
        for addr in self.addrs.iter().take(16) {
            resolved.push(*addr);
        }
        if resolved.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(resolved)
    }
}

/// The production transport: ureq on a blocking thread, one agent per request.
#[derive(Clone, Debug)]
pub struct UreqTransport {
    config: TransportConfig,
    permits: std::sync::Arc<tokio::sync::Semaphore>,
}

impl UreqTransport {
    /// Builds a transport with the given timeouts and `User-Agent`.
    #[must_use]
    pub fn new(config: TransportConfig, max_concurrent: usize) -> Self {
        Self {
            config,
            permits: std::sync::Arc::new(tokio::sync::Semaphore::new(max_concurrent.max(1))),
        }
    }
}

fn map_ureq_error(error: &ureq::Error) -> FetchError {
    match error {
        ureq::Error::BodyExceedsLimit(_) => FetchError::TooLarge,
        ureq::Error::HostNotFound | ureq::Error::BadUri(_) | ureq::Error::Protocol(_) => {
            FetchError::Invalid
        }
        _ => FetchError::Transient,
    }
}

/// The agent settings: no proxy, no redirects, native TLS and the configured limits.
///
/// `ureq` defaults to Rustls, which is not compiled in, so native TLS must be
/// selected explicitly or the first HTTPS request panics or fails.
fn agent_config(config: &TransportConfig) -> ureq::config::Config {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .user_agent(config.user_agent.clone())
        .timeout_connect(Some(config.connect_timeout))
        .timeout_global(Some(config.total_timeout))
        .max_response_header_size(16 * 1024)
        .build()
}

fn blocking_get(
    config: &TransportConfig,
    url: &Url,
    addrs: Vec<SocketAddr>,
    limit: BodyLimit,
) -> Result<Hop, FetchError> {
    let agent_config = agent_config(config);
    let agent = ureq::Agent::with_parts(
        agent_config,
        ureq::unversioned::transport::DefaultConnector::default(),
        PinnedResolver { addrs },
    );
    let mut response = agent
        .get(url.as_str())
        .call()
        .map_err(|error| map_ureq_error(&error))?;
    let status = response.status().as_u16();
    if (300..400).contains(&status) {
        let location = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
            .ok_or(FetchError::Invalid)?;
        return Ok(Hop::Redirect(location));
    }
    if !(200..300).contains(&status) {
        return Ok(Hop::Status(status));
    }
    let max = u64::try_from(limit.max()).unwrap_or(u64::MAX);
    let body = match limit {
        BodyLimit::Reject(_) => response
            .body_mut()
            .with_config()
            .limit(max)
            .read_to_vec()
            .map_err(|error| map_ureq_error(&error))?,
        BodyLimit::Truncate(_) => {
            let mut body = Vec::new();
            response
                .body_mut()
                .as_reader()
                .take(max)
                .read_to_end(&mut body)
                .map_err(|_| FetchError::Transient)?;
            body
        }
    };
    Ok(Hop::Body(body))
}

impl Transport for UreqTransport {
    async fn get(
        &self,
        url: &Url,
        addrs: &[SocketAddr],
        limit: BodyLimit,
    ) -> Result<Hop, FetchError> {
        let permit = std::sync::Arc::clone(&self.permits)
            .try_acquire_owned()
            .map_err(|_| FetchError::Transient)?;
        let config = self.config.clone();
        let url = url.clone();
        let addrs = addrs.to_vec();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            blocking_get(&config, &url, addrs, limit)
        })
        .await
        .map_err(|_| FetchError::Transient)?
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::net::{IpAddr, SocketAddr};
    use std::sync::Mutex;

    use url::Url;

    use super::{
        BodyLimit, FetchError, Fetcher, Hop, SafeFetcher, Transport, TransportConfig, agent_config,
        is_global,
    };
    use crate::dns::{DnsError, HostResolver};

    fn ip(text: &str) -> IpAddr {
        text.parse().expect("synthetic address")
    }

    #[test]
    fn blocks_every_non_global_range() {
        for blocked in [
            "0.0.0.0",
            "10.1.2.3",
            "100.64.0.1",
            "100.100.100.200",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.1",
            "192.0.2.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:169.254.169.254",
            "::10.0.0.1",
            "64:ff9b::7f00:1",
            "64:ff9b::a00:1",
            "64:ff9b:1::1",
            "2002:7f00:1::1",
            "2002:a9fe:a9fe::1",
            "fc00::1",
            "fd00:ec2::254",
            "fe80::1",
            "fec0::1",
            "ff02::1",
            "100::1",
            "2001::1",
            "2001:db8::1",
            "3fff::1",
            "100:0:0:1::1",
            "4000::1",
            "5f00::1",
            "e000::1",
        ] {
            assert!(!is_global(ip(blocked)), "{blocked} must be blocked");
        }
    }

    #[test]
    fn allows_public_addresses() {
        for allowed in [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "172.15.0.1",
            "172.32.0.1",
            "100.63.255.255",
            "100.128.0.1",
            "::ffff:8.8.8.8",
            "64:ff9b::808:808",
            "2002:808:808::1",
            "2606:4700:4700::1111",
            "2a00:1450:4001::1",
        ] {
            assert!(is_global(ip(allowed)), "{allowed} must be allowed");
        }
    }

    #[test]
    fn the_agent_uses_native_tls_and_never_follows_redirects_or_proxies() {
        let config = agent_config(&TransportConfig {
            connect_timeout: std::time::Duration::from_secs(3),
            total_timeout: std::time::Duration::from_secs(5),
            user_agent: "HotkeyGlyphs/test".to_owned(),
        });
        assert_eq!(
            config.tls_config().provider(),
            ureq::tls::TlsProvider::NativeTls
        );
        assert_eq!(config.max_redirects(), 0);
        assert!(config.proxy().is_none());
        assert!(!config.http_status_as_error());
    }

    struct FakeHosts(HashMap<&'static str, Result<Vec<IpAddr>, DnsError>>);

    impl HostResolver for FakeHosts {
        async fn ips(&self, host: &str) -> Result<Vec<IpAddr>, DnsError> {
            self.0.get(host).cloned().unwrap_or(Err(DnsError::NotFound))
        }
    }

    /// Serves scripted hops by URL and records the addresses it was told to use.
    struct FakeTransport {
        hops: Mutex<HashMap<String, Hop>>,
        connected: Mutex<Vec<(String, Vec<SocketAddr>)>>,
    }

    impl FakeTransport {
        fn new(hops: &[(&str, Hop)]) -> Self {
            Self {
                hops: Mutex::new(
                    hops.iter()
                        .map(|(url, hop)| ((*url).to_owned(), hop.clone()))
                        .collect(),
                ),
                connected: Mutex::default(),
            }
        }
    }

    impl Transport for &FakeTransport {
        async fn get(
            &self,
            url: &Url,
            addrs: &[SocketAddr],
            _limit: BodyLimit,
        ) -> Result<Hop, FetchError> {
            self.connected
                .lock()
                .expect("test lock")
                .push((url.as_str().to_owned(), addrs.to_vec()));
            self.hops
                .lock()
                .expect("test lock")
                .get(url.as_str())
                .cloned()
                .ok_or(FetchError::Transient)
        }
    }

    fn hosts() -> FakeHosts {
        let public = vec![ip("93.184.216.34")];
        FakeHosts(HashMap::from([
            ("example.com", Ok(public.clone())),
            ("www.example.com", Ok(public.clone())),
            ("cdn.example.org", Ok(public)),
            ("internal.example.com", Ok(vec![ip("10.0.0.5")])),
            (
                "mixed.example.com",
                Ok(vec![ip("93.184.216.34"), ip("127.0.0.1")]),
            ),
            ("flaky.example.com", Err(DnsError::Transient)),
        ]))
    }

    fn url(text: &str) -> Url {
        Url::parse(text).expect("synthetic url")
    }

    async fn fetch(transport: &FakeTransport, target: &str) -> Result<super::Fetched, FetchError> {
        SafeFetcher::new(hosts(), transport, 3)
            .get(&url(target), BodyLimit::Reject(1024))
            .await
    }

    #[tokio::test]
    async fn pins_the_connection_to_the_validated_address() {
        let transport = FakeTransport::new(&[("https://example.com/", Hop::Body(b"ok".to_vec()))]);
        let fetched = fetch(&transport, "https://example.com/")
            .await
            .expect("fetched");
        assert_eq!(fetched.body, b"ok");
        let connected = transport.connected.lock().expect("test lock");
        assert_eq!(
            connected[0].1,
            vec![SocketAddr::new(ip("93.184.216.34"), 443)]
        );
    }

    #[tokio::test]
    async fn rejects_unsafe_urls_before_any_network_work() {
        let transport = FakeTransport::new(&[]);
        for target in [
            "ftp://example.com/",
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://example.com:8443/",
            "http://example.com:81/x",
            "https://user:pass@example.com/",
            "https://localhost/",
            "https://printer.local/",
            "file:///etc/passwd",
        ] {
            let result = fetch(&transport, target).await;
            assert_eq!(result, Err(FetchError::Blocked), "{target}");
        }
        assert!(transport.connected.lock().expect("test lock").is_empty());
    }

    #[tokio::test]
    async fn blocks_hosts_that_resolve_to_private_or_mixed_addresses() {
        let transport = FakeTransport::new(&[]);
        assert_eq!(
            fetch(&transport, "https://internal.example.com/").await,
            Err(FetchError::Blocked)
        );
        assert_eq!(
            fetch(&transport, "https://mixed.example.com/").await,
            Err(FetchError::Blocked)
        );
        assert!(transport.connected.lock().expect("test lock").is_empty());
    }

    #[tokio::test]
    async fn maps_dns_failures() {
        let transport = FakeTransport::new(&[]);
        assert_eq!(
            fetch(&transport, "https://missing.example.com/").await,
            Err(FetchError::NotFound)
        );
        assert_eq!(
            fetch(&transport, "https://flaky.example.com/").await,
            Err(FetchError::Transient)
        );
    }

    #[tokio::test]
    async fn follows_redirects_and_revalidates_each_hop() {
        let transport = FakeTransport::new(&[
            (
                "https://example.com/",
                Hop::Redirect("https://www.example.com/a".into()),
            ),
            ("https://www.example.com/a", Hop::Redirect("/b".into())),
            ("https://www.example.com/b", Hop::Body(b"done".to_vec())),
        ]);
        let fetched = fetch(&transport, "https://example.com/")
            .await
            .expect("fetched");
        assert_eq!(fetched.url.as_str(), "https://www.example.com/b");
        assert_eq!(fetched.body, b"done");
    }

    #[tokio::test]
    async fn blocks_redirects_to_private_hosts_ports_schemes_and_downgrades() {
        for location in [
            "https://internal.example.com/",
            "http://127.0.0.1/admin",
            "https://example.com:8443/",
            "ftp://example.com/",
            "http://example.com/plain",
        ] {
            let transport =
                FakeTransport::new(&[("https://example.com/", Hop::Redirect(location.into()))]);
            assert_eq!(
                fetch(&transport, "https://example.com/").await,
                Err(FetchError::Blocked),
                "{location}"
            );
        }
    }

    struct Rebinding(Mutex<Vec<IpAddr>>);

    impl HostResolver for Rebinding {
        async fn ips(&self, _host: &str) -> Result<Vec<IpAddr>, DnsError> {
            Ok(vec![self.0.lock().expect("test lock").remove(0)])
        }
    }

    #[tokio::test]
    async fn a_name_that_rebinds_to_a_private_address_is_refused_on_the_next_hop() {
        for private in ["127.0.0.1", "169.254.169.254", "10.0.0.5", "fd00:ec2::254"] {
            let transport =
                FakeTransport::new(&[("https://example.com/", Hop::Redirect("/next".into()))]);
            let resolver = Rebinding(Mutex::new(vec![ip("93.184.216.34"), ip(private)]));
            let result = SafeFetcher::new(resolver, &transport, 3)
                .get(&url("https://example.com/"), BodyLimit::Reject(1024))
                .await;
            assert_eq!(result, Err(FetchError::Blocked), "{private}");
            let connected = transport.connected.lock().expect("test lock");
            assert_eq!(
                connected.as_slice(),
                [(
                    "https://example.com/".to_owned(),
                    vec![SocketAddr::new(ip("93.184.216.34"), 443)]
                )]
            );
        }
    }

    #[tokio::test]
    async fn address_literals_in_other_notations_are_refused() {
        let transport = FakeTransport::new(&[]);
        for target in [
            "http://2130706433/",
            "http://0x7f000001/",
            "http://0177.0.0.1/",
            "http://127.1/",
            "http://[::ffff:127.0.0.1]/",
            "http://localhost./",
            "http://metadata.google.internal/",
        ] {
            assert_eq!(
                fetch(&transport, target).await,
                Err(FetchError::Blocked),
                "{target}"
            );
        }
        assert!(transport.connected.lock().expect("test lock").is_empty());
    }

    #[tokio::test]
    async fn stops_after_the_redirect_limit() {
        let transport = FakeTransport::new(&[
            ("https://example.com/", Hop::Redirect("/1".into())),
            ("https://example.com/1", Hop::Redirect("/2".into())),
            ("https://example.com/2", Hop::Redirect("/3".into())),
            ("https://example.com/3", Hop::Redirect("/4".into())),
            ("https://example.com/4", Hop::Body(b"late".to_vec())),
        ]);
        assert_eq!(
            fetch(&transport, "https://example.com/").await,
            Err(FetchError::Invalid)
        );
    }

    #[tokio::test]
    async fn truncate_mode_keeps_the_prefix_instead_of_failing() {
        let transport =
            FakeTransport::new(&[("https://example.com/page", Hop::Body(vec![9; 4096]))]);
        let fetched = SafeFetcher::new(hosts(), &transport, 3)
            .get(&url("https://example.com/page"), BodyLimit::Truncate(1024))
            .await
            .expect("a long page is cut, not refused");
        assert_eq!(fetched.body.len(), 1024);
        let refused = SafeFetcher::new(hosts(), &transport, 3)
            .get(&url("https://example.com/page"), BodyLimit::Reject(1024))
            .await;
        assert_eq!(refused, Err(FetchError::TooLarge));
    }

    #[tokio::test]
    async fn maps_statuses_and_enforces_the_body_cap() {
        let transport = FakeTransport::new(&[
            ("https://example.com/", Hop::Status(404)),
            ("https://example.com/gone", Hop::Status(410)),
            ("https://example.com/denied", Hop::Status(403)),
            ("https://example.com/boom", Hop::Status(503)),
            ("https://example.com/slow", Hop::Status(429)),
            ("https://example.com/weird", Hop::Status(204)),
            ("https://example.com/big", Hop::Body(vec![0; 2048])),
        ]);
        assert_eq!(
            fetch(&transport, "https://example.com/").await,
            Err(FetchError::NotFound)
        );
        assert_eq!(
            fetch(&transport, "https://example.com/gone").await,
            Err(FetchError::NotFound)
        );
        assert_eq!(
            fetch(&transport, "https://example.com/denied").await,
            Err(FetchError::NotFound)
        );
        assert_eq!(
            fetch(&transport, "https://example.com/boom").await,
            Err(FetchError::Transient)
        );
        assert_eq!(
            fetch(&transport, "https://example.com/slow").await,
            Err(FetchError::Transient)
        );
        assert_eq!(
            fetch(&transport, "https://example.com/weird").await,
            Err(FetchError::Invalid)
        );
        assert_eq!(
            fetch(&transport, "https://example.com/big").await,
            Err(FetchError::TooLarge)
        );
    }
}
