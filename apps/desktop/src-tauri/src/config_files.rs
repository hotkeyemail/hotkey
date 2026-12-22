//! IPC for the files a person edits by hand, `config.toml` and `shortcuts.toml`: taking
//! in an outside edit when the window regains focus, and resetting a file that cannot be
//! used. The stores, their schemas and the file rules live in `hotkey-dotfiles`.
use std::{path::Path, sync::Arc};

use hotkey_dotfiles::{
    config::{ConfigError, ConfigProblem, ConfigStatus},
    shortcuts::ShortcutStore,
};
use hotkey_mail::MailRuntime;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    configuration::{Configuration, Target},
    preference_storage::{self, PreferencesState, PreferencesStore},
    shortcuts::ShortcutsState,
};

/// The health of one config file for the interface: where it is, what keeps it from
/// being used (if anything) and the keys in it that Hotkey ignores.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFileStatus {
    path: String,
    problem: Option<ConfigProblem>,
    ignored_keys: Vec<String>,
}

impl ConfigFileStatus {
    pub fn new(path: &Path, status: ConfigStatus) -> Self {
        Self {
            path: path.display().to_string(),
            problem: status.problem,
            ignored_keys: status.ignored_keys,
        }
    }
}

/// What an outside edit changed. A file that did not change is absent, so the interface
/// replaces only what it was given and says nothing when there is nothing to say.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConfigReload {
    preferences: Option<PreferencesState>,
    shortcuts: Option<ShortcutsState>,
}

/// Takes in any edit made to `config.toml` or `shortcuts.toml` since they were last
/// looked at. Cheap when nothing changed: it compares each file's modified time and size.
#[tauri::command]
#[specta::specta]
pub async fn reload_config(
    preferences: tauri::State<'_, Arc<PreferencesStore>>,
    shortcuts: tauri::State<'_, Arc<ShortcutStore>>,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<ConfigReload, ConfigFileError> {
    reload(preferences.inner(), shortcuts.inner(), mail.engine()).await
}

async fn reload(
    preferences: &Arc<PreferencesStore>,
    shortcuts: &Arc<ShortcutStore>,
    engine: &impl Target,
) -> Result<ConfigReload, ConfigFileError> {
    let preference_store = Arc::clone(preferences);
    let shortcut_store = Arc::clone(shortcuts);
    let reloaded = tauri::async_runtime::spawn_blocking(move || {
        (preference_store.reload(), shortcut_store.reload())
    })
    .await;
    // A failed worker means nothing was taken in; the next focus tries again.
    let (preferences_changed, shortcuts_changed) =
        reloaded.map_err(|_| ConfigFileError::Unavailable)?;
    let configuration = Configuration(preferences);
    let _ = if preferences_changed {
        configuration.apply(engine).await
    } else {
        configuration.apply_model(engine).await
    };
    Ok(ConfigReload {
        preferences: preferences_changed
            .then(|| preference_storage::preferences_state(preferences)),
        shortcuts: shortcuts_changed.then(|| crate::shortcuts::shortcuts_state(shortcuts)),
    })
}

/// The file a reset applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ConfigFileKind {
    Settings,
    Shortcuts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConfigFileError {
    Unavailable,
    /// The file is too large to keep a copy of, so it was left as it is.
    TooLarge,
    WriteFailed,
    /// The file was replaced but the directory could not be synchronized: restart to
    /// reconcile.
    CommitUncertain,
}

impl From<ConfigError> for ConfigFileError {
    fn from(error: ConfigError) -> Self {
        match error {
            ConfigError::Unavailable => Self::Unavailable,
            ConfigError::TooLarge => Self::TooLarge,
            ConfigError::CommitUncertain => Self::CommitUncertain,
            // A reset writes a fixed file, so these two come only from a save.
            ConfigError::WriteFailed | ConfigError::Invalid | ConfigError::FileInvalid => {
                Self::WriteFailed
            }
        }
    }
}

