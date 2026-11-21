use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::{Channel, Platform, Version};

const MAX_URL_LEN: usize = 2048;
const MAX_SIGNATURE_LEN: usize = 4096;

/// A downloadable build for one platform and the signature the app verifies.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Artifact {
    url: String,
    signature: String,
}

/// The artifact URL or signature cannot be relayed to the updater.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArtifactError {
    /// The URL is not an `https` URL with a host and no whitespace or control characters.
    Url,
    /// The signature is empty, too long or not base64 text.
    Signature,
}

impl fmt::Display for ArtifactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Url => "artifact url must be an https url",
            Self::Signature => "artifact signature must be non-empty base64 text",
        })
    }
}

impl std::error::Error for ArtifactError {}

impl Artifact {
    /// Checks the values only for shape. The signature is passed through to the app,
    /// which alone verifies it.
    pub fn new(url: &str, signature: &str) -> Result<Self, ArtifactError> {
        if url.len() > MAX_URL_LEN || !valid_https_url(url) {
            return Err(ArtifactError::Url);
        }
        use base64::Engine;
        if signature.is_empty()
            || signature.len() > MAX_SIGNATURE_LEN
            || base64::engine::general_purpose::STANDARD
                .decode(signature)
                .is_err()
        {
            return Err(ArtifactError::Signature);
        }
        Ok(Self {
            url: url.to_owned(),
            signature: signature.to_owned(),
        })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn signature(&self) -> &str {
        &self.signature
    }
}

/// One published version in a channel.
///
/// `pub_date` is carried as text; its RFC 3339 format is checked when manifests are decoded.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Release {
    pub channel: Channel,
    pub version: Version,
    pub notes: String,
    pub pub_date: String,
    /// A yanked release is no longer offered to anyone.
    pub yanked: bool,
    /// Minimum installed version eligible for this release.
    pub requires: Option<Version>,
    pub artifacts: HashMap<Platform, Artifact>,
}

/// A release and the artifact that suits the requesting platform.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Offer<'a> {
    pub release: &'a Release,
    pub artifact: &'a Artifact,
}

/// The catalog has no release in the requested channel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnknownChannel;

impl fmt::Display for UnknownChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown channel")
    }
}

impl std::error::Error for UnknownChannel {}

/// The release list cannot form a catalog.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CatalogError {
    /// A channel lists the same version twice.
    DuplicateRelease { channel: Channel, version: Version },
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateRelease { channel, version } => {
                write!(f, "channel {channel} lists version {version} twice")
            }
        }
    }
}

impl std::error::Error for CatalogError {}

/// An immutable, validated set of releases.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Catalog {
    releases: Vec<Release>,
}

impl Catalog {
    pub fn new(releases: Vec<Release>) -> Result<Self, CatalogError> {
        let mut seen = HashSet::new();
        for release in &releases {
            if !seen.insert((&release.channel, release.version.clone())) {
                return Err(CatalogError::DuplicateRelease {
                    channel: release.channel.clone(),
                    version: release.version.clone(),
                });
            }
        }
        Ok(Self { releases })
    }

    /// Returns the newest build in `channel` for `platform` that is higher than `current`.
    ///
    /// Yanked releases and releases without an artifact for the platform are skipped, so
    /// an install that missed a release is offered the newest one. `Ok(None)` means the
    /// install is up to date. A channel counts as known while any release, yanked or
    /// not, belongs to it.
    pub fn offer(
        &self,
        channel: &Channel,
        platform: Platform,
        current: Version,
    ) -> Result<Option<Offer<'_>>, UnknownChannel> {
        let mut channel_is_known = false;
        let mut newest: Option<Offer<'_>> = None;
        for release in self.releases.iter().filter(|r| &r.channel == channel) {
            channel_is_known = true;
            let Some(artifact) = release.artifacts.get(&platform) else {
                continue;
            };
            let is_newer = release.version > current
                && newest.is_none_or(|offer| release.version > offer.release.version);
            if !release.yanked
                && is_newer
                && release
                    .requires
                    .as_ref()
                    .is_none_or(|minimum| &current >= minimum)
            {
                newest = Some(Offer { release, artifact });
            }
        }
        if channel_is_known {
            Ok(newest)
        } else {
            Err(UnknownChannel)
        }
    }
}

