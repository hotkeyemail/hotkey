use std::sync::Arc;
use std::time::Duration;

use hotkey_ai::{Ai, Availability, Backend, UnavailableReason};
use hotkey_ai_apple::{AppleBackend, DEFAULT_BUDGET as APPLE_BUDGET};
use hotkey_ai_openai_compat::{Config, Endpoint, OpenAiCompatBackend};
use hotkey_dotfiles::preferences::{AiBackend, Preferences};
use hotkey_engine::{
    AccountId, Engine, Intelligence, IntentAction, IntentReading, ThreadId, ThreadIntent,
};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::commands::CommandError;
use crate::preference_storage::PreferencesStore;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum AiStatus {
    Off,
    Ready,
    NotSupported,
    NotEnabled,
    NotReady,
    Unreachable,
    EndpointInvalid,
}

pub struct Selection {
    pub status: AiStatus,
    pub intelligence: Option<Intelligence>,
}

impl Selection {
    fn unavailable(status: AiStatus) -> Self {
        Self {
            status,
            intelligence: None,
        }
    }
}

fn status_of(reason: UnavailableReason) -> AiStatus {
    match reason {
        UnavailableReason::NotSupported => AiStatus::NotSupported,
        UnavailableReason::NotEnabled => AiStatus::NotEnabled,
        UnavailableReason::NotReady => AiStatus::NotReady,
        UnavailableReason::Unreachable => AiStatus::Unreachable,
    }
}

fn service(backend: Arc<dyn Backend>, budget: Duration, fingerprint: String) -> Selection {
    match backend.availability() {
        Availability::Available => Selection {
            status: AiStatus::Ready,
            intelligence: Some(Intelligence::new(Ai::new(backend, budget), fingerprint)),
        },
        Availability::Unavailable(reason) => Selection::unavailable(status_of(reason)),
    }
}

pub fn select(preferences: &Preferences) -> Selection {
    if !preferences.ai_enabled {
        return Selection::unavailable(AiStatus::Off);
    }
    match preferences.ai_backend {
        AiBackend::Auto | AiBackend::Apple => {
            let backend = AppleBackend::new();
            backend.prewarm();
            service(Arc::new(backend), APPLE_BUDGET, "apple:system".to_owned())
        }
        AiBackend::OpenAiCompatible => {
            let Ok(endpoint) = Endpoint::parse(&preferences.ai_endpoint) else {
                return Selection::unavailable(AiStatus::EndpointInvalid);
            };
            if preferences.ai_model.trim().is_empty() {
                return Selection::unavailable(AiStatus::EndpointInvalid);
            }
            let budget = Duration::from_secs(u64::from(preferences.ai_budget_seconds));
            let config = Config::new(endpoint, preferences.ai_model.trim(), budget);
            service(
                Arc::new(OpenAiCompatBackend::new(config)),
                budget,
                format!(
                    "openai:{}:{}",
                    preferences.ai_endpoint.trim(),
                    preferences.ai_model.trim()
                ),
            )
        }
    }
}

pub async fn apply(store: &PreferencesStore, engine: &Engine) {
    let selection = select(&store.current());
    let _ = engine.set_intelligence(selection.intelligence).await;
}

#[tauri::command]
#[specta::specta]
pub fn ai_status(store: tauri::State<'_, Arc<PreferencesStore>>) -> AiStatus {
    select(&store.current()).status
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadIntentRequest {
    account_id: u32,
    thread_id: u32,
}

#[tauri::command]
#[specta::specta]
pub fn analyze_thread(
    request: ThreadIntentRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    mail.engine()
        .analyze_thread(AccountId(request.account_id), ThreadId(request.thread_id))?;
    Ok(())
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum IntentCategory {
    RemindToReply,
    Forward,
    OpenLink,
    CopyCode,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct IntentSummary {
    kind: IntentCategory,
    value: Option<String>,
    evidence: String,
}

impl From<ThreadIntent> for IntentSummary {
    fn from(intent: ThreadIntent) -> Self {
        let (kind, value) = match intent.action {
            IntentAction::RemindToReply => (IntentCategory::RemindToReply, None),
            IntentAction::Forward => (IntentCategory::Forward, None),
            IntentAction::OpenLink(url) => (IntentCategory::OpenLink, Some(url)),
            IntentAction::CopyCode(code) => (IntentCategory::CopyCode, Some(code)),
        };
        Self {
            kind,
            value,
            evidence: intent.evidence,
        }
    }
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct IntentResult {
    pending: bool,
    intent: Option<IntentSummary>,
}

impl From<IntentReading> for IntentResult {
    fn from(reading: IntentReading) -> Self {
        let pending = reading == IntentReading::Pending;
        Self {
            pending,
            intent: reading.intent().map(IntentSummary::from),
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn thread_intent(
    request: ThreadIntentRequest,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<IntentResult, CommandError> {
    let reading = mail
        .engine()
        .thread_intent(AccountId(request.account_id), ThreadId(request.thread_id))
        .await?;
    Ok(reading.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(edit: impl FnOnce(&mut Preferences)) -> AiStatus {
        let mut preferences = Preferences::default();
        edit(&mut preferences);
        select(&preferences).status
    }

    #[test]
    fn turning_the_setting_off_selects_nothing() {
        assert_eq!(with(|p| p.ai_enabled = false), AiStatus::Off);
    }

    #[test]
    fn a_local_endpoint_with_a_model_is_ready() {
        assert_eq!(
            with(|p| {
                p.ai_backend = AiBackend::OpenAiCompatible;
                p.ai_endpoint = "http://127.0.0.1:11434".into();
                p.ai_model = "deepseek-r1".into();
            }),
            AiStatus::Ready
        );
    }

    #[test]
    fn an_endpoint_that_is_not_loopback_or_has_no_model_is_refused() {
        for (endpoint, model) in [
            ("http://example.com", "m"),
            ("https://127.0.0.1", "m"),
            ("", "m"),
            ("http://localhost:1234", ""),
        ] {
            assert_eq!(
                with(|p| {
                    p.ai_backend = AiBackend::OpenAiCompatible;
                    p.ai_endpoint = endpoint.into();
                    p.ai_model = model.into();
                }),
                AiStatus::EndpointInvalid,
                "{endpoint:?} {model:?}"
            );
        }
    }
}
