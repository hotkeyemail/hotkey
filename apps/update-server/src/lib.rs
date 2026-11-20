//! Release catalog and offer rules for the Hotkey update server.
//!
//! This crate decides which signed build an install should be offered. It does no
//! I/O, holds no signing key and never touches request metadata beyond the values
//! it is given; transport, manifest decoding and logging belong to the layers that
//! call it. See `docs/update-server-design.md`.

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
