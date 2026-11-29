use std::fmt;

use super::is_valid_address;

const MAX_HEADER_BYTES: usize = 8 * 1024;
const MAX_ENTRIES: usize = 8;
const MAX_URL_BYTES: usize = 2048;
const MAX_SUBJECT_BYTES: usize = 200;
const ONE_CLICK: &str = "List-Unsubscribe=One-Click";

/// How a message offers to end a subscription, chosen from its `List-Unsubscribe` headers
/// (RFC 2369, RFC 8058). Message content: `Debug` names the method only.
#[derive(Clone, PartialEq, Eq)]
pub enum Unsubscribe {
    /// An `https` address that accepts the one-click `POST` of RFC 8058.
    OneClick { url: String },
    /// An address to send a message to, with the subject the sender asked for.
    Mailto {
        address: String,
        subject: Option<String>,
    },
    /// An `https` page to open in a browser.
    Link { url: String },
}

impl fmt::Debug for Unsubscribe {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let method = match self {
            Self::OneClick { .. } => "OneClick",
            Self::Mailto { .. } => "Mailto",
            Self::Link { .. } => "Link",
        };
        formatter
            .debug_struct("Unsubscribe")
            .field("method", &method)
            .finish_non_exhaustive()
    }
}

pub(super) fn from_headers(list: &[u8], post: Option<&[u8]>) -> Option<Unsubscribe> {
    let text = String::from_utf8_lossy(list);
    let text = &text[..text.floor_char_boundary(MAX_HEADER_BYTES)];
    let one_click = post
        .map(String::from_utf8_lossy)
        .is_some_and(|value| value.trim().eq_ignore_ascii_case(ONE_CLICK));
    let mut https = None;
    let mut mailto = None;
    for entry in entries(text) {
        if let Some(url) = https_url(&entry) {
            https.get_or_insert(url);
        } else if let Some(target) = mailto_target(&entry) {
            mailto.get_or_insert(target);
        }
    }
    match (https, mailto) {
        (Some(url), _) if one_click => Some(Unsubscribe::OneClick { url }),
        (_, Some((address, subject))) => Some(Unsubscribe::Mailto { address, subject }),
        (Some(url), None) => Some(Unsubscribe::Link { url }),
        (None, None) => None,
    }
}

fn entries(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split('<')
        .skip(1)
        .filter_map(|part| part.split_once('>'))
        .take(MAX_ENTRIES)
        .map(|(entry, _)| entry.split_whitespace().collect())
}

