use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use ureq::Error;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

pub(super) fn is_public_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [first, second, third, _] = address.octets();
    !(address.is_unspecified()
        || address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_broadcast()
        || address.is_multicast()
        || address.is_documentation()
        || first == 0
        || (first == 100 && (64..128).contains(&second))
        || (first == 192 && second == 0 && third == 0)
        || (first == 198 && (18..20).contains(&second))
        || (first == 192 && second == 88 && third == 99)
        || (first == 192 && second == 31 && third == 196)
        || (first == 192 && second == 52 && third == 193)
        || (first == 192 && second == 175 && third == 48)
        || first >= 240)
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    if let Some(mapped) = address.to_ipv4_mapped() {
        return is_public_v4(mapped);
    }
    let segments = address.segments();
    let first = segments[0];
    let second = segments[1];
    !(address.is_unspecified()
        || address.is_loopback()
        || address.is_multicast()
        || segments[..6].iter().all(|&segment| segment == 0)
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        || (first & 0xffc0) == 0xfec0
        || (first == 0x0100 && segments[1..4].iter().all(|&segment| segment == 0))
        || (first == 0x2001 && second < 0x0200)
        || (first == 0x2001 && second == 0x0db8)
        || first == 0x2002
        || (first == 0x3fff && (second & 0xf000) == 0)
        || first == 0x5f00
        || (first == 0x0064 && second == 0xff9b))
}

#[derive(Debug)]
pub(super) struct PublicAddressResolver {
    allowed: fn(IpAddr) -> bool,
}

impl PublicAddressResolver {
    pub(super) const fn new() -> Self {
        Self::allowing(is_public_address)
    }

    pub(super) const fn allowing(allowed: fn(IpAddr) -> bool) -> Self {
        Self { allowed }
    }
}

impl Resolver for PublicAddressResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let addresses = DefaultResolver::default().resolve(uri, config, timeout)?;
        if addresses.iter().all(|address| (self.allowed)(address.ip())) {
            Ok(addresses)
        } else {
            Err(Error::Io(io::Error::from(io::ErrorKind::PermissionDenied)))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::IpAddr;

    use super::is_public_address;

    fn public(text: &str) -> bool {
        is_public_address(text.parse::<IpAddr>().expect("synthetic address"))
    }

    #[test]
    fn ordinary_internet_addresses_are_public() {
        for address in [
            "93.184.216.34",
            "8.8.8.8",
            "1.1.1.1",
            "2606:4700:4700::1111",
        ] {
            assert!(public(address), "{address}");
        }
    }

    #[test]
    fn local_private_and_reserved_ranges_are_not() {
        for address in [
            "0.0.0.0",
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "100.127.255.255",
            "192.0.0.1",
            "198.18.0.1",
            "192.88.99.2",
            "192.31.196.1",
            "192.52.193.1",
            "192.175.48.1",
            "::ffff:192.88.99.2",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
            "192.0.2.1",
            "::",
            "::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "2001:db8::1",
            "64:ff9b::1",
            "64:ff9b:1::1",
            "2001:2::1",
            "2001::1",
            "2001:10::1",
            "2002:7f00:1::1",
            "100::1",
            "3fff::1",
            "3fff:fff::1",
            "5f00::1",
            "::7f00:1",
            "::a00:1",
        ] {
            assert!(!public(address), "{address}");
        }
    }
}
