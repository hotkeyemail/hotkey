//! Glyphs: a server that turns a sender domain into a safe 128x128 PNG logo.
//!
//! See `docs/glyphs-design.md`. Request domains and client addresses must never
//! be logged or recorded in metrics.

pub mod bimi;
pub mod dmarc;
pub mod dns;
pub mod domain;
pub mod fetch;
mod providers;
pub mod raster;
pub mod site;
pub mod svg;
