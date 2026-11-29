//! BIMI record parsing. Only the `default` selector and the `l=` location are used.

use url::Url;

/// What a domain's BIMI `TXT` records say.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Bimi {
    /// No usable record.
    None,
    /// An empty `l=`: the domain declines to publish a BIMI logo.
    Declined,
    /// The HTTPS location of the SVG logo.
    Logo(Url),
}

fn is_bimi_record(record: &str) -> bool {
    record
        .split(';')
        .next()
        .and_then(|first| first.split_once('='))
        .is_some_and(|(key, value)| {
            key.trim().eq_ignore_ascii_case("v") && value.trim().eq_ignore_ascii_case("BIMI1")
        })
}

/// Reads the records at `default._bimi.<domain>`.
///
/// Several `BIMI1` records at one name are ambiguous and count as none. The
/// certificate location (`a=`) is ignored: v1 does not verify certificates.
#[must_use]
pub fn parse(records: &[String]) -> Bimi {
    let mut valid = records.iter().filter(|record| is_bimi_record(record));
    let (Some(record), None) = (valid.next(), valid.next()) else {
        return Bimi::None;
    };
    let location = record
        .split(';')
        .filter_map(|part| part.split_once('='))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case("l"))
        .map(|(_, value)| value.trim());
    match location {
        Some("") => Bimi::Declined,
        Some(value) => match Url::parse(value) {
            Ok(url) if url.scheme() == "https" => Bimi::Logo(url),
            _ => Bimi::None,
        },
        None => Bimi::None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Bimi, parse};

    fn records(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn reads_the_https_logo_location_and_ignores_the_certificate() {
        let parsed = parse(&records(&[
            "v=BIMI1; l=https://cdn.example.test/logo.svg; a=https://cdn.example.test/vmc.pem",
        ]));
        match parsed {
            Bimi::Logo(url) => assert_eq!(url.as_str(), "https://cdn.example.test/logo.svg"),
            other => panic!("expected a logo, got {other:?}"),
        }
    }

    #[test]
    fn an_empty_location_declines() {
        assert_eq!(parse(&records(&["v=BIMI1; l=;"])), Bimi::Declined);
    }

    #[test]
    fn rejects_insecure_malformed_missing_and_ambiguous_records() {
        assert_eq!(
            parse(&records(&["v=BIMI1; l=http://cdn.example.test/logo.svg"])),
            Bimi::None
        );
        assert_eq!(parse(&records(&["v=BIMI1; l=not a url"])), Bimi::None);
        assert_eq!(
            parse(&records(&["v=BIMI1; a=https://x.test/v.pem"])),
            Bimi::None
        );
        assert_eq!(
            parse(&records(&["l=https://x.test/logo.svg; v=BIMI1"])),
            Bimi::None
        );
        assert_eq!(parse(&records(&["v=spf1 -all"])), Bimi::None);
        assert_eq!(
            parse(&records(&[
                "v=BIMI1; l=https://a.test/a.svg",
                "v=BIMI1; l=https://b.test/b.svg"
            ])),
            Bimi::None
        );
        assert_eq!(parse(&[]), Bimi::None);
    }
}
