//! The only thing a logo lookup tells anyone: the sender's domain, as the Glyphs
//! service expects it. Anything else is not looked up.

/// The domain of `address` in the ASCII form the service accepts, or `None` for an
/// address without a public-looking DNS name. Internationalized domains are not
/// looked up yet: the service takes the punycode form and the desktop has no IDNA
/// conversion.
pub fn lookup_domain(address: &str) -> Option<String> {
    let (_, domain) = address.trim().rsplit_once('@')?;
    let domain = domain.to_ascii_lowercase();
    let valid = domain.len() <= 253
        && domain.contains('.')
        && domain.split('.').all(is_label)
        // An IP literal such as `1.2.3.4` has an all-number last label; no public
        // suffix does.
        && domain
            .rsplit('.')
            .next()
            .is_some_and(|suffix| suffix.bytes().any(|byte| !byte.is_ascii_digit()));
    valid.then_some(domain)
}

fn is_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_domain_of_an_address_is_lowercase_ascii() {
        assert_eq!(
            lookup_domain("News@Mail.Example.COM").as_deref(),
            Some("mail.example.com")
        );
        assert_eq!(
            lookup_domain(" a@xn--bcher-kva.example ").as_deref(),
            Some("xn--bcher-kva.example")
        );
        // Quoted local parts can hold an `@`; the domain is after the last one.
        assert_eq!(
            lookup_domain("\"a@b\"@example.com").as_deref(),
            Some("example.com")
        );
    }

    #[test]
    fn anything_that_is_not_a_public_looking_name_is_not_looked_up() {
        for address in [
            "",
            "no-at-sign",
            "a@",
            "a@localhost",
            "a@1.2.3.4",
            "a@[::1]",
            "a@exa mple.com",
            "a@-bad.example",
            "a@bad-.example",
            "a@a..b.com",
            "a@example.com.",
            "a@bücher.example",
            "a@example.com/path",
            "a@example.com:8080",
        ] {
            assert_eq!(lookup_domain(address), None, "{address:?}");
        }
        let long_label = format!("a@{}.com", "a".repeat(64));
        assert_eq!(lookup_domain(&long_label), None);
        let long_name = format!("a@{}.com", ["abcdefghij"; 26].join("."));
        assert_eq!(lookup_domain(&long_name), None);
    }
}
