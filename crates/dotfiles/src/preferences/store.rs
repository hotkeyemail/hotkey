//! Durable storage for [`Preferences`]: the settings in `config.toml`, a file a person
//! edits and keeps in a dotfiles repository, and the machine-local state in
//! `state.json`. The saved value is kept in memory, so a caller reads the current
//! preferences without I/O.
//!
//! Every method blocks on the file system. An async caller runs the write methods on a
//! blocking thread; no lock is ever held across a wait.
use std::{
    fmt,
    path::{Path, PathBuf},
};

use super::{Preferences, state::StateStore};
use crate::{
    config::{ConfigError, ConfigFile, ConfigStatus},
    file::FileError,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferencesError {
    Unavailable,
    /// The preferences are outside their limits, or cannot be written as a file.
    Invalid,
    /// `config.toml` is not valid, so nothing was written and the file is as the person
    /// left it. See [`PreferencesStore::status`].
    FileInvalid,
    WriteFailed,
    /// The file was replaced but the directory could not be synchronized: restart to
    /// reconcile.
    CommitUncertain,
}

impl fmt::Display for PreferencesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "the preferences file is not available",
            Self::Invalid => "the preferences are not valid",
            Self::FileInvalid => "the preferences file is not valid, so it was left as it is",
            Self::WriteFailed => "the preferences could not be written",
            Self::CommitUncertain => "the preferences were written but could not be synchronized",
        })
    }
}

impl std::error::Error for PreferencesError {}

impl From<FileError> for PreferencesError {
    fn from(error: FileError) -> Self {
        match error {
            FileError::WriteFailed => Self::WriteFailed,
            FileError::CommitUncertain => Self::CommitUncertain,
            FileError::TooLarge | FileError::InvalidEncoding => Self::Invalid,
            FileError::Unavailable => Self::Unavailable,
        }
    }
}

impl From<ConfigError> for PreferencesError {
    fn from(error: ConfigError) -> Self {
        match error {
            ConfigError::Invalid | ConfigError::TooLarge => Self::Invalid,
            ConfigError::FileInvalid => Self::FileInvalid,
            ConfigError::Unavailable => Self::Unavailable,
            ConfigError::WriteFailed => Self::WriteFailed,
            ConfigError::CommitUncertain => Self::CommitUncertain,
        }
    }
}

pub struct PreferencesStore {
    config: ConfigFile<Preferences>,
    state: StateStore,
}

impl PreferencesStore {
    /// Reads `config_path` and `state_path`. A missing or invalid settings file starts
    /// from the defaults, and an invalid one is left untouched: preferences must never
    /// keep the application from opening. Runs once at startup, on tiny files.
    pub fn open(config_path: PathBuf, state_path: PathBuf) -> Self {
        Self {
            config: ConfigFile::open(config_path),
            state: StateStore::open(state_path),
        }
    }

    /// The settings file.
    pub fn config_path(&self) -> &Path {
        self.config.path()
    }

    /// Writes the commented default settings file when there is none.
    pub fn create_missing(&self) {
        self.config.create_missing();
    }

    /// The settings in use with the machine-local state.
    pub fn current(&self) -> Preferences {
        self.with_state(self.config.current())
    }

    fn with_state(&self, settings: Preferences) -> Preferences {
        let state = self.state.current();
        Preferences {
            expanded_folders: state.expanded_folders,
            last_viewed_account_id: state.last_viewed_account_id,
            ..settings
        }
    }

    /// Whether `config.toml` is in use, and the keys in it that are ignored.
    pub fn status(&self) -> ConfigStatus {
        self.config.status()
    }

    /// The preferences in use and the status of the file they came from, from one look at
    /// that file.
    pub fn state(&self) -> (Preferences, ConfigStatus) {
        let (settings, status) = self.config.snapshot();
        (self.with_state(settings), status)
    }

