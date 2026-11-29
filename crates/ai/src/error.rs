use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnavailableReason {
    NotSupported,
    NotEnabled,
    NotReady,
    Unreachable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendFailure {
    Unavailable(UnavailableReason),
    Refused,
    Transport,
    Protocol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiError {
    Unavailable(UnavailableReason),
    BudgetExceeded,
    EmptyInput,
    Backend(BackendFailure),
    InvalidOutput,
    Rejected,
}

impl fmt::Display for UnavailableReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotSupported => "this device does not support the model",
            Self::NotEnabled => "the model is turned off by the system",
            Self::NotReady => "the model is not ready yet",
            Self::Unreachable => "the model endpoint cannot be reached",
        })
    }
}

impl fmt::Display for BackendFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(reason) => reason.fmt(formatter),
            Self::Refused => formatter.write_str("the model refused the request"),
            Self::Transport => formatter.write_str("the model request failed"),
            Self::Protocol => formatter.write_str("the model answered in an unexpected format"),
        }
    }
}

impl fmt::Display for AiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(reason) => reason.fmt(formatter),
            Self::BudgetExceeded => formatter.write_str("the model took longer than its budget"),
            Self::EmptyInput => formatter.write_str("there was no text to analyze"),
            Self::Backend(failure) => failure.fmt(formatter),
            Self::InvalidOutput => formatter.write_str("the model output did not match the schema"),
            Self::Rejected => formatter.write_str("the model output failed verification"),
        }
    }
}

impl std::error::Error for UnavailableReason {}
impl std::error::Error for BackendFailure {}
impl std::error::Error for AiError {}

impl From<BackendFailure> for AiError {
    fn from(failure: BackendFailure) -> Self {
        match failure {
            BackendFailure::Unavailable(reason) => Self::Unavailable(reason),
            other => Self::Backend(other),
        }
    }
}
