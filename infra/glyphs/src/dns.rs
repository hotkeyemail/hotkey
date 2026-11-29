//! DNS seams: `TXT` records for DMARC and BIMI, and addresses for outbound fetches.

use std::fmt;
use std::future::Future;
use std::net::IpAddr;
use std::time::Duration;

use hickory_resolver::TokioResolver;
use hickory_resolver::config::{NameServerConfig, ResolverConfig};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use hickory_resolver::proto::rr::RData;

/// Why a lookup produced no records.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DnsError {
    /// The name or record set does not exist. A definitive answer.
    NotFound,
    /// A timeout or server failure. Worth retrying later.
    Transient,
}

impl fmt::Display for DnsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "no such record",
            Self::Transient => "temporary dns failure",
        })
    }
}

impl std::error::Error for DnsError {}

/// Reads `TXT` records. Each record's character strings are joined.
pub trait TxtResolver: Send + Sync {
    /// Returns every `TXT` record at `name`.
    fn txt(&self, name: &str) -> impl Future<Output = Result<Vec<String>, DnsError>> + Send;
}

/// Resolves a host name to addresses, for outbound fetches.
pub trait HostResolver: Send + Sync {
    /// Returns every address of `host`.
    fn ips(&self, host: &str) -> impl Future<Output = Result<Vec<IpAddr>, DnsError>> + Send;
}

impl<T: TxtResolver + ?Sized> TxtResolver for std::sync::Arc<T> {
    fn txt(&self, name: &str) -> impl Future<Output = Result<Vec<String>, DnsError>> + Send {
        (**self).txt(name)
    }
}

impl<T: HostResolver + ?Sized> HostResolver for std::sync::Arc<T> {
    fn ips(&self, host: &str) -> impl Future<Output = Result<Vec<IpAddr>, DnsError>> + Send {
        (**self).ips(host)
    }
}

/// The production resolver, using the system's name servers.
pub struct SystemDns {
    resolver: TokioResolver,
    timeout: Duration,
}

impl SystemDns {
    /// Builds a resolver. With no `servers` it reads the system configuration;
    /// otherwise it queries exactly those name servers over UDP and TCP.
    ///
    /// # Errors
    /// Returns [`DnsError::Transient`] when the configuration cannot be read.
    pub fn new(timeout: Duration, servers: &[IpAddr]) -> Result<Self, DnsError> {
        let mut builder = if servers.is_empty() {
            TokioResolver::builder_tokio().map_err(|_| DnsError::Transient)?
        } else {
            let name_servers = servers
                .iter()
                .map(|ip| NameServerConfig::udp_and_tcp(*ip))
                .collect();
            TokioResolver::builder_with_config(
                ResolverConfig::from_name_servers(name_servers),
                TokioRuntimeProvider::default(),
            )
        };
        builder.options_mut().timeout = timeout;
        builder.options_mut().attempts = 2;
        let resolver = builder.build().map_err(|_| DnsError::Transient)?;
        Ok(Self { resolver, timeout })
    }
}

fn rooted(name: &str) -> String {
    format!("{}.", name.trim_end_matches('.'))
}

fn classify(error: &hickory_resolver::net::NetError) -> DnsError {
    if error.is_nx_domain() || error.is_no_records_found() {
        DnsError::NotFound
    } else {
        DnsError::Transient
    }
}

impl TxtResolver for SystemDns {
    async fn txt(&self, name: &str) -> Result<Vec<String>, DnsError> {
        let lookup = tokio::time::timeout(self.timeout * 2, self.resolver.txt_lookup(rooted(name)))
            .await
            .map_err(|_| DnsError::Transient)?
            .map_err(|error| classify(&error))?;
        let records = lookup
            .answers()
            .iter()
            .filter_map(|record| match &record.data {
                RData::TXT(txt) => {
                    let joined: Vec<u8> = txt
                        .txt_data
                        .iter()
                        .flat_map(|part| part.iter().copied())
                        .collect();
                    String::from_utf8(joined).ok()
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        if records.is_empty() {
            Err(DnsError::NotFound)
        } else {
            Ok(records)
        }
    }
}

impl HostResolver for SystemDns {
    async fn ips(&self, host: &str) -> Result<Vec<IpAddr>, DnsError> {
        let lookup = tokio::time::timeout(self.timeout * 2, self.resolver.lookup_ip(rooted(host)))
            .await
            .map_err(|_| DnsError::Transient)?
            .map_err(|error| classify(&error))?;
        let ips = lookup.iter().collect::<Vec<_>>();
        if ips.is_empty() {
            Err(DnsError::NotFound)
        } else {
            Ok(ips)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::rooted;

    #[test]
    fn names_are_queried_as_fully_qualified_so_search_suffixes_never_apply() {
        assert_eq!(rooted("_dmarc.brand.com"), "_dmarc.brand.com.");
        assert_eq!(rooted("brand.com."), "brand.com.");
    }
}
