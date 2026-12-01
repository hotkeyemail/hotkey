//! Glyphs: a server that turns a sender domain into a safe 128x128 PNG logo.
//!
//! See `docs/services/glyphs.md`. Request domains and client addresses must never
//! be logged or recorded in metrics.

pub mod app;
pub mod bimi;
pub mod build_info;
pub mod cache;
pub mod clock;
pub mod config;
pub mod dmarc;
pub mod dns;
pub mod domain;
pub mod export;
pub mod fetch;
pub mod http;
pub mod limits;
pub mod lookup;
pub mod metrics;
pub mod ops;
mod providers;
pub mod raster;
pub mod serve;
pub mod site;
mod stock;
pub mod svg;
#[doc(hidden)]
pub mod testing;
