use std::sync::Arc;
use std::time::Duration;

use hotkey_ai::{Ai, Availability, Backend, UnavailableReason};
#[cfg(target_os = "macos")]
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
    /// A local model that has not passed the mail check yet.
    NotChecked,
}

pub struct Selection {
    pub status: AiStatus,
    pub intelligence: Option<Intelligence>,
    pub fingerprint: Option<String>,
    pub needs_check: bool,
}

impl Selection {
    fn unavailable(status: AiStatus) -> Self {
        Self {
            status,
            intelligence: None,
            fingerprint: None,
            needs_check: false,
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

fn service(
    backend: Arc<dyn Backend>,
    budget: Duration,
    fingerprint: String,
    needs_check: bool,
) -> Selection {
    match backend.availability() {
        Availability::Available => Selection {
            status: AiStatus::Ready,
            intelligence: Some(Intelligence::new(
                Ai::new(backend, budget),
                fingerprint.clone(),
            )),
            fingerprint: Some(fingerprint),
            needs_check,
        },
        Availability::Unavailable(reason) => Selection::unavailable(status_of(reason)),
    }
}

/// A structured key, so no endpoint and model pair can be confused with another.
fn openai_fingerprint(endpoint: &str, model: &str) -> String {
    format!(
        "openai/1:{}",
        serde_json::json!([endpoint.trim(), model.trim()])
    )
}

pub fn select(preferences: &Preferences) -> Selection {
    if !preferences.ai_enabled {
        return Selection::unavailable(AiStatus::Off);
    }
    match preferences.ai_backend {
        #[cfg(target_os = "macos")]
        AiBackend::Auto | AiBackend::Apple => {
            let backend = AppleBackend::new();
            backend.prewarm();
            service(
                Arc::new(backend),
                APPLE_BUDGET,
                "apple:system".to_owned(),
                false,
            )
        }
        #[cfg(not(target_os = "macos"))]
        AiBackend::Auto | AiBackend::Apple => Selection::unavailable(AiStatus::NotSupported),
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
                openai_fingerprint(&preferences.ai_endpoint, &preferences.ai_model),
                true,
            )
        }
    }
}

/// The selection with the mail check applied: a local model is used only after the
/// check passed for exactly this address and model.
pub fn gated(preferences: &Preferences, verified: Option<&str>) -> Selection {
    let selection = select(preferences);
    if selection.needs_check && selection.fingerprint.as_deref() != verified {
        return Selection {
            status: AiStatus::NotChecked,
            intelligence: None,
            ..selection
        };
    }
    selection
}

/// Gives the engine the selected model, or turns it off. Turning it off reports a failure
/// to delete cached readings; asking again retries.
pub async fn apply(store: &PreferencesStore, engine: &Engine) -> Result<(), hotkey_engine::Error> {
    apply_verified(store, engine, store.ai_verified_model()).await
}

async fn apply_verified(
    store: &PreferencesStore,
    engine: &Engine,
    verified: Option<String>,
) -> Result<(), hotkey_engine::Error> {
    let selection = gated(&store.current(), verified.as_deref());
    engine.set_intelligence(selection.intelligence).await
}

#[tauri::command]
#[specta::specta]
pub fn ai_status(store: tauri::State<'_, Arc<PreferencesStore>>) -> AiStatus {
    gated(&store.current(), store.ai_verified_model().as_deref()).status
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ModelCheckResult {
    passed: u32,
    total: u32,
    accepted: bool,
}

/// Runs the mail fixtures through the configured local model. A model that passes is
/// remembered and used from then on; one that fails is forgotten.
#[tauri::command]
#[specta::specta]
pub async fn check_ai_model(
    store: tauri::State<'_, Arc<PreferencesStore>>,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<ModelCheckResult, crate::preference_storage::PreferencesError> {
    static ONE_CHECK_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _only_check = ONE_CHECK_AT_A_TIME.lock().await;
    let selection = select(&store.current());
    let (Some(intelligence), true, Some(fingerprint)) = (
        selection.intelligence,
        selection.needs_check,
        selection.fingerprint,
    ) else {
        return Ok(ModelCheckResult {
            passed: 0,
            total: 0,
            accepted: false,
        });
    };
    let check = intelligence.check().await;
    let still_selected = select(&store.current()).fingerprint.as_deref() == Some(&fingerprint);
    let accepted = check.accepted() && still_selected;
    let remembered = accepted.then(|| fingerprint.clone());
    let write = if still_selected {
        let preferences = Arc::clone(store.inner());
        let saved = remembered.clone();
        tauri::async_runtime::spawn_blocking(move || preferences.set_ai_verified_model(saved))
            .await
            .map_err(|_| crate::preference_storage::PreferencesError::CommitUncertain)?
            .map_err(crate::preference_storage::PreferencesError::from)
    } else {
        Ok(())
    };
    let verified = if write.is_ok() {
        remembered.or_else(|| store.ai_verified_model())
    } else {
        None
    };
    apply_verified(&store, mail.engine(), verified)
        .await
        .map_err(|_| crate::preference_storage::PreferencesError::Unavailable)?;
    write?;
    Ok(ModelCheckResult {
        passed: check.passed,
        total: check.total,
        accepted,
    })
}

#[derive(Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadIntentRequest {
    account_id: u32,
    thread_id: u32,
}

#[tauri::command]
#[specta::specta]
pub async fn analyze_thread(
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

    fn local() -> Preferences {
        Preferences {
            ai_backend: AiBackend::OpenAiCompatible,
            ai_endpoint: "http://127.0.0.1:11434".into(),
            ai_model: "deepseek-r1".into(),
            ..Preferences::default()
        }
    }

    #[test]
    fn an_address_and_model_pair_has_exactly_one_fingerprint() {
        assert_ne!(
            openai_fingerprint("http://127.0.0.1:1", "2:m"),
            openai_fingerprint("http://127.0.0.1:1:2", "m")
        );
        assert_eq!(
            openai_fingerprint(" http://127.0.0.1:1 ", " m "),
            openai_fingerprint("http://127.0.0.1:1", "m")
        );
    }

    #[test]
    fn a_local_model_waits_for_the_mail_check() {
        let preferences = local();
        let fingerprint = select(&preferences).fingerprint.expect("ready");
        assert_eq!(gated(&preferences, None).status, AiStatus::NotChecked);
        assert!(gated(&preferences, None).intelligence.is_none());
        assert_eq!(
            gated(&preferences, Some("openai:http://other:1:m")).status,
            AiStatus::NotChecked
        );
        let passed = gated(&preferences, Some(&fingerprint));
        assert_eq!(passed.status, AiStatus::Ready);
        assert!(passed.intelligence.is_some());
    }

    #[test]
    fn the_system_model_needs_no_check() {
        assert!(!gated(&Preferences::default(), None).needs_check);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn apple_selections_are_unsupported() {
        for ai_backend in [AiBackend::Auto, AiBackend::Apple] {
            let preferences = Preferences {
                ai_enabled: true,
                ai_backend,
                ..Preferences::default()
            };
            let selection = select(&preferences);
            assert_eq!(selection.status, AiStatus::NotSupported);
            assert!(selection.intelligence.is_none());
        }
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
