//! Links clicked in mail open in the system browser. The address comes from message
//! content, so only web addresses are handed over: other schemes could launch apps.

/// Longer addresses are not links a person clicks; they only carry payloads.
const MAX_LINK_BYTES: usize = 8 * 1024;

/// A web address the browser can be asked to open: `http` or `https`, with a host, and
/// nothing a launcher could read as another argument or a second address.
pub(super) fn is_web_link(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    url.len() <= MAX_LINK_BYTES
        && (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        && rest
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphanumeric() || first == '[')
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[cfg(test)]
mod tests {
    use super::is_web_link;

    #[test]
    fn accepts_web_addresses() {
        for url in [
            "https://example.test/",
            "http://example.test/path?q=1#top",
            "HTTPS://example.test",
            "https://[::1]:8080/",
        ] {
            assert!(is_web_link(url), "{url}");
        }
    }

    #[test]
    fn rejects_other_schemes_and_malformed_addresses() {
        for url in [
            "file:///Applications/Calculator.app",
            "javascript:alert(1)",
            "mailto:a@example.test",
            "x-apple.systempreferences:com.apple.Notifications-Settings.extension",
            "https://",
            "https:///path",
            "https://-a",
            "https://example.test/a b",
            "https://example.test/\na",
            "ftp://example.test",
            "example.test",
            "",
        ] {
            assert!(!is_web_link(url), "{url}");
        }
        assert!(!is_web_link(&format!(
            "https://example.test/{}",
            "a".repeat(8 * 1024)
        )));
    }
}
