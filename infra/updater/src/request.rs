use std::fmt;

use crate::{Arch, Channel, Platform, Target, Version, version::parse_plain_version};

const PATH_PREFIX: &str = "/v1/";

/// What an install asks: its channel, platform and installed version.
///
/// The server must not log these values or associate them with a client.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UpdateRequest {
    pub channel: Channel,
    pub platform: Platform,
    pub current: Version,
}

/// The request path does not name a supported update check.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RequestError {
    /// The path is not `/v1/{channel}/{target}/{arch}/{current_version}`.
    Path,
    /// The channel segment is malformed.
    Channel,
    /// The target or architecture is not one Hotkey ships for.
    Platform,
    /// The version segment is not `MAJOR.MINOR.PATCH`.
    Version,
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Path => "path is not a supported update check",
            Self::Channel => "malformed channel",
            Self::Platform => "unsupported target or architecture",
            Self::Version => "malformed version",
        })
    }
}

impl std::error::Error for RequestError {}

impl UpdateRequest {
    /// Parses `/v1/{channel}/{target}/{arch}/{current_version}`. The query string, if
    /// any, must already be removed.
    pub fn from_path(path: &str) -> Result<Self, RequestError> {
        let rest = path.strip_prefix(PATH_PREFIX).ok_or(RequestError::Path)?;
        let mut segments = rest.split('/');
        let (Some(channel), Some(target), Some(arch), Some(current), None) = (
            segments.next(),
            segments.next(),
            segments.next(),
            segments.next(),
            segments.next(),
        ) else {
            return Err(RequestError::Path);
        };
        let target: Target = target.parse().map_err(|_| RequestError::Platform)?;
        let arch: Arch = arch.parse().map_err(|_| RequestError::Platform)?;
        Ok(Self {
            channel: channel.parse().map_err(|_| RequestError::Channel)?,
            platform: Platform { target, arch },
            current: parse_plain_version(current).ok_or(RequestError::Version)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{RequestError, UpdateRequest};
    use crate::{Arch, Platform, Target, Version};

    #[test]
    fn parses_an_update_check() {
        let request = UpdateRequest::from_path("/v1/stable/darwin/aarch64/0.1.0")
            .expect("synthetic path is valid");
        assert_eq!(request.channel.as_str(), "stable");
        assert_eq!(
            request.platform,
            Platform {
                target: Target::Darwin,
                arch: Arch::Aarch64,
            }
        );
        assert_eq!(request.current, Version::new(0, 1, 0));
    }

    #[test]
    fn names_the_part_of_the_path_that_is_wrong() {
        let error = |path| UpdateRequest::from_path(path).expect_err("synthetic path is invalid");
        for path in [
            "",
            "/",
            "/healthz",
            "/v2/stable/darwin/aarch64/0.1.0",
            "/v1/stable/darwin/aarch64",
            "/v1/stable/darwin/aarch64/0.1.0/",
            "/v1/stable/darwin/aarch64/0.1.0/extra",
        ] {
            assert_eq!(error(path), RequestError::Path, "path {path:?}");
        }
        assert_eq!(
            error("/v1/Stable/darwin/aarch64/0.1.0"),
            RequestError::Channel
        );
        assert_eq!(
            error("/v1/stable/windows/x86_64/0.1.0"),
            RequestError::Platform
        );
        assert_eq!(
            error("/v1/stable/darwin/arm64/0.1.0"),
            RequestError::Platform
        );
        for path in [
            "/v1/stable/darwin/aarch64/0.1.invalid",
            "/v1/nightly/darwin/aarch64/0.1.0-nightly.1",
            "/v1/nightly/darwin/aarch64/0.1.0+build",
        ] {
            assert_eq!(error(path), RequestError::Version);
        }
    }
}
