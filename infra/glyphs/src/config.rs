//! Validated configuration from flags and environment variables.
//!
//! Defaults are safe locally: both listeners bind to loopback and no secret is
//! needed. An ops listener on a non-loopback address refuses to start without a
//! bearer token.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use url::Url;

use crate::cache::CachePolicy;
use crate::lookup::LookupConfig;

const MIN_TOKEN_LEN: usize = 16;

/// Why a setting was refused.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConfigError {
    /// A setting that is malformed or out of range.
    Invalid {
        /// The environment variable that names the setting.
        name: &'static str,
        /// What is wrong, without echoing the value.
        reason: &'static str,
    },
    /// A non-loopback ops address without a usable bearer token.
    UnsafeOps,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid { name, reason } => write!(f, "{name}: {reason}"),
            Self::UnsafeOps => write!(
                f,
                "GLYPHS_OPS_BIND is not a loopback address; set GLYPHS_OPS_TOKEN to a secret of at least {MIN_TOKEN_LEN} characters"
            ),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Everything the server needs to start.
#[derive(Clone)]
pub struct Config {
    /// Public listener address.
    pub public_bind: SocketAddr,
    /// Ops listener address.
    pub ops_bind: SocketAddr,
    /// Bearer token for `/metrics`.
    pub ops_token: Option<String>,
    /// The `User-Agent` prefix a Hotkey client sends.
    pub client_product: String,
    /// Contact URL placed in the outbound `User-Agent`.
    pub contact_url: Option<String>,
    /// Header carrying the client address behind a trusted proxy.
    pub trusted_proxy_header: Option<String>,
    /// Answer cache bounds and lifetimes.
    pub cache: CachePolicy,
    /// Upstream work limits.
    pub lookup: LookupConfig,
    /// Requests per client per minute.
    pub rate_per_minute: u32,
    /// Clients the rate limiter tracks at once.
    pub rate_tracked_clients: usize,
    /// Connections served at once on each listener.
    pub max_connections: usize,
    /// Outbound connect timeout.
    pub connect_timeout: Duration,
    /// Outbound total timeout per request.
    pub fetch_timeout: Duration,
    /// DNS timeout.
    pub dns_timeout: Duration,
    /// Name servers to query; empty means the system configuration.
    pub dns_servers: Vec<IpAddr>,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("public_bind", &self.public_bind)
            .field("ops_bind", &self.ops_bind)
            .field("ops_token", &self.ops_token.as_ref().map(|_| "<redacted>"))
            .field("client_product", &self.client_product)
            .finish_non_exhaustive()
    }
}

fn number<T: std::str::FromStr>(
    get: &impl Fn(&str) -> Option<String>,
    name: &'static str,
    default: T,
    valid: impl Fn(&T) -> bool,
) -> Result<T, ConfigError> {
    match get(name) {
        None => Ok(default),
        Some(text) => match text.trim().parse::<T>() {
            Ok(value) if valid(&value) => Ok(value),
            _ => Err(ConfigError::Invalid {
                name,
                reason: "not a number in the allowed range",
            }),
        },
    }
}

fn address(
    get: &impl Fn(&str) -> Option<String>,
    name: &'static str,
    default: &str,
) -> Result<SocketAddr, ConfigError> {
    get(name)
        .as_deref()
        .unwrap_or(default)
        .trim()
        .parse()
        .map_err(|_| ConfigError::Invalid {
            name,
            reason: "not a socket address such as 127.0.0.1:8080",
        })
}