/// Reject credentials, fragments and malformed/ambiguous addresses at the boundary.
pub fn valid_https_url(text: &str) -> bool {
    text.strip_prefix("https://")
        .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        && !text.contains('\\')
        && !text
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
        && url::Url::parse(text).is_ok_and(|url| {
            url.scheme() == "https"
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.fragment().is_none()
        })
}

#[cfg(test)]
mod tests {
    use super::{Artifact, ArtifactError, Catalog, CatalogError, Release, UnknownChannel};
    use crate::{Arch, Channel, Platform, Target, Version};
    use std::collections::HashMap;

    const ARM: Platform = Platform {
        target: Target::Darwin,
        arch: Arch::Aarch64,
    };
    const INTEL: Platform = Platform {
        target: Target::Darwin,
        arch: Arch::X86_64,
    };

    fn channel(name: &str) -> Channel {
        name.parse().expect("synthetic channel is valid")
    }

    fn version(major: u64, minor: u64, patch: u64) -> Version {
        Version::new(major, minor, patch)
    }

    fn release(channel_name: &str, version: Version, platforms: &[Platform]) -> Release {
        let artifacts: HashMap<_, _> = platforms
            .iter()
            .map(|platform| {
                let artifact = Artifact::new(
                    &format!("https://downloads.example.test/hotkey-{version}.tar.gz"),
                    "c3ludGhldGljLXNpZ25hdHVyZQ==",
                )
                .expect("synthetic artifact is valid");
                (*platform, artifact)
            })
            .collect();
        Release {
            channel: channel(channel_name),
            version,
            notes: String::new(),
            pub_date: "2026-12-01T00:00:00Z".to_owned(),
            yanked: false,
            requires: None,
            artifacts,
        }
    }

    fn catalog(releases: Vec<Release>) -> Catalog {
        Catalog::new(releases).expect("synthetic catalog is valid")
    }

    fn offered(
        catalog: &Catalog,
        channel_name: &str,
        platform: Platform,
        current: Version,
    ) -> Option<Version> {
        catalog
            .offer(&channel(channel_name), platform, current)
            .expect("synthetic channel is known")
            .map(|offer| offer.release.version.clone())
    }

    #[test]
    fn offers_the_newest_release_to_an_install_that_skipped_one() {
        let catalog = catalog(vec![
            release("stable", version(0, 2, 0), &[ARM]),
            release("stable", version(0, 10, 0), &[ARM]),
            release("stable", version(0, 3, 0), &[ARM]),
        ]);
        assert_eq!(
            offered(&catalog, "stable", ARM, version(0, 1, 0)),
            Some(version(0, 10, 0))
        );
    }

    #[test]
    fn offers_nothing_to_an_install_that_is_current_or_newer() {
        let catalog = catalog(vec![release("stable", version(1, 0, 0), &[ARM])]);
        assert_eq!(offered(&catalog, "stable", ARM, version(1, 0, 0)), None);
        assert_eq!(offered(&catalog, "stable", ARM, version(1, 0, 1)), None);
    }

    #[test]
    fn stops_offering_a_yanked_release_and_falls_back_to_the_previous_one() {
        let mut bad = release("stable", version(0, 3, 0), &[ARM]);
        bad.yanked = true;
        let catalog = catalog(vec![release("stable", version(0, 2, 0), &[ARM]), bad]);
        assert_eq!(
            offered(&catalog, "stable", ARM, version(0, 1, 0)),
            Some(version(0, 2, 0))
        );
        assert_eq!(offered(&catalog, "stable", ARM, version(0, 2, 0)), None);
    }

    #[test]
    fn matches_the_requesting_platform() {
        let catalog = catalog(vec![
            release("stable", version(0, 2, 0), &[ARM, INTEL]),
            release("stable", version(0, 3, 0), &[ARM]),
        ]);
        assert_eq!(
            offered(&catalog, "stable", ARM, version(0, 1, 0)),
            Some(version(0, 3, 0))
        );
        assert_eq!(
            offered(&catalog, "stable", INTEL, version(0, 1, 0)),
            Some(version(0, 2, 0))
        );
    }