fn has_prefix(entry: &str, prefix: &str) -> bool {
    entry
        .get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

fn https_url(entry: &str) -> Option<String> {
    const SCHEME: &str = "https://";
    if !has_prefix(entry, SCHEME) || entry.len() > MAX_URL_BYTES {
        return None;
    }
    let rest = &entry[SCHEME.len()..];
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    (is_valid_authority(authority) && !entry.chars().any(char::is_control))
        .then(|| entry.to_owned())
}

fn is_valid_authority(authority: &str) -> bool {
    let (host, port) = match authority.strip_prefix('[') {
        Some(bracketed) => match bracketed.split_once(']') {
            Some((address, rest)) if address.parse::<std::net::Ipv6Addr>().is_ok() => {
                (&authority[..address.len() + 2], rest)
            }
            _ => return false,
        },
        None => authority.split_at(authority.find(':').unwrap_or(authority.len())),
    };
    let port_ok = match port.strip_prefix(':') {
        Some(digits) => digits.len() <= 5 && digits.bytes().all(|b| b.is_ascii_digit()),
        None => port.is_empty(),
    };
    port_ok && (host.starts_with('[') || is_dns_name(host))
}

fn is_dns_name(host: &str) -> bool {
    host.strip_suffix('.')
        .unwrap_or(host)
        .split('.')
        .all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

fn mailto_target(entry: &str) -> Option<(String, Option<String>)> {
    const SCHEME: &str = "mailto:";
    if !has_prefix(entry, SCHEME) || entry.len() > MAX_URL_BYTES {
        return None;
    }
    let rest = &entry[SCHEME.len()..];
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    let address = percent_decode(address)?;
    if !is_valid_address(&address) {
        return None;
    }
    let subject = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| key.eq_ignore_ascii_case("subject"))
        .and_then(|(_, value)| percent_decode(value))
        .filter(|subject| {
            subject.len() <= MAX_SUBJECT_BYTES && !subject.chars().any(char::is_control)
        });
    Some((address, subject))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let pair = text.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(pair, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

#[cfg(test)]
mod tests {
    use super::{Unsubscribe, from_headers};

    const POST: &[u8] = b"List-Unsubscribe=One-Click";

    fn one_click(url: &str) -> Option<Unsubscribe> {
        Some(Unsubscribe::OneClick { url: url.into() })
    }

    #[test]
    fn an_https_address_with_the_post_header_is_one_click() {
        assert_eq!(
            from_headers(b"<https://lists.example.test/u/abc?x=1>", Some(POST)),
            one_click("https://lists.example.test/u/abc?x=1")
        );
        assert_eq!(
            from_headers(
                b"<mailto:off@example.test>, <https://l.example.test/u>",
                Some(b" list-unsubscribe=one-click ")
            ),
            one_click("https://l.example.test/u")
        );
    }

    #[test]
    fn without_the_post_header_an_https_address_is_only_a_link() {
        assert_eq!(
            from_headers(b"<https://l.example.test/u>", None),
            Some(Unsubscribe::Link {
                url: "https://l.example.test/u".into()
            })
        );
        assert_eq!(
            from_headers(b"<https://l.example.test/u>", Some(b"something-else")),
            Some(Unsubscribe::Link {
                url: "https://l.example.test/u".into()
            })
        );
    }

    #[test]
    fn a_mailto_address_wins_over_a_plain_link_and_keeps_its_subject() {
        assert_eq!(
            from_headers(
                b"<https://l.example.test/u>,\r\n <mailto:off@example.test?subject=Unsubscribe%20me&body=x>",
                None
            ),
            Some(Unsubscribe::Mailto {
                address: "off@example.test".into(),
                subject: Some("Unsubscribe me".into())
            })
        );
        assert_eq!(
            from_headers(b"<mailto:off@example.test>", None),
            Some(Unsubscribe::Mailto {
                address: "off@example.test".into(),
                subject: None
            })
        );
    }

    #[test]
    fn other_schemes_and_unusable_addresses_offer_nothing() {
        for header in [
            &b"<http://l.example.test/u>"[..],
            b"<ftp://l.example.test/u>",
            b"<javascript:alert(1)>",
            b"<https://user@l.example.test/u>",
            b"<https:///u>",
            b"<https://-bad/u>",
            b"<https://[broken/u>",
            b"<https://[::1/u>",
            b"<https://[nothex]/u>",
            b"<https://l.example.test:99999999/u>",
            b"<https://l.example.test:80a/u>",
            b"<https://bad_host.example.test/u>",
            b"<https://l..example.test/u>",
            b"<mailto:not an address>",
            b"<mailto:%zz@example.test>",
            b"https://l.example.test/u",
            b"",
        ] {
            assert_eq!(from_headers(header, Some(POST)), None, "{header:?}");
        }
    }

    #[test]
    fn a_malformed_https_address_does_not_displace_a_valid_alternative() {
        assert_eq!(
            from_headers(b"<https://[broken/u>, <https://lists.example.test/u>", None),
            Some(Unsubscribe::Link {
                url: "https://lists.example.test/u".into()
            })
        );
        assert_eq!(
            from_headers(b"<https://[2001:db8::1]:443/u>", None),
            Some(Unsubscribe::Link {
                url: "https://[2001:db8::1]:443/u".into()
            })
        );
    }

    #[test]
    fn an_empty_port_and_a_trailing_dot_are_valid() {
        for url in [
            "https://lists.example.test:/u",
            "https://lists.example.test./u",
            "https://lists.example.test.:443/u",
        ] {
            assert_eq!(
                from_headers(format!("<{url}>").as_bytes(), None),
                Some(Unsubscribe::Link { url: url.into() }),
                "{url}"
            );
        }
        assert_eq!(from_headers(b"<https://./u>", None), None);
        assert_eq!(from_headers(b"<https://..example.test/u>", None), None);
    }

    #[test]
    fn an_oversized_mailto_address_does_not_displace_a_valid_alternative() {
        let long = format!(
            "<mailto:{}@example.test>, <https://l.example.test/u>",
            "off".repeat(1000)
        );
        assert_eq!(
            from_headers(long.as_bytes(), None),
            Some(Unsubscribe::Link {
                url: "https://l.example.test/u".into()
            })
        );
    }

    #[test]
    fn the_header_is_bounded_and_a_long_address_is_refused() {
        let long = format!("<https://l.example.test/{}>", "a".repeat(3000));
        assert_eq!(from_headers(long.as_bytes(), Some(POST)), None);
        let many = "<http://x>".repeat(10_000);
        assert_eq!(from_headers(many.as_bytes(), Some(POST)), None);
    }

    #[test]
    fn debug_never_shows_the_address() {
        let shown = format!("{:?}", one_click("https://secret.example.test/u"));
        assert!(!shown.contains("secret"));
    }
}
