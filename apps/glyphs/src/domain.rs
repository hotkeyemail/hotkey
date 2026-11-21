//! Validated sender domains and the registrable-domain lookup.

use std::fmt;
use std::net::IpAddr;

use crate::providers;

/// Longest DNS name in bytes, without a trailing dot.
const MAX_NAME_LEN: usize = 253;
const MAX_LABEL_LEN: usize = 63;

/// Top-level names that never identify a public sender.
const RESERVED_SUFFIXES: [&str; 7] = [
    "local",
    "localhost",
    "internal",
    "test",
    "invalid",
    "example",
    "arpa",
];

/// Why an input is not a usable public domain.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DomainError {
    /// Empty, too long, or a label outside the DNS limits.
    BadShape,
    /// An IP literal, a port, userinfo or a path instead of a DNS name.
    NotAName,
    /// The name did not survive IDNA conversion.
    BadIdna,
    /// The suffix is not in the Public Suffix List, or is reserved.
    NotPublic,
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadShape => "domain has an invalid length or label",
            Self::NotAName => "input is not a bare DNS name",
            Self::BadIdna => "domain is not valid internationalized text",
            Self::NotPublic => "domain does not end in a public suffix",
        })
    }
}

impl std::error::Error for DomainError {}

/// A lowercase ASCII public DNS name with a known public suffix.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Domain(String);

impl Domain {
    /// Parses and normalizes `input`.
    ///
    /// # Errors
    /// Returns a [`DomainError`] when the input is not a bare, public DNS name.
    pub fn parse(input: &str) -> Result<Self, DomainError> {
        if input.is_empty() || input.len() > MAX_NAME_LEN * 4 {
            return Err(DomainError::BadShape);
        }
        if input.parse::<IpAddr>().is_ok()
            || input
                .bytes()
                .any(|byte| matches!(byte, b':' | b'/' | b'@' | b'?' | b'#' | b'[' | b'\\' | b' '))
        {
            return Err(DomainError::NotAName);
        }
        let ascii = idna::uts46::Uts46::new()
            .to_ascii(
                input.as_bytes(),
                idna::uts46::AsciiDenyList::STD3,
                idna::uts46::Hyphens::Allow,
                idna::uts46::DnsLength::Verify,
            )
            .map(|name| name.into_owned())
            .map_err(|_| DomainError::BadIdna)?;
        if ascii.is_empty() || ascii.len() > MAX_NAME_LEN || ascii.ends_with('.') {
            return Err(DomainError::BadShape);
        }
        if ascii.split('.').any(|label| {
            label.is_empty()
                || label.len() > MAX_LABEL_LEN
                || label.starts_with('-')
                || label.ends_with('-')
        }) {
            return Err(DomainError::BadShape);
        }
        if !ascii.contains('.') {
            return Err(DomainError::NotPublic);
        }
        let suffix = psl::suffix(ascii.as_bytes()).ok_or(DomainError::NotPublic)?;
        if !suffix.is_known() {
            return Err(DomainError::NotPublic);
        }
        let tld = ascii.rsplit('.').next().unwrap_or_default();
        if RESERVED_SUFFIXES.contains(&tld) || tld.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(DomainError::NotPublic);
        }
        Ok(Self(ascii))
    }

    /// The normalized ASCII name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The registrable (organizational) domain, or the domain itself when it is
    /// already registrable or a bare public suffix.
    #[must_use]
    pub fn registrable(&self) -> Self {
        match psl::domain(self.0.as_bytes()) {
            Some(domain) => match std::str::from_utf8(domain.as_bytes()) {
                Ok(name) => Self(name.to_owned()),
                Err(_) => self.clone(),
            },
            None => self.clone(),
        }
    }

    /// True when this domain is its own registrable domain.
    #[must_use]
    pub fn is_registrable(&self) -> bool {
        self.registrable() == *self
    }

    /// True for consumer mailbox and ISP domains, whose logo must not stand in
    /// for a person's address.
    #[must_use]
    pub fn is_mailbox_provider(&self) -> bool {
        providers::contains(self.as_str()) || providers::contains(self.registrable().as_str())
    }
}

impl fmt::Display for Domain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Domain, DomainError};

    fn parse(input: &str) -> Result<String, DomainError> {
        Domain::parse(input).map(|domain| domain.as_str().to_owned())
    }

    #[test]
    fn normalizes_case_and_internationalized_names() {
        assert_eq!(parse("ab--cd.com").as_deref(), Ok("ab--cd.com"));
        assert_eq!(parse("Example.COM").as_deref(), Ok("example.com"));
        assert_eq!(
            parse("bücher.example.de").as_deref(),
            Ok("xn--bcher-kva.example.de")
        );
        assert_eq!(
            parse("mail.example.co.uk").as_deref(),
            Ok("mail.example.co.uk")
        );
    }

    #[test]
    fn rejects_anything_that_is_not_a_bare_public_name() {
        for input in [
            "",
            "localhost",
            "example",
            "127.0.0.1",
            "[::1]",
            "::1",
            "example.com:8080",
            "user@example.com",
            "example.com/path",
            "example.com?x=1",
            "exa mple.com",
            "example.com.",
            "a..example.com",
            "-bad-.example.com",
            "printer.local",
            "host.internal",
            "thing.test",
            "1.2.3.4.5",
            "bad_label.example.com",
        ] {
            assert!(Domain::parse(input).is_err(), "{input} must be rejected");
        }
    }

    #[test]
    fn rejects_unknown_suffixes_and_overlong_names() {
        assert_eq!(parse("example.notatld"), Err(DomainError::NotPublic));
        let label = "a".repeat(64);
        assert!(parse(&format!("{label}.example.com")).is_err());
        let long = format!("{}.com", ["abcdefghi"; 30].join("."));
        assert!(Domain::parse(&long).is_err());
    }

    #[test]
    fn finds_the_registrable_domain_with_multi_label_suffixes() {
        let sender = Domain::parse("e.newsletter.example.co.uk").expect("valid");
        assert_eq!(sender.registrable().as_str(), "example.co.uk");
        assert!(!sender.is_registrable());
        let root = Domain::parse("example.co.uk").expect("valid");
        assert!(root.is_registrable());
        let private = Domain::parse("alice.github.io").expect("valid");
        assert_eq!(private.registrable().as_str(), "alice.github.io");
    }

    #[test]
    fn marks_mailbox_provider_domains_including_subdomains() {
        for input in ["gmail.com", "Outlook.com", "mail.yahoo.com", "icloud.com"] {
            assert!(
                Domain::parse(input).expect("valid").is_mailbox_provider(),
                "{input}"
            );
        }
        for input in ["stripe.com", "google.com", "github.com"] {
            assert!(
                !Domain::parse(input).expect("valid").is_mailbox_provider(),
                "{input}"
            );
        }
    }
}
