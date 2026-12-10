use std::sync::Arc;

use hotkey_ai::{AiError, BackendFailure, Run, RunDetail};
use hotkey_mail::MailRuntime;
use serde::Serialize;
use specta::Type;
use tauri::Manager;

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
pub struct AiRunDetail {
    instructions: String,
    schema: String,
    input: String,
    response: Option<String>,
}

impl From<RunDetail> for AiRunDetail {
    fn from(detail: RunDetail) -> Self {
        Self {
            instructions: detail.instructions,
            schema: detail.schema,
            input: detail.input,
            response: detail.response,
        }
    }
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
    detail: Option<AiRunDetail>,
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
            detail: run.detail.map(AiRunDetail::from),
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

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AiRunExport<'a> {
    exported_at_secs: u64,
    runs: &'a [AiRun],
}

fn export_file_name(exported_at_secs: u64) -> String {
    format!("hotkey-ai-runs-{exported_at_secs}.json")
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AiRunsExport {
    file_name: String,
    runs: u32,
}

#[tauri::command]
#[specta::specta]
pub async fn export_ai_runs(
    app: tauri::AppHandle,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<AiRunsExport, DeveloperError> {
    if !cfg!(debug_assertions) {
        return Err(DeveloperError::DebugBuildRequired);
    }
    let runs: Vec<AiRun> = mail
        .engine()
        .model_runs()
        .map_err(|_| DeveloperError::ExportFailed)?
        .into_iter()
        .map(AiRun::from)
        .collect();
    let exported_at_secs = unix_seconds();
    let directory = app
        .path()
        .download_dir()
        .map_err(|_| DeveloperError::ExportFailed)?;
    let file_name = export_file_name(exported_at_secs);
    let path = directory.join(&file_name);
    let count = saturating(runs.len());
    tauri::async_runtime::spawn_blocking(move || {
        let json = serde_json::to_vec_pretty(&AiRunExport {
            exported_at_secs,
            runs: &runs,
        })
        .map_err(|_| DeveloperError::ExportFailed)?;
        std::fs::write(path, json).map_err(|_| DeveloperError::ExportFailed)
    })
    .await
    .map_err(|_| DeveloperError::ExportFailed)??;
    Ok(AiRunsExport {
        file_name,
        runs: count,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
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
            detail: None,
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
    fn an_export_carries_the_prompt_and_response() {
        let mut source = run(Ok("open_link".to_owned()));
        source.detail = Some(RunDetail {
            instructions: "Name the intent.".to_owned(),
            schema: "{}".to_owned(),
            input: "Please sign in".to_owned(),
            response: Some("{\"intent\":\"open_link\"}".to_owned()),
        });
        let runs = [AiRun::from(source)];
        let json = serde_json::to_value(AiRunExport {
            exported_at_secs: 7,
            runs: &runs,
        })
        .unwrap();
        assert_eq!(json["runs"][0]["detail"]["input"], "Please sign in");
        assert_eq!(
            json["runs"][0]["detail"]["response"],
            "{\"intent\":\"open_link\"}"
        );
        assert_eq!(json["runs"][0]["outcome"]["kind"], "succeeded");
        assert_eq!(export_file_name(7), "hotkey-ai-runs-7.json");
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
