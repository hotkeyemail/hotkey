use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const MAX_URL_BYTES: usize = 2048;

pub(crate) fn link_near(text: &str, phrase: &str) -> Option<String> {
    let links = links(text);
    if let [only] = links.as_slice() {
        return Some(only.url.clone());
    }
    let anchor = text.find(phrase)?;
    let line_start = text[..anchor].rfind('\n').map_or(0, |at| at + 1);
    let line_end = text[anchor..]
        .find('\n')
        .map_or(text.len(), |at| anchor + at);
    links
        .iter()
        .find(|link| link.at >= line_start && link.at < line_end)
        .or_else(|| links.iter().find(|link| link.at >= anchor))
        .map(|link| link.url.clone())
}

pub(crate) struct Link {
    pub(crate) at: usize,
    pub(crate) url: String,
}

pub(crate) fn links(text: &str) -> Vec<Link> {
    let mut found = Vec::new();
    let mut offset = 0;
    while let Some(start) = text[offset..].find("https://") {
        let at = offset + start;
        let tail = &text[at..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '`'))
            .unwrap_or(tail.len());
        offset = at + end.max(1);
        let url = tail[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}']);
        if is_public_https(url) {
            found.push(Link {
                at,
                url: url.to_owned(),
            });
        }
    }
    found
}

pub(crate) fn is_public_https(url: &str) -> bool {
    if url.len() > MAX_URL_BYTES || !url.is_ascii() {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let Some((host, port)) = split_port(authority) else {
        return false;
    };
    if port.is_some_and(|port| port != "443") {
        return false;
    }
    public_host(host)
}

fn split_port(authority: &str) -> Option<(&str, Option<&str>)> {
    if let Some(inner) = authority.strip_prefix('[') {
        let (host, after) = inner.split_once(']')?;
        return match after {
            "" => Some((host, None)),
            _ => after.strip_prefix(':').map(|port| (host, Some(port))),
        };
    }
    match authority.split_once(':') {
        Some((host, port)) => Some((host, Some(port))),
        None => Some((authority, None)),
    }
}

fn public_host(host: &str) -> bool {
    if let Ok(address) = host.parse::<IpAddr>() {
        return match address {
            IpAddr::V4(address) => public_v4(address),
            IpAddr::V6(address) => public_v6(address),
        };
    }
    let lowered = host.to_ascii_lowercase();
    let labels_valid = lowered.split('.').all(|label| {
        !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    });
    labels_valid
        && lowered.contains('.')
        && lowered != "localhost"
        && !lowered.ends_with(".localhost")
        && !lowered.ends_with(".local")
        && !lowered.ends_with(".internal")
        && !lowered.ends_with(".lan")
        && !ends_in_a_number(&lowered)
}

fn ends_in_a_number(host: &str) -> bool {
    let last = host.trim_end_matches('.').rsplit('.').next().unwrap_or("");
    let hexadecimal = last.strip_prefix("0x");
    !last.is_empty()
        && (last.chars().all(|c| c.is_ascii_digit())
            || hexadecimal.is_some_and(|digits| digits.chars().all(|c| c.is_ascii_hexdigit())))
}

fn public_v4(address: Ipv4Addr) -> bool {
    let [a, b, ..] = address.octets();
    !(address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_broadcast()
        || address.is_documentation()
        || address.is_unspecified()
        || address.is_multicast()
        || a == 0
        || a >= 240
        || (a == 100 && (64..128).contains(&b)))
}

fn public_v6(address: Ipv6Addr) -> bool {
    if let Some(mapped) = address.to_ipv4_mapped() {
        return public_v4(mapped);
    }
    let first = address.segments()[0];
    !(address.is_loopback()
        || address.is_unspecified()
        || address.is_multicast()
        || first & 0xfe00 == 0xfc00
        || first & 0xffc0 == 0xfe80
        || first == 0x2001 && address.segments()[1] == 0x0db8)
}

#[cfg(test)]
mod tests {
    use super::link_near;

    #[test]
    fn picks_the_only_public_link() {
        let text = "Sign in: https://accounts.example.com/login?t=1.";
        assert_eq!(
            link_near(text, "Sign in").as_deref(),
            Some("https://accounts.example.com/login?t=1")
        );
    }

    #[test]
    fn prefers_the_link_on_the_phrase_line() {
        let text =
            "Docs https://docs.example.com/a\nConfirm your email: https://example.com/confirm";
        assert_eq!(
            link_near(text, "Confirm your email").as_deref(),
            Some("https://example.com/confirm")
        );
    }

    #[test]
    fn falls_back_to_the_next_link_after_the_phrase() {
        let text = "Click the button below to confirm\nhttps://example.com/confirm\nhttps://example.com/help";
        assert_eq!(
            link_near(text, "Click the button below to confirm").as_deref(),
            Some("https://example.com/confirm")
        );
    }

    #[test]
    fn refuses_unsafe_targets() {
        for url in [
            "http://example.com/a",
            "https://localhost/a",
            "https://127.0.0.1/a",
            "https://10.0.0.5/a",
            "https://192.168.1.1/a",
            "https://169.254.169.254/latest",
            "https://100.64.0.1/a",
            "https://[::1]/a",
            "https://[fd00::1]/a",
            "https://[::ffff:127.0.0.1]/a",
            "https://user:pw@example.com/a",
            "https://example.com:8443/a",
            "https://intranet/a",
            "https://printer.local/a",
            "https://2130706433/a",
            "https://0x7f.0.0.1/a",
            "https://0x7f000001/a",
            "https://127.1/a",
            "https://example.0x1/a",
        ] {
            assert_eq!(link_near(&format!("go {url}"), "go"), None, "{url}");
        }
    }

    #[test]
    fn no_link_means_none() {
        assert_eq!(link_near("Lunch at noon", "Lunch"), None);
    }
}
