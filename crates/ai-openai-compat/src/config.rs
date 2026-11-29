use std::fmt;
use std::num::NonZeroUsize;
use std::time::Duration;

use crate::endpoint::Endpoint;

const DEFAULT_CONTEXT_TOKENS: usize = 4096;

#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl ApiKey {
    pub fn new(key: &str) -> Option<Self> {
        let key = key.trim();
        let valid = !key.is_empty() && key.chars().all(|c| c.is_ascii_graphic());
        valid.then(|| Self(key.to_owned()))
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ApiKey(redacted)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constraint {
    JsonSchema,
    Prompt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub(crate) endpoint: Endpoint,
    pub(crate) model: String,
    pub(crate) api_key: Option<ApiKey>,
    pub(crate) budget: Duration,
    pub(crate) context_tokens: NonZeroUsize,
    pub(crate) constraint: Constraint,
}

impl Config {
    pub fn new(endpoint: Endpoint, model: impl Into<String>, budget: Duration) -> Self {
        Self {
            endpoint,
            model: model.into(),
            api_key: None,
            budget,
            context_tokens: NonZeroUsize::MIN.saturating_add(DEFAULT_CONTEXT_TOKENS - 1),
            constraint: Constraint::JsonSchema,
        }
    }

    #[must_use]
    pub fn with_api_key(mut self, key: ApiKey) -> Self {
        self.api_key = Some(key);
        self
    }

    #[must_use]
    pub fn with_context_tokens(mut self, tokens: NonZeroUsize) -> Self {
        self.context_tokens = tokens;
        self
    }

    #[must_use]
    pub fn with_constraint(mut self, constraint: Constraint) -> Self {
        self.constraint = constraint;
        self
    }
}
