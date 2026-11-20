//! DMARC policy parsing: does a domain enforce `quarantine` or `reject`?

/// What the published records say about enforcement for one lookup name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dmarc {
    /// No valid DMARC record at the name.
    Absent,
    /// A valid record that does not enforce (`none`, or a `pct` below 100).
    Monitoring,
    /// A valid record enforcing `quarantine` or `reject` for the whole domain.
    Enforcing,
}

fn tags(record: &str) -> impl Iterator<Item = (String, &str)> {
    record.split(';').filter_map(|part| {
        let (key, value) = part.split_once('=')?;
        Some((key.trim().to_ascii_lowercase(), value.trim()))
    })
}

fn is_dmarc_record(record: &str) -> bool {
    record
        .split(';')
        .next()
        .and_then(|first| first.split_once('='))
        .is_some_and(|(key, value)| {
            key.trim().eq_ignore_ascii_case("v") && value.trim().eq_ignore_ascii_case("DMARC1")
        })
}

fn enforcing(value: &str) -> bool {
    value.eq_ignore_ascii_case("quarantine") || value.eq_ignore_ascii_case("reject")
}

/// Reads the policy that applies to the queried name.
///
/// `subdomain` is true when the records were found at a parent (organizational)
/// domain for a deeper name, so the record's `sp` tag overrides `p`. More than
/// one DMARC record at a name is invalid and counts as absent.
#[must_use]
pub fn policy(records: &[String], subdomain: bool) -> Dmarc {
    let mut valid = records.iter().filter(|record| is_dmarc_record(record));
    let (Some(record), None) = (valid.next(), valid.next()) else {
        return Dmarc::Absent;
    };
    let mut p = None;
    let mut sp = None;
    let mut pct = 100_u32;
    for (key, value) in tags(record) {
        match key.as_str() {
            "p" => p = Some(value),
            "sp" => sp = Some(value),
            "pct" => pct = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    let applicable = if subdomain { sp.or(p) } else { p };
    if applicable.is_some_and(enforcing) && pct == 100 {
        Dmarc::Enforcing
    } else {
        Dmarc::Monitoring
    }
}

#[cfg(test)]
mod tests {
    use super::{Dmarc, policy};

    fn records(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn enforcing_policies_count() {
        assert_eq!(
            policy(&records(&["v=DMARC1; p=reject"]), false),
            Dmarc::Enforcing
        );
        assert_eq!(
            policy(&records(&["v=DMARC1;p=quarantine;pct=100"]), false),
            Dmarc::Enforcing
        );
        assert_eq!(
            policy(
                &records(&[" V=dmarc1 ; P=Reject ; rua=mailto:x@example.test"]),
                false
            ),
            Dmarc::Enforcing
        );
    }

    #[test]
    fn monitoring_and_partial_policies_do_not() {
        assert_eq!(
            policy(&records(&["v=DMARC1; p=none"]), false),
            Dmarc::Monitoring
        );
        assert_eq!(
            policy(&records(&["v=DMARC1; p=reject; pct=50"]), false),
            Dmarc::Monitoring
        );
        assert_eq!(
            policy(&records(&["v=DMARC1; p=reject; pct=abc"]), false),
            Dmarc::Monitoring
        );
    }

    #[test]
    fn subdomain_policy_overrides_for_deeper_names() {
        let record = records(&["v=DMARC1; p=reject; sp=none"]);
        assert_eq!(policy(&record, false), Dmarc::Enforcing);
        assert_eq!(policy(&record, true), Dmarc::Monitoring);
        let inherits = records(&["v=DMARC1; p=quarantine"]);
        assert_eq!(policy(&inherits, true), Dmarc::Enforcing);
    }

    #[test]
    fn missing_malformed_or_duplicate_records_are_absent() {
        assert_eq!(policy(&[], false), Dmarc::Absent);
        assert_eq!(
            policy(&records(&["v=spf1 -all", "hello"]), false),
            Dmarc::Absent
        );
        assert_eq!(
            policy(&records(&["p=reject; v=DMARC1"]), false),
            Dmarc::Absent
        );
        assert_eq!(
            policy(
                &records(&["v=DMARC1; p=reject", "v=DMARC1; p=reject"]),
                false
            ),
            Dmarc::Absent
        );
    }
}
