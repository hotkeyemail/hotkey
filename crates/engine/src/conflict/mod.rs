//! Conflict rules (docs/email-engine-design.md, "Conflict rules"): how the person's
//! queued changes, the provider's own changes and vanished messages combine.
//!
//! Everything here is a pure function over plain data. Storage loads the facts,
//! asks a rule what to do and applies the answer, so each rule is tested with a
//! table and no I/O.
//!
//! - `merge`: flag and membership deltas, replayed over the confirmed state.
//! - `vanished`: a message's copy disappeared, or the provider deleted it.
//! - `ordering`: which queued operations push next, strictly in order per target.
mod merge;
mod ordering;
mod vanished;

pub(crate) use merge::{batch_deltas, compensation, project_pending};
pub(crate) use ordering::{Candidate, select_batch};
pub(crate) use vanished::{CopyDisposition, apply_error_outcome, last_copy_vanished};
pub use vanished::{SourceLookup, resolve_moved_source};
