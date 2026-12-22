use hotkey_dotfiles::preferences::{Preferences, PreferencesStore};
use hotkey_engine::{Engine, Error, Intelligence, SyncSettings};
use std::sync::Arc;

use crate::intelligence::{self, ModelCheckResult};
use crate::preference_storage::PreferencesError;

/// The engine's synchronization settings with these preferences applied. Settings the
/// person cannot change keep the engine's values.
fn sync_settings(preferences: &Preferences) -> SyncSettings {
    SyncSettings {
        poll_interval: preferences.poll_interval(),
        uncertain_recheck_interval: preferences.uncertain_recheck_interval(),
        draft_push_delay: preferences.draft_push_delay(),
        ..SyncSettings::default()
    }
}

/// Reads current preferences and verification state at application time.
pub(crate) struct Configuration<'a>(pub &'a PreferencesStore);

impl Configuration<'_> {
    /// Returns the intervals for startup or running workers.
    pub fn sync(&self) -> SyncSettings {
        sync_settings(&self.0.current())
    }

    /// Returns the model allowed by the saved verification state.
    pub fn model(&self) -> intelligence::Selection {
        self.model_without(None)
    }

    fn model_without(&self, denied: Option<&str>) -> intelligence::Selection {
        let verified = self.0.ai_verified_model();
        intelligence::gated(
            &self.0.current(),
            verified.as_deref().filter(|key| Some(*key) != denied),
        )
    }

    /// Installs the selected model or clears it, propagating cache cleanup failures.
    pub async fn apply_model(&self, engine: &impl Target) -> Result<(), Error> {
        self.install_without(engine, None).await
    }

    pub(crate) async fn install_without(
        &self,
        engine: &impl Target,
        denied: Option<&str>,
    ) -> Result<(), Error> {
        static INSTALLS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _install = INSTALLS.lock().await;
        engine
            .install(self.model_without(denied).intelligence)
            .await
    }

    pub(crate) async fn check_model<F: Future<Output = hotkey_engine::ModelCheck>>(
        store: &Arc<PreferencesStore>,
        engine: &impl Target,
        check: impl FnOnce(Intelligence) -> F,
    ) -> Result<ModelCheckResult, PreferencesError> {
        static CHECKS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _check = CHECKS.lock().await;
        let selection = intelligence::select(&store.current());
        let (Some(model), true, Some(key)) = (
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
        let result = check(model).await;
        let preferences = Arc::clone(store);
        let written = key.clone();
        let write = tauri::async_runtime::spawn_blocking(move || {
            preferences
                .set_ai_verified_model_if(result.accepted().then(|| written.clone()), |current| {
                    intelligence::local_key(current).as_ref() == Some(&written)
                })
        })
        .await
        .map_err(|_| PreferencesError::CommitUncertain)
        .and_then(|saved| saved.map_err(PreferencesError::from));
        let current = match write {
            Ok(current) => current,
            Err(error) => {
                Configuration(store)
                    .install_without(engine, Some(&key))
                    .await
                    .map_err(|_| PreferencesError::Unavailable)?;
                return Err(error);
            }
        };
        Configuration(store)
            .apply_model(engine)
            .await
            .map_err(|_| PreferencesError::Unavailable)?;
        Ok(ModelCheckResult {
            passed: result.passed,
            total: result.total,
            accepted: current && result.accepted(),
        })
    }

    /// Updates running workers before applying the model.
    pub async fn apply(&self, engine: &impl Target) -> Result<(), Error> {
        engine.update_intervals(self.sync()).await;
        self.apply_model(engine).await
    }
}

/// Receives the settings that can change while mail is running.
pub(crate) trait Target {
    /// Updates the intervals used by sync workers.
    async fn update_intervals(&self, settings: SyncSettings);
    /// Sets model availability and reports failures clearing cached readings.
    async fn install(&self, model: Option<Intelligence>) -> Result<(), Error>;
}

impl Target for Engine {
    async fn update_intervals(&self, settings: SyncSettings) {
        let _ = self.update_sync_settings(settings).await;
    }

    async fn install(&self, model: Option<Intelligence>) -> Result<(), Error> {
        self.set_intelligence(model).await
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hotkey_dotfiles::preferences::{
        DEFAULT_DRAFT_PUSH_DELAY_SECONDS, DEFAULT_POLL_INTERVAL_SECONDS,
        DEFAULT_UNCERTAIN_RECHECK_SECONDS, DEFAULT_UNDO_WINDOW_SECONDS, MAX_UNDO_WINDOW_SECONDS,
    };
    use hotkey_engine::{DEFAULT_UNDO_WINDOW, MAX_UNDO_WINDOW};

    use super::*;

    #[test]
    fn the_defaults_and_the_cap_match_the_engines() {
        let engine = SyncSettings::default();
        let seconds = |duration: Duration| u32::try_from(duration.as_secs()).expect("small");
        assert_eq!(DEFAULT_UNDO_WINDOW_SECONDS, seconds(DEFAULT_UNDO_WINDOW));
        assert_eq!(MAX_UNDO_WINDOW_SECONDS, seconds(MAX_UNDO_WINDOW));
        assert_eq!(DEFAULT_POLL_INTERVAL_SECONDS, seconds(engine.poll_interval));
        assert_eq!(
            DEFAULT_UNCERTAIN_RECHECK_SECONDS,
            seconds(engine.uncertain_recheck_interval)
        );
        assert_eq!(
            DEFAULT_DRAFT_PUSH_DELAY_SECONDS,
            seconds(engine.draft_push_delay)
        );
        assert_eq!(Preferences::default().undo_window(), DEFAULT_UNDO_WINDOW);
        assert_eq!(sync_settings(&Preferences::default()), engine);
    }

    #[test]
    fn preferences_are_applied_to_the_engines_sync_settings() {
        let preferences = Preferences {
            poll_interval_seconds: 300,
            uncertain_recheck_seconds: 120,
            draft_push_delay_seconds: 20,
            ..Preferences::default()
        };
        let settings = sync_settings(&preferences);
        assert_eq!(settings.poll_interval, Duration::from_secs(300));
        assert_eq!(
            settings.uncertain_recheck_interval,
            Duration::from_secs(120)
        );
        assert_eq!(settings.draft_push_delay, Duration::from_secs(20));
        // Settings the person cannot change keep the engine's values.
        assert_eq!(settings.page_size, SyncSettings::default().page_size);
    }
}