    #[test]
    fn keeps_channels_apart() {
        let catalog = catalog(vec![
            release("stable", version(0, 2, 0), &[ARM]),
            release("nightly", version(0, 3, 0), &[ARM]),
        ]);
        assert_eq!(
            offered(&catalog, "stable", ARM, version(0, 1, 0)),
            Some(version(0, 2, 0))
        );
        assert_eq!(
            offered(&catalog, "nightly", ARM, version(0, 1, 0)),
            Some(version(0, 3, 0))
        );
    }

    #[test]
    fn distinguishes_an_unknown_channel_from_an_up_to_date_install() {
        let mut only_yanked = release("nightly", version(0, 1, 0), &[ARM]);
        only_yanked.yanked = true;
        let catalog = catalog(vec![
            release("stable", version(0, 2, 0), &[ARM]),
            only_yanked,
        ]);
        assert_eq!(
            catalog.offer(&channel("unknown"), ARM, version(0, 0, 0)),
            Err(UnknownChannel)
        );
        assert_eq!(offered(&catalog, "nightly", ARM, version(0, 0, 0)), None);
    }

    #[test]
    fn rejects_a_channel_that_lists_a_version_twice() {
        let duplicate = Catalog::new(vec![
            release("stable", version(0, 2, 0), &[ARM]),
            release("nightly", version(0, 2, 0), &[ARM]),
            release("stable", version(0, 2, 0), &[INTEL]),
        ]);
        assert_eq!(
            duplicate,
            Err(CatalogError::DuplicateRelease {
                channel: channel("stable"),
                version: version(0, 2, 0),
            })
        );
    }

    #[test]
    fn routes_through_an_intermediate_and_never_downgrades_nightly() {
        let mut latest = release("stable", version(0, 5, 0), &[ARM]);
        latest.requires = Some(version(0, 2, 0));
        let catalog = catalog(vec![release("stable", version(0, 2, 0), &[ARM]), latest]);
        assert_eq!(
            offered(&catalog, "stable", ARM, version(0, 1, 0)),
            Some(version(0, 2, 0))
        );
        assert_eq!(
            offered(&catalog, "stable", ARM, version(0, 2, 0)),
            Some(version(0, 5, 0))
        );
        assert_eq!(
            offered(
                &catalog,
                "stable",
                ARM,
                "0.5.0-nightly.15"
                    .parse()
                    .expect("synthetic fixture or local test operation succeeds")
            ),
            Some(version(0, 5, 0))
        );
        assert_eq!(
            offered(
                &catalog,
                "stable",
                ARM,
                "0.6.0-nightly.1"
                    .parse()
                    .expect("synthetic fixture or local test operation succeeds")
            ),
            None
        );
        assert!(
            "0.5.0-nightly.9"
                .parse::<Version>()
                .expect("synthetic fixture or local test operation succeeds")
                < "0.5.0-nightly.15"
                    .parse()
                    .expect("synthetic fixture or local test operation succeeds")
        );
    }

    #[test]
    fn artifacts_need_an_https_url_and_base64_signature() {
        let signature = "c3ludGhldGljLXNpZ25hdHVyZQ==";
        assert!(Artifact::new("https://downloads.example.test/a.tar.gz", signature).is_ok());
        for url in [
            "",
            "http://downloads.example.test/a.tar.gz",
            "https://",
            "https:///a.tar.gz",
            "https://?download=1",
            "ftp://downloads.example.test/a.tar.gz",
            "https://downloads.example.test/a b.tar.gz",
            "https://downloads.example.test/a\n.tar.gz",
        ] {
            assert_eq!(
                Artifact::new(url, signature),
                Err(ArtifactError::Url),
                "accepted {url:?}"
            );
        }
        for bad in [
            "",
            "not base64!",
            "line one\nline two",
            "A===",
            "====",
            "AA=A",
        ] {
            assert_eq!(
                Artifact::new("https://downloads.example.test/a.tar.gz", bad),
                Err(ArtifactError::Signature),
                "accepted {bad:?}"
            );
        }
    }
}