/// Replaces a file with the commented default one after copying it to `<file>.bak`.
/// This is how a person gets out of a file Hotkey cannot use without editing it by hand.
#[tauri::command]
#[specta::specta]
pub async fn reset_config_file(
    file: ConfigFileKind,
    preferences: tauri::State<'_, Arc<PreferencesStore>>,
    shortcuts: tauri::State<'_, Arc<ShortcutStore>>,
    mail: tauri::State<'_, Arc<MailRuntime>>,
) -> Result<(), ConfigFileError> {
    reset(file, preferences.inner(), shortcuts.inner(), mail.engine()).await
}

async fn reset(
    file: ConfigFileKind,
    preferences: &Arc<PreferencesStore>,
    shortcuts: &Arc<ShortcutStore>,
    engine: &impl Target,
) -> Result<(), ConfigFileError> {
    let preference_store = Arc::clone(preferences);
    let shortcut_store = Arc::clone(shortcuts);
    tauri::async_runtime::spawn_blocking(move || match file {
        ConfigFileKind::Settings => preference_store.reset(),
        ConfigFileKind::Shortcuts => shortcut_store.reset(),
    })
    .await
    .map_err(|_| ConfigFileError::CommitUncertain)??;
    if file == ConfigFileKind::Settings {
        Configuration(preferences)
            .apply(engine)
            .await
            .map_err(|_| ConfigFileError::WriteFailed)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_names_the_file_it_describes() {
        let status = ConfigStatus {
            problem: Some(ConfigProblem::Syntax { line: Some(4) }),
            ignored_keys: vec!["extra".into()],
        };
        let described =
            ConfigFileStatus::new(Path::new("/home/a/.config/hotkey/config.toml"), status);
        assert_eq!(described.path, "/home/a/.config/hotkey/config.toml");
        assert_eq!(
            described.problem,
            Some(ConfigProblem::Syntax { line: Some(4) })
        );
        assert_eq!(described.ignored_keys, vec!["extra"]);
    }

    #[test]
    fn every_failure_of_the_crate_has_a_generated_error() {
        assert_eq!(
            ConfigFileError::from(ConfigError::TooLarge),
            ConfigFileError::TooLarge
        );
        assert_eq!(
            ConfigFileError::from(ConfigError::Unavailable),
            ConfigFileError::Unavailable
        );
        assert_eq!(
            ConfigFileError::from(ConfigError::CommitUncertain),
            ConfigFileError::CommitUncertain
        );
    }
}

#[cfg(test)]
mod workflows {
    use super::*;

    use crate::intelligence::{self, AiStatus};
    use hotkey_dotfiles::preferences::{AiBackend, Preferences};
    use hotkey_engine::{Error, Intelligence, SyncSettings};
    use std::sync::atomic::{AtomicU64, Ordering};

    #[derive(Default)]
    struct Runtime {
        interval: AtomicU64,
        models: std::sync::Mutex<Vec<bool>>,
        fail_model: bool,
    }

    impl Target for Runtime {
        async fn update_intervals(&self, settings: SyncSettings) {
            self.interval
                .store(settings.poll_interval.as_secs(), Ordering::Relaxed);
        }

        async fn install(&self, model: Option<Intelligence>) -> Result<(), Error> {
            self.models
                .lock()
                .expect("model history")
                .push(model.is_some());
            if self.fail_model {
                return Err(Error::SourceUnavailable);
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn reload_reports_both_files_even_when_disabling_the_model_fails()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[]).await?;
        std::fs::create_dir_all(&mail.directory)?;
        let preferences = Arc::new(PreferencesStore::open(
            mail.directory.join("config.toml"),
            mail.directory.join("state.json"),
        ));
        let shortcuts = Arc::new(ShortcutStore::open(mail.directory.join("shortcuts.toml")));
        let runtime = Runtime {
            fail_model: true,
            ..Runtime::default()
        };
        std::fs::write(
            preferences.config_path(),
            "version = 1\npollIntervalSeconds = 180\naiEnabled = false\n",
        )?;
        std::fs::write(shortcuts.path(), "[")?;
        let changes = reload(&preferences, &shortcuts, &runtime)
            .await
            .expect("reload file statuses");
        assert!(changes.preferences.is_some());
        assert!(changes.shortcuts.is_some());
        assert_eq!(runtime.interval.load(Ordering::Relaxed), 180);
        assert!(shortcuts.status().problem.is_some());
        assert_eq!(*runtime.models.lock().expect("model history"), [false]);

        std::fs::write(shortcuts.path(), "version = 1\n")?;
        let changes = reload(&preferences, &shortcuts, &runtime)
            .await
            .expect("reload file statuses");
        assert!(changes.preferences.is_none());
        assert!(changes.shortcuts.is_some());
        assert_eq!(preferences.current().poll_interval_seconds, 180);
        assert_eq!(
            *runtime.models.lock().expect("model history"),
            [false, false]
        );
        Ok(())
    }

    #[tokio::test]
    async fn save_and_selective_reset_protect_invalid_settings()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[]).await?;
        let preferences = Arc::new(PreferencesStore::open(
            mail.directory.join("config.toml"),
            mail.directory.join("state.json"),
        ));
        let shortcuts = Arc::new(ShortcutStore::open(mail.directory.join("shortcuts.toml")));
        let runtime = Runtime::default();
        let baseline = preferences.current();
        let mut saved = baseline.clone();
        saved.poll_interval_seconds = 240;
        saved.ai_enabled = false;
        preference_storage::save(saved.clone(), baseline, &preferences, &runtime)
            .await
            .expect("save preferences");
        assert_eq!(runtime.interval.load(Ordering::Relaxed), 240);
        reset(
            ConfigFileKind::Shortcuts,
            &preferences,
            &shortcuts,
            &runtime,
        )
        .await
        .expect("reset shortcuts");
        assert_eq!(preferences.current(), saved);
        assert_eq!(*runtime.models.lock().expect("model history"), [false]);
        assert_eq!(runtime.interval.load(Ordering::Relaxed), 240);

        std::fs::write(preferences.config_path(), "[")?;
        let error = preference_storage::save(saved.clone(), saved, &preferences, &runtime)
            .await
            .expect_err("invalid settings must block saving");
        assert_eq!(error, preference_storage::PreferencesError::FileInvalid);
        assert_eq!(std::fs::read_to_string(preferences.config_path())?, "[");
        reset(ConfigFileKind::Settings, &preferences, &shortcuts, &runtime)
            .await
            .expect("reset settings");
        assert_eq!(runtime.interval.load(Ordering::Relaxed), 60);
        assert_eq!(runtime.models.lock().expect("model history").len(), 2);
        Ok(())
    }

    #[tokio::test]
    async fn startup_restores_only_the_verified_local_model()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[]).await?;
        let path = mail.directory.join("config.toml");
        let state = mail.directory.join("state.json");
        let store = PreferencesStore::open(path.clone(), state.clone());
        let baseline = store.current();
        let saved = Preferences {
            poll_interval_seconds: 300,
            ai_enabled: true,
            ai_backend: AiBackend::OpenAiCompatible,
            ai_endpoint: "http://127.0.0.1:11434".into(),
            ai_model: "local".into(),
            ..baseline.clone()
        };
        store
            .replace(saved, &baseline)
            .expect("save startup preferences");
        let unchecked = Configuration(&store).model();
        assert_eq!(unchecked.status, AiStatus::NotChecked);
        assert!(unchecked.intelligence.is_none());
        store
            .set_ai_verified_model(intelligence::select(&store.current()).fingerprint)
            .expect("record a passing check for the saved model");

        let reopened = Arc::new(PreferencesStore::open(path, state));
        let startup = Configuration(&reopened);
        let runtime = Runtime::default();
        runtime.update_intervals(startup.sync()).await;
        startup.apply_model(&runtime).await?;
        assert_eq!(runtime.interval.load(Ordering::Relaxed), 300);
        assert_eq!(startup.model().status, AiStatus::Ready);
        assert_eq!(*runtime.models.lock().expect("model history"), [true]);

        let baseline = reopened.current();
        let changed = Preferences {
            ai_model: "another".into(),
            ..baseline.clone()
        };
        preference_storage::save(changed, baseline, &reopened, &runtime)
            .await
            .expect("change the selected model");
        assert_eq!(startup.model().status, AiStatus::NotChecked);
        assert_eq!(
            *runtime.models.lock().expect("model history"),
            [true, false]
        );
        Ok(())
    }
}
