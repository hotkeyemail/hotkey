//! The release and source commit this server was built from.

use serde::Serialize;

/// The identity of a build.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct BuildInfo {
    /// The workspace release version.
    pub version: &'static str,
    /// The full source commit hash, or `unknown`.
    pub commit: &'static str,
}

/// This build.
pub const BUILD: BuildInfo = BuildInfo {
    version: env!("CARGO_PKG_VERSION"),
    commit: env!("GLYPHS_BUILD_COMMIT"),
};
