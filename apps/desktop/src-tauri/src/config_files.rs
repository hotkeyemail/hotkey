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

    use crate::intelligence::AiStatus;
    use hotkey_dotfiles::preferences::{AiBackend, Preferences};
    use hotkey_engine::{Error, Intelligence, SyncSettings};
    use std::sync::atomic::{AtomicU64, Ordering};

    #[derive(Default)]
    struct Runtime {
        interval: AtomicU64,
        models: std::sync::Mutex<Vec<bool>>,
        fail_model: bool,
        hold: std::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
        held: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    }

    impl Target for Runtime {
        async fn update_intervals(&self, settings: SyncSettings) {
            self.interval
                .store(settings.poll_interval.as_secs(), Ordering::Relaxed);
        }

        async fn install(&self, model: Option<Intelligence>) -> Result<(), Error> {
            let hold = self.hold.lock().expect("held install").take();
            if let Some(release) = hold {
                if let Some(held) = self.held.lock().expect("held signal").take() {
                    held.send(()).expect("report the held install");
                }
                release.await.expect("release the held install");
            }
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

    async fn passing(_: Intelligence) -> hotkey_engine::ModelCheck {
        hotkey_engine::ModelCheck {
            passed: 9,
            total: 10,
            safe: true,
        }
    }

    fn local_store(path: &std::path::Path, state: &std::path::Path) -> Arc<PreferencesStore> {
        let store = Arc::new(PreferencesStore::open(path.into(), state.into()));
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
        store
    }

    #[tokio::test]
    async fn checks_serialize_and_a_rejection_revokes_the_previous_pass()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[]).await?;
        let path = mail.directory.join("config.toml");
        let state = mail.directory.join("state.json");
        let store = local_store(&path, &state);
        let runtime = Runtime::default();
        let entered = std::cell::Cell::new(false);
        let mut second = std::pin::pin!(Configuration::check_model(&store, &runtime, |_| async {
            entered.set(true);
            hotkey_engine::ModelCheck {
                passed: 8,
                total: 10,
                safe: false,
            }
        }));
        let first = Configuration::check_model(&store, &runtime, |model| async {
            let mut context = std::task::Context::from_waker(std::task::Waker::noop());
            assert!(second.as_mut().poll(&mut context).is_pending());
            assert!(!entered.get());
            passing(model).await
        })
        .await
        .expect("first check");
        assert!(first.accepted);
        let rejected = second.await.expect("second check");
        assert_eq!(
            (rejected.passed, rejected.total, rejected.accepted),
            (8, 10, false)
        );
        assert_eq!(
            *runtime.models.lock().expect("model history"),
            [true, false]
        );
        let reopened = PreferencesStore::open(path, state);
        assert_eq!(
            Configuration(&reopened).model().status,
            AiStatus::NotChecked
        );
        Ok(())
    }

    #[tokio::test]
    async fn stale_checks_preserve_the_new_selections_availability()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[]).await?;
        let path = mail.directory.join("config.toml");
        let state = mail.directory.join("state.json");
        let store = local_store(&path, &state);
        let runtime = Runtime::default();
        Configuration::check_model(&store, &runtime, passing)
            .await
            .expect("verify original");
        let original = store.current();
        let other_model = Preferences {
            ai_model: "another".into(),
            ..original.clone()
        };
        let other_endpoint = Preferences {
            ai_endpoint: "http://localhost:9000".into(),
            ..other_model.clone()
        };
        for (next, status) in [
            (other_model.clone(), AiStatus::NotChecked),
            (other_endpoint, AiStatus::NotChecked),
            (original.clone(), AiStatus::Ready),
        ] {
            let stale = Configuration::check_model(&store, &runtime, |model| async {
                preference_storage::save(next, store.current(), &store, &runtime)
                    .await
                    .expect("switch selection");
                passing(model).await
            })
            .await
            .expect("stale check");
            assert_eq!((stale.passed, stale.total, stale.accepted), (9, 10, false));
            let reopened = PreferencesStore::open(path.clone(), state.clone());
            assert_eq!(Configuration(&reopened).model().status, status);
            assert_eq!(
                runtime.models.lock().expect("model history").last(),
                Some(&(status == AiStatus::Ready))
            );
        }
        preference_storage::save(other_model, store.current(), &store, &runtime)
            .await
            .expect("select an unverified model");
        let stale = Configuration::check_model(&store, &runtime, |_| async {
            preference_storage::save(original, store.current(), &store, &runtime)
                .await
                .expect("switch back to the verified model");
            hotkey_engine::ModelCheck {
                passed: 8,
                total: 10,
                safe: false,
            }
        })
        .await
        .expect("stale failing check");
        assert_eq!((stale.passed, stale.total, stale.accepted), (8, 10, false));
        let reopened = PreferencesStore::open(path, state);
        assert_eq!(Configuration(&reopened).model().status, AiStatus::Ready);
        assert_eq!(
            runtime.models.lock().expect("model history").last(),
            Some(&true)
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_superseded_apply_cannot_overwrite_the_newer_selection()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[]).await?;
        let store = local_store(
            &mail.directory.join("config.toml"),
            &mail.directory.join("state.json"),
        );
        Configuration::check_model(&store, &Runtime::default(), passing)
            .await
            .expect("verify");
        let (release, hold) = tokio::sync::oneshot::channel();
        let (held, installing) = tokio::sync::oneshot::channel();
        let (switched, switching) = tokio::sync::oneshot::channel();
        let runtime = Runtime {
            hold: std::sync::Mutex::new(Some(hold)),
            held: std::sync::Mutex::new(Some(held)),
            ..Runtime::default()
        };
        let configuration = Configuration(&store);
        let (superseded, latest, released) = tokio::join!(
            biased;
            configuration.apply_model(&runtime),
            async {
                installing.await.expect("the first install is held");
                let baseline = store.current();
                let changed = Preferences {
                    ai_model: "another".into(),
                    ..baseline.clone()
                };
                store
                    .replace(changed, &baseline)
                    .expect("switch selection");
                switched.send(()).expect("report the switch");
                configuration.apply(&runtime).await
            },
            async {
                switching.await.expect("the selection switched");
                release.send(())
            },
        );
        superseded?;
        latest?;
        released.expect("release the held install");
        assert_eq!(
            *runtime.models.lock().expect("model history"),
            [true, false]
        );
        Ok(())
    }

    #[tokio::test]
    async fn invalid_selections_never_reach_the_checker() -> Result<(), Box<dyn std::error::Error>>
    {
        let mail = crate::test_mail::engine_with_mail(&[]).await?;
        let store = local_store(
            &mail.directory.join("config.toml"),
            &mail.directory.join("state.json"),
        );
        let runtime = Runtime::default();
        for (endpoint, model) in [
            ("http://example.com", "local"),
            ("http://localhost:9000", ""),
        ] {
            let baseline = store.current();
            let invalid = Preferences {
                ai_endpoint: endpoint.into(),
                ai_model: model.into(),
                ..baseline.clone()
            };
            preference_storage::save(invalid, baseline, &store, &runtime)
                .await
                .expect("save selection");
            let result = Configuration::check_model(&store, &runtime, |_| async {
                panic!("invalid selection")
            })
            .await
            .expect("skip check");
            assert_eq!(
                (result.passed, result.total, result.accepted),
                (0, 0, false)
            );
            assert_eq!(
                Configuration(&store).model().status,
                AiStatus::EndpointInvalid
            );
        }
        assert_eq!(
            *runtime.models.lock().expect("model history"),
            [false, false]
        );
        Ok(())
    }

    #[tokio::test]
    async fn failed_verification_write_keeps_the_model_disabled()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[]).await?;
        let path = mail.directory.join("config.toml");
        let state = mail.directory.join("state.json");
        let store = local_store(&path, &state);
        std::fs::create_dir(&state)?;
        let runtime = Runtime::default();
        let error = Configuration::check_model(&store, &runtime, passing)
            .await
            .expect_err("state path is a directory");
        assert_eq!(error, preference_storage::PreferencesError::Unavailable);
        assert_eq!(*runtime.models.lock().expect("model history"), [false]);
        assert_eq!(Configuration(&store).model().status, AiStatus::NotChecked);

        std::fs::remove_dir(&state)?;
        Configuration::check_model(&store, &runtime, passing)
            .await
            .expect("verify");
        std::fs::remove_file(&state)?;
        std::fs::create_dir(&state)?;
        let error = Configuration::check_model(&store, &runtime, |_| async {
            hotkey_engine::ModelCheck {
                passed: 8,
                total: 10,
                safe: false,
            }
        })
        .await
        .expect_err("revocation cannot be written");
        assert_eq!(error, preference_storage::PreferencesError::Unavailable);
        assert_eq!(
            *runtime.models.lock().expect("model history"),
            [false, true, false]
        );
        Ok(())
    }

    #[tokio::test]
    async fn denying_a_failed_key_leaves_another_verified_model_available()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[]).await?;
        let store = local_store(
            &mail.directory.join("config.toml"),
            &mail.directory.join("state.json"),
        );
        let runtime = Runtime::default();
        Configuration::check_model(&store, &runtime, passing)
            .await
            .expect("verify");
        let verified = store.ai_verified_model().expect("verified key");
        let configuration = Configuration(&store);
        configuration
            .install_without(&runtime, Some("another key"))
            .await?;
        configuration
            .install_without(&runtime, Some(&verified))
            .await?;
        assert_eq!(
            *runtime.models.lock().expect("model history"),
            [true, true, false]
        );
        Ok(())
    }

    #[tokio::test]
    async fn startup_restores_only_the_verified_local_model()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[]).await?;
        let path = mail.directory.join("config.toml");
        let state = mail.directory.join("state.json");
        let store = local_store(&path, &state);
        let unchecked = Configuration(&store).model();
        assert_eq!(unchecked.status, AiStatus::NotChecked);
        assert!(unchecked.intelligence.is_none());
        let result = Configuration::check_model(&store, &Runtime::default(), passing)
            .await
            .expect("check");
        assert_eq!(
            (result.passed, result.total, result.accepted),
            (9, 10, true)
        );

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
