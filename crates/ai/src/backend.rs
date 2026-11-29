use std::future::Future;
use std::num::NonZeroUsize;
use std::pin::Pin;

use serde_json::Value;

use crate::error::{BackendFailure, UnavailableReason};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Available,
    Unavailable(UnavailableReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub context_tokens: NonZeroUsize,
    pub max_concurrency: NonZeroUsize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenerateRequest {
    pub instructions: String,
    pub input: String,
    pub schema: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawOutput(pub String);

pub trait Backend: Send + Sync + 'static {
    fn availability(&self) -> Availability;

    fn capabilities(&self) -> Capabilities;

    fn generate<'a>(
        &'a self,
        request: &'a GenerateRequest,
    ) -> BoxFuture<'a, Result<RawOutput, BackendFailure>>;
}