impl Config {
    /// Reads and validates settings from `get`, which maps `GLYPHS_*` names to values.
    ///
    /// # Errors
    /// Returns a [`ConfigError`] for the first invalid or unsafe setting.
    pub fn from_settings(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let public_bind = address(&get, "GLYPHS_BIND", "127.0.0.1:8080")?;
        let ops_bind = address(&get, "GLYPHS_OPS_BIND", "127.0.0.1:8081")?;
        let ops_token = get("GLYPHS_OPS_TOKEN").filter(|token| !token.is_empty());
        if let Some(token) = &ops_token
            && (token.len() < MIN_TOKEN_LEN || token.bytes().any(|byte| byte.is_ascii_control()))
        {
            return Err(ConfigError::Invalid {
                name: "GLYPHS_OPS_TOKEN",
                reason: "must be at least 16 printable characters",
            });
        }
        if !ops_bind.ip().is_loopback() && ops_token.is_none() {
            return Err(ConfigError::UnsafeOps);
        }
        let client_product =
            get("GLYPHS_CLIENT_PRODUCT").unwrap_or_else(|| "Hotkey Email/".to_owned());
        if client_product.is_empty()
            || client_product.len() > 64
            || !client_product
                .bytes()
                .all(|byte| byte.is_ascii_graphic() || byte == b' ')
        {
            return Err(ConfigError::Invalid {
                name: "GLYPHS_CLIENT_PRODUCT",
                reason: "must be 1 to 64 printable ASCII characters",
            });
        }
        let contact_url = match get("GLYPHS_CONTACT_URL").filter(|value| !value.is_empty()) {
            None => None,
            Some(value) => match Url::parse(&value) {
                Ok(url)
                    if matches!(url.scheme(), "http" | "https")
                        && !value.bytes().any(|b| b.is_ascii_control() || b == b' ') =>
                {
                    Some(value)
                }
                _ => {
                    return Err(ConfigError::Invalid {
                        name: "GLYPHS_CONTACT_URL",
                        reason: "must be an http or https URL",
                    });
                }
            },
        };
        let trusted_proxy_header =
            match get("GLYPHS_TRUSTED_PROXY_HEADER").filter(|value| !value.is_empty()) {
                None => None,
                Some(value) => {
                    if hyper::header::HeaderName::from_bytes(value.as_bytes()).is_err() {
                        return Err(ConfigError::Invalid {
                            name: "GLYPHS_TRUSTED_PROXY_HEADER",
                            reason: "not a valid header name",
                        });
                    }
                    Some(value.to_ascii_lowercase())
                }
            };
        let dns_servers = match get("GLYPHS_DNS_SERVERS").filter(|value| !value.trim().is_empty()) {
            None => Vec::new(),
            Some(value) => {
                let servers: Result<Vec<IpAddr>, _> =
                    value.split(',').map(|part| part.trim().parse()).collect();
                match servers {
                    Ok(servers) if servers.len() <= 8 => servers,
                    _ => {
                        return Err(ConfigError::Invalid {
                            name: "GLYPHS_DNS_SERVERS",
                            reason: "must be up to 8 comma-separated IP addresses",
                        });
                    }
                }
            }
        };
        let defaults = CachePolicy::default();
        let max_entries = number(
            &get,
            "GLYPHS_CACHE_MAX_ENTRIES",
            defaults.max_entries,
            |v| (1..=5_000_000).contains(v),
        )?;
        let max_megabytes = number(
            &get,
            "GLYPHS_CACHE_MAX_MB",
            defaults.max_bytes / (1024 * 1024),
            |v| (1..=16_384).contains(v),
        )?;
        let lookup_defaults = LookupConfig::default();
        Ok(Self {
            public_bind,
            ops_bind,
            ops_token,
            client_product,
            contact_url,
            trusted_proxy_header,
            cache: CachePolicy {
                max_entries,
                max_bytes: max_megabytes * 1024 * 1024,
                ..defaults
            },
            lookup: LookupConfig {
                max_concurrent: number(
                    &get,
                    "GLYPHS_MAX_CONCURRENT_LOOKUPS",
                    lookup_defaults.max_concurrent,
                    |v| (1..=1_024).contains(v),
                )?,
                ..lookup_defaults
            },
            rate_per_minute: number(&get, "GLYPHS_RATE_PER_MINUTE", 120, |v| {
                (1..=1_000_000).contains(v)
            })?,
            rate_tracked_clients: number(&get, "GLYPHS_RATE_TRACKED_CLIENTS", 100_000, |v| {
                (1..=10_000_000).contains(v)
            })?,
            max_connections: number(&get, "GLYPHS_MAX_CONNECTIONS", 1_024, |v| {
                (1..=100_000).contains(v)
            })?,
            connect_timeout: Duration::from_secs(number(
                &get,
                "GLYPHS_FETCH_CONNECT_SECS",
                3,
                |v| (1..=60).contains(v),
            )?),
            fetch_timeout: Duration::from_secs(number(&get, "GLYPHS_FETCH_TOTAL_SECS", 5, |v| {
                (1..=120).contains(v)
            })?),
            dns_timeout: Duration::from_secs(number(&get, "GLYPHS_DNS_TIMEOUT_SECS", 3, |v| {
                (1..=30).contains(v)
            })?),
            dns_servers,
        })
    }