    /// Validates and stores `preferences` in `config.toml`, changing only the keys that
    /// changed; the in-memory value changes only once the file is replaced. The last
    /// viewed account and the folded sections are not settings: they stay as they were.
    ///
    /// `baseline` is the preferences `preferences` was edited from. Only what differs from
    /// it is written, onto the file as it is now, so a save that still carries an older
    /// value for a setting an outside edit changed does not revert that edit.
    ///
    /// # Errors
    ///
    /// [`PreferencesError::Invalid`] for values outside their limits,
    /// [`PreferencesError::FileInvalid`] when the file on disk cannot be used, and the
    /// failures of the file write.
    pub fn replace(
        &self,
        preferences: Preferences,
        baseline: &Preferences,
    ) -> Result<(), PreferencesError> {
        self.config.update(|fresh| {
            let mut merged = fresh.clone();
            apply(&mut merged.version, &preferences.version, &baseline.version);
            apply(&mut merged.theme, &preferences.theme, &baseline.theme);
            apply(&mut merged.compact, &preferences.compact, &baseline.compact);
            apply(
                &mut merged.animations,
                &preferences.animations,
                &baseline.animations,
            );
            apply(
                &mut merged.performance_metrics,
                &preferences.performance_metrics,
                &baseline.performance_metrics,
            );
            apply(
                &mut merged.sync_inspector,
                &preferences.sync_inspector,
                &baseline.sync_inspector,
            );
            apply(
                &mut merged.remote_images,
                &preferences.remote_images,
                &baseline.remote_images,
            );
            apply(
                &mut merged.remote_styles,
                &preferences.remote_styles,
                &baseline.remote_styles,
            );
            apply(
                &mut merged.automatic_update_downloads,
                &preferences.automatic_update_downloads,
                &baseline.automatic_update_downloads,
            );
            apply(
                &mut merged.sender_logos,
                &preferences.sender_logos,
                &baseline.sender_logos,
            );
            apply(
                &mut merged.mail_notifications,
                &preferences.mail_notifications,
                &baseline.mail_notifications,
            );
            apply(
                &mut merged.ai_enabled,
                &preferences.ai_enabled,
                &baseline.ai_enabled,
            );
            apply(
                &mut merged.ai_backend,
                &preferences.ai_backend,
                &baseline.ai_backend,
            );
            apply(
                &mut merged.ai_endpoint,
                &preferences.ai_endpoint,
                &baseline.ai_endpoint,
            );
            apply(
                &mut merged.ai_model,
                &preferences.ai_model,
                &baseline.ai_model,
            );
            apply(
                &mut merged.ai_budget_seconds,
                &preferences.ai_budget_seconds,
                &baseline.ai_budget_seconds,
            );
            apply(
                &mut merged.undo_window_seconds,
                &preferences.undo_window_seconds,
                &baseline.undo_window_seconds,
            );
            apply(
                &mut merged.poll_interval_seconds,
                &preferences.poll_interval_seconds,
                &baseline.poll_interval_seconds,
            );
            apply(
                &mut merged.uncertain_recheck_seconds,
                &preferences.uncertain_recheck_seconds,
                &baseline.uncertain_recheck_seconds,
            );
            apply(
                &mut merged.draft_push_delay_seconds,
                &preferences.draft_push_delay_seconds,
                &baseline.draft_push_delay_seconds,
            );
            merged
        })?;
        Ok(())
    }

    /// Takes in an edit made to `config.toml` outside the app. Says whether the
    /// settings or their status changed.
    pub fn reload(&self) -> bool {
        self.config.reload()
    }

    /// Replaces `config.toml` with the commented default file after copying it to
    /// `config.toml.bak`.
    ///
    /// # Errors
    ///
    /// The failures of the copy or of the write.
    pub fn reset(&self) -> Result<(), ConfigError> {
        self.config.reset()
    }

    pub fn update_channel(&self) -> super::UpdateChannel {
        self.state.current().update_channel
    }

    /// Stores the installation's channel without touching portable config.toml.
    /// # Errors
    /// Returns the durable state-file write failure.
    pub fn set_update_channel(
        &self,
        channel: super::UpdateChannel,
    ) -> Result<(), PreferencesError> {
        self.state.set_update_channel(channel)
    }

    /// The fingerprint of the local model that passed the mail check, if any.
    pub fn ai_verified_model(&self) -> Option<String> {
        self.state.current().ai_verified_model
    }

    /// Remembers which local model passed the mail check; `None` forgets it.
    ///
    /// # Errors
    ///
    /// The failures of the file write.
    pub fn set_ai_verified_model(&self, model: Option<String>) -> Result<(), PreferencesError> {
        self.state.set_ai_verified_model(model)
    }

