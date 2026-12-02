mod backend;
mod conformance;
mod error;
mod journal;
mod sanitize;
mod service;
mod task;
mod truncate;

#[cfg(any(test, feature = "testing"))]
pub mod fake;
#[cfg(any(test, feature = "testing"))]
pub mod schema;

pub use backend::{Availability, Backend, BoxFuture, Capabilities, GenerateRequest, RawOutput};
pub use conformance::{Case, CaseReport, Outcome, Report, run_conformance};
pub use error::{AiError, BackendFailure, UnavailableReason};
pub use journal::{Run, RunDetail};
pub use service::Ai;
pub use task::Task;

#[cfg(test)]
mod tests;
