//! Consumer mailbox, ISP and forwarding-relay domains that never get a logo.
//!
//! A message from `someone@gmail.com` must not show Google's logo as though
//! Google sent it, and every sender behind a relay such as Apple's private relay shares
//! the relay's domain, so its logo would stand in for all of them. Keep the list sorted:
//! lookups are binary searches.

const PROVIDERS: &[&str] = &[
    "126.com",
    "163.com",
    "33mail.com",
    "addy.io",
    "aleeas.com",
    "anonaddy.com",
    "anonaddy.me",
    "aol.com",
    "att.net",
    "bellsouth.net",
    "btinternet.com",
    "charter.net",
    "comcast.net",
    "cox.net",
    "duck.com",
    "fastmail.com",
    "fastmail.fm",
    "free.fr",
    "gmail.com",
    "gmx.com",
    "gmx.de",
    "gmx.net",
    "googlemail.com",
    "hotmail.com",
    "icloud.com",
    "laposte.net",
    "libero.it",
    "live.com",
    "mac.com",
    "mail.com",
    "mail.ru",
    "me.com",
    "mozmail.com",
    "msn.com",
    "naver.com",
    "orange.fr",
    "outlook.com",
    "pm.me",
    "privaterelay.appleid.com",
    "proton.me",
    "protonmail.com",
    "qq.com",
    "rocketmail.com",
    "sbcglobal.net",
    "simplelogin.co",
    "simplelogin.com",
    "sky.com",
    "slmail.me",
    "t-online.de",
    "tuta.com",
    "tuta.io",
    "tutanota.com",
    "tutanota.de",
    "verizon.net",
    "virginmedia.com",
    "web.de",
    "yahoo.com",
    "yandex.com",
    "yandex.ru",
    "ymail.com",
    "zoho.com",
];

/// True when `domain` (lowercase ASCII) is a listed provider.
pub(crate) fn contains(domain: &str) -> bool {
    PROVIDERS.binary_search(&domain).is_ok()
}

#[cfg(test)]
mod tests {
    use super::{PROVIDERS, contains};

    #[test]
    fn list_is_sorted_and_free_of_duplicates() {
        assert!(PROVIDERS.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn matches_exactly() {
        assert!(contains("gmail.com"));
        assert!(!contains("notgmail.com"));
        assert!(!contains("gmail.com.evil.test"));
    }

    #[test]
    fn relay_domains_are_listed_without_listing_their_owner() {
        assert!(contains("privaterelay.appleid.com"));
        assert!(contains("mozmail.com"));
        assert!(contains("addy.io"));
        assert!(contains("aleeas.com"));
        assert!(contains("slmail.me"));
        assert!(!contains("appleid.com"));
    }
}
