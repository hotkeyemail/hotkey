pub use semver::{Error as VersionError, Version};

pub(crate) fn parse_plain_version(text: &str) -> Option<Version> {
    text.parse::<Version>()
        .ok()
        .filter(|version| version.pre.is_empty() && version.build.is_empty())
}
