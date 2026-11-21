//! Bounded manifest decoding. No partially validated release reaches serving state.
use crate::{Artifact, Catalog, Channel, Platform, Release, Version};
use serde::Deserialize;
use std::{collections::HashMap, fmt};

pub const DEFAULT_MAX_BYTES: usize = 1024 * 1024;
pub const DEFAULT_MAX_RELEASES: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestError {
    TooLarge,
    Json,
    TooManyReleases,
    Release,
    Catalog,
}
impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "manifest exceeds byte limit",
            Self::Json => "invalid manifest json",
            Self::TooManyReleases => "manifest exceeds release limit",
            Self::Release => "invalid release metadata",
            Self::Catalog => "invalid release catalog",
        })
    }
}
impl std::error::Error for ManifestError {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    releases: Vec<WireRelease>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRelease {
    channel: String,
    version: String,
    requires: Option<String>,
    notes: String,
    pub_date: String,
    #[serde(default)]
    yanked: bool,
    artifacts: HashMap<String, WireArtifact>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireArtifact {
    url: String,
    signature: String,
}

pub fn decode(
    bytes: &[u8],
    max_bytes: usize,
    max_releases: usize,
) -> Result<Catalog, ManifestError> {
    if bytes.len() > max_bytes {
        return Err(ManifestError::TooLarge);
    }
    let manifest: Manifest = serde_json::from_slice(bytes).map_err(|_| ManifestError::Json)?;
    if manifest.releases.len() > max_releases {
        return Err(ManifestError::TooManyReleases);
    }
    let releases = manifest
        .releases
        .into_iter()
        .map(|wire| {
            let invalid = || ManifestError::Release;
            let channel: Channel = wire.channel.parse().map_err(|_| invalid())?;
            if !matches!(channel.as_str(), "stable" | "nightly") || !valid_date(&wire.pub_date) {
                return Err(invalid());
            }
            let version: Version = wire.version.parse().map_err(|_| invalid())?;
            // Build metadata has no precedence; rejecting it avoids ambiguous identities.
            if !version.build.is_empty()
                || (channel.as_str() == "stable" && !version.pre.is_empty())
            {
                return Err(invalid());
            }
            if channel.as_str() == "nightly" {
                let Some(build) = version.pre.as_str().strip_prefix("nightly.") else {
                    return Err(invalid());
                };
                if build.is_empty() || !build.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(invalid());
                }
            }
            let requires: Option<Version> = wire
                .requires
                .map(|text| text.parse())
                .transpose()
                .map_err(|_| invalid())?;
            if requires
                .as_ref()
                .is_some_and(|v| !v.build.is_empty() || v >= &version)
            {
                return Err(invalid());
            }
            let artifacts = wire
                .artifacts
                .into_iter()
                .map(|(name, artifact)| {
                    let (target, arch) = name.split_once('-').ok_or_else(invalid)?;
                    let platform = Platform {
                        target: target.parse().map_err(|_| invalid())?,
                        arch: arch.parse().map_err(|_| invalid())?,
                    };
                    Ok((
                        platform,
                        Artifact::new(&artifact.url, &artifact.signature).map_err(|_| invalid())?,
                    ))
                })
                .collect::<Result<HashMap<_, _>, ManifestError>>()?;
            if artifacts.is_empty() {
                return Err(invalid());
            }
            Ok(Release {
                channel,
                version,
                requires,
                notes: wire.notes,
                pub_date: wire.pub_date,
                yanked: wire.yanked,
                artifacts,
            })
        })
        .collect::<Result<Vec<_>, ManifestError>>()?;
    Catalog::new(releases).map_err(|_| ManifestError::Catalog)
}

// CI emits the canonical UTC subset of RFC 3339: YYYY-MM-DDTHH:MM:SSZ.
fn valid_date(text: &str) -> bool {
    let b = text.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return false;
    }
    if !(0..20)
        .filter(|i| ![4, 7, 10, 13, 16, 19].contains(i))
        .all(|i| b[i].is_ascii_digit())
    {
        return false;
    }
    let number = |range: std::ops::Range<usize>| {
        b[range]
            .iter()
            .fold(0u32, |n, digit| n * 10 + u32::from(digit - b'0'))
    };
    let (year, month, day) = (number(0..4), number(5..7), number(8..10));
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => 0,
    };
    year > 0
        && day > 0
        && day <= days
        && number(11..13) < 24
        && number(14..16) < 60
        && number(17..19) < 60
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn fixture() -> serde_json::Value {
        serde_json::json!({"releases":[{"channel":"stable","version":"0.2.0","notes":"Synthetic","pub_date":"2026-11-21T00:00:00Z","artifacts":{"darwin-aarch64":{"url":"https://example.test/a.tar.gz","signature":"dGVzdA=="}}}]})
    }
    #[test]
    fn rejects_invalid_catalogs_and_limits() {
        let valid = fixture();
        let bytes =
            serde_json::to_vec(&valid).expect("synthetic fixture or local test operation succeeds");
        assert!(decode(&bytes, DEFAULT_MAX_BYTES, 1000).is_ok());
        assert_eq!(decode(&bytes, 1, 1000), Err(ManifestError::TooLarge));
        assert_eq!(
            decode(&bytes, DEFAULT_MAX_BYTES, 0),
            Err(ManifestError::TooManyReleases)
        );
        for (field, bad) in [
            ("version", "0.2.0+build"),
            ("requires", "0.3.0"),
            ("channel", "beta"),
            ("pub_date", "2026-02-30T00:00:00Z"),
        ] {
            let mut value = valid.clone();
            value["releases"][0][field] = bad.into();
            assert!(
                decode(
                    &serde_json::to_vec(&value)
                        .expect("synthetic fixture or local test operation succeeds"),
                    DEFAULT_MAX_BYTES,
                    1000
                )
                .is_err()
            );
        }
        let mut duplicate = valid.clone();
        duplicate["releases"]
            .as_array_mut()
            .expect("synthetic fixture or local test operation succeeds")
            .push(valid["releases"][0].clone());
        assert_eq!(
            decode(
                &serde_json::to_vec(&duplicate)
                    .expect("synthetic fixture or local test operation succeeds"),
                DEFAULT_MAX_BYTES,
                1000
            ),
            Err(ManifestError::Catalog)
        );
    }
    #[test]
    fn validates_dates_including_leap_years() {
        for good in ["2024-02-29T23:59:59Z", "2026-11-21T00:00:00Z"] {
            assert!(valid_date(good));
        }
        for bad in [
            "2025-02-29T00:00:00Z",
            "2026-00-01T00:00:00Z",
            "2026-01-01T24:00:00Z",
            "éééééééééé",
        ] {
            assert!(!valid_date(bad));
        }
    }
}
