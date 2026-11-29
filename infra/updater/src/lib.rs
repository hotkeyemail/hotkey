//! Validated release catalogs, manifest polling and HTTP update checks.
mod catalog;
mod channel;
mod platform;
mod request;
mod version;

pub use catalog::{Artifact, ArtifactError, Catalog, CatalogError, Offer, Release, UnknownChannel};
pub use channel::{Channel, ChannelError};
pub use platform::{Arch, Platform, PlatformError, Target};
pub use request::{RequestError, UpdateRequest};
pub use version::{Version, VersionError};

pub mod manifest;
pub mod polling;
pub mod server;