    /// Records the verified model only if `selected` accepts the current settings,
    /// and returns whether it did.
    ///
    /// `selected` runs while the settings write lock is held, so it must not
    /// call `replace`, `reload`, `reset`, `create_missing` or this method on
    /// this store.
    ///
    /// # Errors
    ///
    /// The failures of the file write.
    pub fn set_ai_verified_model_if(
        &self,
        model: Option<String>,
        selected: impl FnOnce(&Preferences) -> bool,
    ) -> Result<bool, PreferencesError> {
        self.config.with_stable_value(|current| {
            if !selected(current) {
                return Ok(false);
            }
            self.set_ai_verified_model(model)?;
            Ok(true)
        })
    }

    /// Remembers the account to open next time. Nothing else changes.
    ///
    /// # Errors
    ///
    /// The failures of the file write.
    pub fn remember_account(&self, account_id: Option<u32>) -> Result<(), PreferencesError> {
        self.state.remember_account(account_id)
    }

    /// Remembers whether one folder of an account's label tree is open.
    pub fn set_folder_expanded(
        &self,
        account_id: u32,
        path: &str,
        expanded: bool,
    ) -> Result<(), PreferencesError> {
        self.state.set_folder_expanded(account_id, path, expanded)
    }
}

/// Takes the submitted value for a setting the person changed, leaving what the file holds
/// now for the rest.
fn apply<T: Clone + PartialEq>(target: &mut T, submitted: &T, baseline: &T) {
    if submitted != baseline {
        *target = submitted.clone();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::preferences::AiBackend;
    use crate::{
        config::{ConfigProblem, ConfigSchema},
        preferences::Theme,
        test_support::TestDirectory,
    };

    fn open(dir: &TestDirectory) -> PreferencesStore {
        PreferencesStore::open(
            dir.path().join("config.toml"),
            dir.path().join("state.json"),
        )
    }

    fn config_text(dir: &TestDirectory) -> String {
        fs::read_to_string(dir.path().join("config.toml")).expect("config.toml")
    }

    #[test]
    fn update_channel_survives_promotion_and_settings_saves() {
        use super::super::UpdateChannel;
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        assert_eq!(store.update_channel(), UpdateChannel::Stable);
        store
            .set_update_channel(UpdateChannel::Nightly)
            .expect("channel");
        store
            .replace(Preferences::default(), &Preferences::default())
            .expect("settings");
        assert_eq!(open(&dir).update_channel(), UpdateChannel::Nightly);
        assert!(!config_text(&dir).contains("updateChannel"));
    }

    #[test]
    fn update_download_preference_survives_restart_and_stale_saves() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        let baseline = store.current();
        let mut disabled = baseline.clone();
        disabled.automatic_update_downloads = false;
        store
            .replace(disabled, &baseline)
            .expect("save download preference");
        let mut stale = baseline.clone();
        stale.compact = true;
        store
            .replace(stale, &baseline)
            .expect("merge stale appearance edit");
        assert!(!open(&dir).current().automatic_update_downloads);
        assert!(config_text(&dir).contains("automaticUpdateDownloads = false"));
    }

    #[test]
    fn a_stale_theme_save_preserves_an_outside_interval_edit() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        let stale = store.current();
        fs::write(store.config_path(), "pollIntervalSeconds = 300\n").expect("outside edit");
        store
            .replace(
                Preferences {
                    theme: Theme::Dark,
                    ..stale.clone()
                },
                &stale,
            )
            .expect("save");
        assert_eq!(open(&dir).current().poll_interval_seconds, 300);
        assert_eq!(store.current().theme, Theme::Dark);
    }

    #[test]
    fn a_second_save_built_from_the_same_snapshot_does_not_revert_what_the_first_took_in() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        // Two edits are made from one view of the settings, while an outside edit turns
        // `compact` on. Both payloads still carry `compact: false`.
        let baseline = store.current();
        fs::write(store.config_path(), "compact = true\n").expect("outside edit");
        assert!(store.reload());
        store
            .replace(
                Preferences {
                    theme: Theme::Dark,
                    ..baseline.clone()
                },
                &baseline,
            )
            .expect("first save");
        store
            .replace(
                Preferences {
                    undo_window_seconds: 30,
                    ..baseline.clone()
                },
                &baseline,
            )
            .expect("second save");

        let saved = open(&dir).current();
        assert!(
            saved.compact,
            "the outside edit survives both stale payloads"
        );
        assert_eq!(saved.theme, Theme::Dark);
        assert_eq!(saved.undo_window_seconds, 30);
    }

    #[test]
    fn sender_logos_default_on_and_turning_them_off_survives_a_restart() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        assert!(store.current().sender_logos);
        store
            .replace(
                Preferences {
                    sender_logos: false,
                    ..Preferences::default()
                },
                &Preferences::default(),
            )
            .expect("save");
        assert!(!open(&dir).current().sender_logos);
        assert!(config_text(&dir).contains("senderLogos = false"));
    }

    #[test]
    fn ai_settings_default_on_and_a_local_endpoint_survives_a_restart() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        assert!(store.current().ai_enabled);
        assert_eq!(store.current().ai_backend, AiBackend::Auto);
        store
            .replace(
                Preferences {
                    ai_backend: AiBackend::OpenAiCompatible,
                    ai_endpoint: "http://127.0.0.1:11434".into(),
                    ai_model: "deepseek-r1".into(),
                    ai_budget_seconds: 20,
                    ..Preferences::default()
                },
                &Preferences::default(),
            )
            .expect("save");
        let reopened = open(&dir).current();
        assert_eq!(reopened.ai_backend, AiBackend::OpenAiCompatible);
        assert_eq!(reopened.ai_endpoint, "http://127.0.0.1:11434");
        assert_eq!(reopened.ai_model, "deepseek-r1");
        assert_eq!(reopened.ai_budget_seconds, 20);
        let text = config_text(&dir);
        assert!(text.contains("aiBackend = \"openAiCompatible\""));
    }

    #[test]
    fn the_verified_model_survives_a_restart_and_can_be_forgotten() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        assert_eq!(store.ai_verified_model(), None);
        store
            .set_ai_verified_model(Some("openai:http://127.0.0.1:1:m".into()))
            .expect("save");
        assert_eq!(
            open(&dir).ai_verified_model().as_deref(),
            Some("openai:http://127.0.0.1:1:m")
        );
        store.set_ai_verified_model(None).expect("forget");
        assert_eq!(open(&dir).ai_verified_model(), None);
        assert!(store.set_ai_verified_model(Some("m".repeat(513))).is_err());
    }

    #[test]
    fn a_model_is_verified_only_while_the_selection_holds() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        let model = Some("openai:http://127.0.0.1:1:m".to_owned());
        assert_eq!(
            store.set_ai_verified_model_if(model.clone(), |_| false),
            Ok(false)
        );
        assert_eq!(store.ai_verified_model(), None);
        assert!(!dir.path().join("state.json").exists());

        let baseline = store.current();
        let saved = Preferences {
            ai_model: "selected".into(),
            ..baseline.clone()
        };
        store.replace(saved, &baseline).expect("save the selection");
        assert_eq!(
            store.set_ai_verified_model_if(model.clone(), |current| current.ai_model == "selected"),
            Ok(true)
        );
        assert_eq!(open(&dir).ai_verified_model(), model);

        assert_eq!(store.set_ai_verified_model_if(None, |_| false), Ok(false));
        assert_eq!(open(&dir).ai_verified_model(), model);

        assert_eq!(
            store.set_ai_verified_model_if(None, |current| current.ai_model == "selected"),
            Ok(true)
        );
        assert_eq!(open(&dir).ai_verified_model(), None);
    }

    #[test]
    fn a_missing_file_starts_from_the_defaults_and_the_default_file_is_written_on_request() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        assert_eq!(store.current(), Preferences::default());
        assert!(!dir.path().join("config.toml").exists());
        store.create_missing();
        assert_eq!(config_text(&dir), Preferences::TEMPLATE);
        assert_eq!(store.current(), Preferences::default());
        assert_eq!(store.status(), ConfigStatus::default());
    }

    #[test]
    fn saved_preferences_survive_a_restart_and_keep_the_comments_in_the_file() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        let changed = Preferences {
            theme: Theme::Dark,
            compact: true,
            undo_window_seconds: 30,
            poll_interval_seconds: 120,
            ..Preferences::default()
        };
        store
            .replace(changed.clone(), &Preferences::default())
            .expect("save preferences");
        assert_eq!(store.current(), changed);
        assert_eq!(open(&dir).current(), changed);
        let text = config_text(&dir);
        assert!(text.contains("theme = \"dark\"            # \"system\", \"light\" or \"dark\""));
        assert!(text.contains("# Hotkey settings."));
        assert!(text.contains("undoWindowSeconds = 30          # 0-60;"));
    }

    #[test]
    fn the_machine_state_is_kept_apart_survives_restarts_and_settings_saves() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        store.remember_account(Some(7)).expect("remember");
        store.set_folder_expanded(7, "Work", true).expect("open");
        let reopened = open(&dir).current();
        assert_eq!(reopened.last_viewed_account_id, Some(7));
        assert_eq!(reopened.expanded_folders.len(), 1);

        // The settings screen sends what it loaded earlier, which may be stale.
        let changed = Preferences {
            compact: true,
            expanded_folders: Vec::new(),
            last_viewed_account_id: None,
            ..Preferences::default()
        };
        store
            .replace(changed, &Preferences::default())
            .expect("save preferences");
        let saved = store.current();
        assert!(saved.compact);
        assert_eq!(saved.last_viewed_account_id, Some(7));
        assert_eq!(saved.expanded_folders.len(), 1);

        let text = config_text(&dir);
        assert!(!text.contains("expandedFolders") && !text.contains("lastViewedAccountId"));
    }

    #[test]
    fn invalid_preferences_are_refused_and_change_nothing() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        let invalid = Preferences {
            undo_window_seconds: 3600,
            ..Preferences::default()
        };
        assert_eq!(
            store.replace(invalid, &Preferences::default()),
            Err(PreferencesError::Invalid)
        );
        assert_eq!(store.current(), Preferences::default());
        assert_eq!(config_text(&dir), Preferences::TEMPLATE);
    }

    #[test]
    fn a_short_hand_written_file_works_and_stays_short_until_a_setting_leaves_its_default() {
        let dir = TestDirectory::new();
        fs::write(dir.path().join("config.toml"), "theme = \"dark\"\n").expect("fixture");
        let store = open(&dir);
        assert_eq!(store.current().theme, Theme::Dark);
        assert_eq!(store.current().poll_interval_seconds, 60);
        let baseline = store.current();
        store
            .replace(
                Preferences {
                    compact: true,
                    ..baseline.clone()
                },
                &baseline,
            )
            .expect("save");
        assert_eq!(config_text(&dir), "theme = \"dark\"\ncompact = true\n");
    }

    #[test]
    fn machine_state_written_into_the_settings_file_by_hand_is_ignored() {
        let dir = TestDirectory::new();
        fs::write(
            dir.path().join("config.toml"),
            "theme = \"dark\"\nexpandedFolders = \"local\"\nlastViewedAccountId = { ignored = true }\n",
        )
        .expect("fixture");
        let store = open(&dir);
        assert_eq!(store.current().theme, Theme::Dark);
        assert_eq!(store.status().problem, None);
        assert!(store.current().expanded_folders.is_empty());
        assert_eq!(store.current().last_viewed_account_id, None);
        assert_eq!(
            store.status().ignored_keys,
            vec!["expandedFolders", "lastViewedAccountId"]
        );
    }

    #[test]
    fn an_invalid_file_is_reported_left_alone_and_replaced_only_by_a_reset() {
        let dir = TestDirectory::new();
        let broken = "theme = \"dark\"\npollIntervalSeconds = 1\n";
        fs::write(dir.path().join("config.toml"), broken).expect("fixture");
        let store = open(&dir);
        assert_eq!(store.current(), Preferences::default());
        assert_eq!(
            store.status().problem,
            Some(ConfigProblem::InvalidValue {
                key: Some("pollIntervalSeconds".into()),
                line: Some(2)
            })
        );
        assert_eq!(
            store.replace(Preferences::default(), &Preferences::default()),
            Err(PreferencesError::FileInvalid)
        );
        assert_eq!(config_text(&dir), broken);
        // The machine state is separate and still works.
        store.remember_account(Some(3)).expect("remember");

        store.reset().expect("reset");
        assert_eq!(config_text(&dir), Preferences::TEMPLATE);
        assert_eq!(
            fs::read_to_string(dir.path().join("config.toml.bak")).expect("backup"),
            broken
        );
        assert_eq!(store.status(), ConfigStatus::default());
        assert_eq!(store.current().last_viewed_account_id, Some(3));
    }

    #[test]
    fn an_outside_edit_is_taken_in_on_reload() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        assert!(!store.reload());
        let edited = config_text(&dir).replace("theme = \"system\"", "theme = \"light\"");
        fs::write(dir.path().join("config.toml"), edited).expect("edit");
        assert!(store.reload());
        assert_eq!(store.current().theme, Theme::Light);
    }
}