    /// The `User-Agent` sent to sender domains.
    #[must_use]
    pub fn outbound_user_agent(&self) -> String {
        let version = env!("CARGO_PKG_VERSION");
        match &self.contact_url {
            Some(url) => format!("HotkeyGlyphs/{version} (+{url})"),
            None => format!("HotkeyGlyphs/{version}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::Duration;

    use super::{Config, ConfigError};

    fn config(settings: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let map: HashMap<String, String> = settings
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_settings(|name| map.get(name).cloned())
    }

    #[test]
    fn defaults_are_loopback_only_and_need_no_secret() {
        let config = config(&[]).expect("defaults are valid");
        assert!(config.public_bind.ip().is_loopback() && config.ops_bind.ip().is_loopback());
        assert_eq!(config.client_product, "Hotkey Email/");
        assert_eq!(config.ops_token, None);
        assert_eq!(config.connect_timeout, Duration::from_secs(3));
        assert_eq!(config.fetch_timeout, Duration::from_secs(5));
        assert_eq!(
            config.outbound_user_agent(),
            concat!("HotkeyGlyphs/", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn refuses_a_public_ops_listener_without_a_token() {
        let unsafe_ops = config(&[("GLYPHS_OPS_BIND", "0.0.0.0:9000")]);
        assert_eq!(unsafe_ops.err(), Some(ConfigError::UnsafeOps));
        assert!(config(&[("GLYPHS_OPS_BIND", "[::]:9000")]).is_err());
        assert!(
            config(&[
                ("GLYPHS_OPS_BIND", "10.0.0.5:9000"),
                ("GLYPHS_OPS_TOKEN", "short")
            ])
            .is_err()
        );
        let ok = config(&[
            ("GLYPHS_OPS_BIND", "10.0.0.5:9000"),
            ("GLYPHS_OPS_TOKEN", "0123456789abcdef-secret"),
        ]);
        assert!(ok.is_ok());
    }

    #[test]
    fn an_empty_token_counts_as_no_token() {
        assert_eq!(
            config(&[
                ("GLYPHS_OPS_BIND", "0.0.0.0:9000"),
                ("GLYPHS_OPS_TOKEN", "")
            ])
            .err(),
            Some(ConfigError::UnsafeOps)
        );
    }

    #[test]
    fn debug_output_redacts_the_token() {
        let config = config(&[("GLYPHS_OPS_TOKEN", "0123456789abcdef-secret")]).expect("valid");
        let shown = format!("{config:?}");
        assert!(!shown.contains("0123456789abcdef"), "{shown}");
        assert!(shown.contains("redacted"));
    }

    #[test]
    fn validates_each_setting_without_echoing_values() {
        for (name, value) in [
            ("GLYPHS_BIND", "not-an-address"),
            ("GLYPHS_CLIENT_PRODUCT", ""),
            ("GLYPHS_CLIENT_PRODUCT", "Hotkey\nEmail/"),
            ("GLYPHS_CONTACT_URL", "ftp://example.com"),
            ("GLYPHS_CONTACT_URL", "https://exa mple.com"),
            ("GLYPHS_TRUSTED_PROXY_HEADER", "bad header"),
            ("GLYPHS_CACHE_MAX_ENTRIES", "0"),
            ("GLYPHS_RATE_PER_MINUTE", "-1"),
            ("GLYPHS_FETCH_TOTAL_SECS", "9999"),
            ("GLYPHS_DNS_SERVERS", "not-an-ip"),
            ("GLYPHS_DNS_SERVERS", "1.1.1.1,"),
        ] {
            let error = config(&[(name, value)]).expect_err(name);
            assert!(
                !error.to_string().contains(value) || value.is_empty(),
                "{error} echoes {value}"
            );
        }
    }

    #[test]
    fn accepts_overrides_and_builds_the_outbound_agent() {
        let config = config(&[
            ("GLYPHS_CLIENT_PRODUCT", "Fork Mail/"),
            ("GLYPHS_CONTACT_URL", "https://glyphs.example.org/contact"),
            ("GLYPHS_TRUSTED_PROXY_HEADER", "X-Forwarded-For"),
            ("GLYPHS_CACHE_MAX_MB", "8"),
            ("GLYPHS_RATE_PER_MINUTE", "30"),
            ("GLYPHS_DNS_SERVERS", "10.0.0.2, 2001:db8::53"),
        ])
        .expect("valid");
        assert_eq!(config.dns_servers.len(), 2);
        assert_eq!(config.client_product, "Fork Mail/");
        assert_eq!(
            config.trusted_proxy_header.as_deref(),
            Some("x-forwarded-for")
        );
        assert_eq!(config.cache.max_bytes, 8 * 1024 * 1024);
        assert_eq!(config.rate_per_minute, 30);
        assert!(
            config
                .outbound_user_agent()
                .ends_with("(+https://glyphs.example.org/contact)")
        );
    }
}
