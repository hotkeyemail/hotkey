use std::fmt;
use std::str::FromStr;

/// A `MAJOR.MINOR.PATCH` version with numeric parts.
///
/// Pre-release and build suffixes are rejected: a beta is a release in its own
/// channel, so offering never depends on semver pre-release ordering.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
}

/// The text is not a plain `MAJOR.MINOR.PATCH` version.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VersionError;

impl fmt::Display for VersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("version must be numeric MAJOR.MINOR.PATCH")
    }
}

impl std::error::Error for VersionError {}

impl Version {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }
}

impl FromStr for Version {
    type Err = VersionError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut parts = text.split('.');
        let mut next = || -> Result<u64, VersionError> {
            let part = parts.next().ok_or(VersionError)?;
            let is_plain_number = !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && (part == "0" || !part.starts_with('0'));
            if !is_plain_number {
                return Err(VersionError);
            }
            part.parse().map_err(|_| VersionError)
        };
        let version = Self::new(next()?, next()?, next()?);
        if parts.next().is_some() {
            return Err(VersionError);
        }
        Ok(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::Version;

    #[test]
    fn parses_and_displays_plain_versions() {
        let version: Version = "1.20.3".parse().expect("synthetic version is valid");
        assert_eq!(version, Version::new(1, 20, 3));
        assert_eq!(version.to_string(), "1.20.3");
    }

    #[test]
    fn orders_numerically_rather_than_as_text() {
        let older: Version = "0.9.0".parse().expect("synthetic version is valid");
        let newer: Version = "0.10.0".parse().expect("synthetic version is valid");
        assert!(older < newer);
        assert!(Version::new(1, 0, 0) > Version::new(0, 99, 99));
    }

    #[test]
    fn rejects_anything_but_three_plain_numbers() {
        for text in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1..3",
            "1.2.",
            "01.2.3",
            "1.2.x",
            "+1.2.3",
            "-1.2.3",
            "1.2.3-beta.1",
            "1.2.3+build",
            " 1.2.3",
            "99999999999999999999.0.0",
        ] {
            assert!(text.parse::<Version>().is_err(), "accepted {text:?}");
        }
    }
}
