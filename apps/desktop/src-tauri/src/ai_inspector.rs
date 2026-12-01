use std::sync::Arc;

use hotkey_ai::{AiError, BackendFailure, Run};
use hotkey_mail::MailRuntime;
use serde::Serialize;
use specta::Type;

use crate::developer::DeveloperError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum AiRunFailure {
    Unavailable,
    BudgetExceeded,
    EmptyInput,
    Refused,
    Transport,
    Protocol,
    InvalidOutput,
    Rejected,
}

impl From<AiError> for AiRunFailure {
    fn from(error: AiError) -> Self {
        match error {
            AiError::Unavailable(_) | AiError::Backend(BackendFailure::Unavailable(_)) => {
                Self::Unavailable
            }
            AiError::BudgetExceeded => Self::BudgetExceeded,
            AiError::EmptyInput => Self::EmptyInput,
            AiError::Backend(BackendFailure::Refused) => Self::Refused,
            AiError::Backend(BackendFailure::Transport) => Self::Transport,
            AiError::Backend(BackendFailure::Protocol) => Self::Protocol,
            AiError::InvalidOutput => Self::InvalidOutput,
            AiError::Rejected => Self::Rejected,
        }
    }
}

#[derive(Debug, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AiRunOutcome {
    Succeeded { label: String },
    Failed { failure: AiRunFailure },
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AiRun {
    sequence: u32,
    task: String,
    task_version: u32,
    started_at_secs: u32,
    duration_ms: u32,
    input_chars: u32,
    sent_chars: u32,
    truncated: bool,
    outcome: AiRunOutcome,
}

fn saturating(value: impl TryInto<u32>) -> u32 {
    value.try_into().unwrap_or(u32::MAX)
}

impl From<Run> for AiRun {
    fn from(run: Run) -> Self {
        let truncated = run.truncated();
        Self {
            sequence: run.sequence,
            task: run.task.to_owned(),
            task_version: run.task_version,
            started_at_secs: saturating(run.started_at_ms / 1000),
            duration_ms: saturating(run.duration_ms),
            input_chars: saturating(run.input_chars),
            sent_chars: saturating(run.sent_chars),
            truncated,
            outcome: match run.outcome {
                Ok(label) => AiRunOutcome::Succeeded { label },
                Err(error) => AiRunOutcome::Failed {
                    failure: error.into(),
                },
            },
        }
    }
}

#[tauri::command]
#[specta::specta]
pub fn ai_runs(mail: tauri::State<'_, Arc<MailRuntime>>) -> Result<Vec<AiRun>, DeveloperError> {
    if !cfg!(debug_assertions) {
        return Err(DeveloperError::DebugBuildRequired);
    }
    let runs = mail
        .engine()
        .model_runs()
        .map_err(|_| DeveloperError::DebugBuildRequired)?;
    Ok(runs.into_iter().map(AiRun::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(outcome: Result<String, AiError>) -> Run {
        Run {
            sequence: 0,
            task: "mail.intent",
            task_version: 1,
            started_at_ms: 1_700_000_000_000,
            duration_ms: 420,
            input_chars: 5000,
            sent_chars: 3000,
            outcome,
        }
    }

    #[test]
    fn a_success_carries_the_label_and_truncation() {
        let view = AiRun::from(run(Ok("open_link".to_owned())));
        assert!(view.truncated);
        assert_eq!(view.duration_ms, 420);
        assert!(matches!(view.outcome, AiRunOutcome::Succeeded { label } if label == "open_link"));
    }

    #[test]
    fn every_failure_has_a_kind() {
        let kinds: Vec<_> = [
            AiError::BudgetExceeded,
            AiError::EmptyInput,
            AiError::InvalidOutput,
            AiError::Rejected,
            AiError::Backend(BackendFailure::Transport),
        ]
        .into_iter()
        .map(AiRunFailure::from)
        .collect();
        assert_eq!(
            kinds,
            [
                AiRunFailure::BudgetExceeded,
                AiRunFailure::EmptyInput,
                AiRunFailure::InvalidOutput,
                AiRunFailure::Rejected,
                AiRunFailure::Transport,
            ]
        );
    }
}
