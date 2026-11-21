//! Durable storage for the shortcut settings in `shortcuts.toml`, a file a person edits
//! and keeps in a dotfiles repository. The saved value is kept in memory, so a caller
//! reads the current settings without I/O.
//!
//! Every method blocks on the file system; an async caller runs the writing methods on a
//! blocking thread.
use std::{
    fmt,
    path::{Path, PathBuf},
};

use super::ShortcutConfig;
use crate::config::{ConfigError, ConfigFile, ConfigStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutError {
    Unavailable,
    TooLarge,
    /// The settings are not in the schema, or break one of its limits.
    InvalidConfig,
    /// `shortcuts.toml` is not valid, so nothing was written and the file is as the
    /// person left it. See [`ShortcutStore::status`].
    FileInvalid,
    WriteFailed,
    /// The file was replaced but the directory could not be synchronized: reload to
    /// reconcile.
    CommitUncertain,
}

impl fmt::Display for ShortcutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "the shortcut settings file is not available",
            Self::TooLarge => "the shortcut settings file would be too large",
            Self::InvalidConfig => "the shortcut settings are not valid",
            Self::FileInvalid => "the shortcut settings file is not valid, so it was left as it is",
            Self::WriteFailed => "the shortcut settings could not be written",
            Self::CommitUncertain => {
                "the shortcut settings were written but could not be synchronized"
            }
        })
    }
}

impl std::error::Error for ShortcutError {}

impl From<ConfigError> for ShortcutError {
    fn from(error: ConfigError) -> Self {
        match error {
            ConfigError::Invalid => Self::InvalidConfig,
            ConfigError::FileInvalid => Self::FileInvalid,
            ConfigError::Unavailable => Self::Unavailable,
            ConfigError::TooLarge => Self::TooLarge,
            ConfigError::WriteFailed => Self::WriteFailed,
            ConfigError::CommitUncertain => Self::CommitUncertain,
        }
    }
}

pub struct ShortcutStore {
    config: ConfigFile<ShortcutConfig>,
}

impl ShortcutStore {
    /// Reads `path`. A missing or invalid file starts from the default shortcuts, and an
    /// invalid one is left untouched: shortcuts must never keep the application from
    /// opening. Runs once at startup, on a tiny file.
    pub fn open(path: PathBuf) -> Self {
        Self {
            config: ConfigFile::open(path),
        }
    }

    /// The shortcut settings file.
    pub fn path(&self) -> &Path {
        self.config.path()
    }

    /// Writes the commented default file when there is none.
    pub fn create_missing(&self) {
        self.config.create_missing();
    }

    /// The shortcut settings in use.
    pub fn current(&self) -> ShortcutConfig {
        self.config.current()
    }

    /// Whether `shortcuts.toml` is in use, and the keys in it that are ignored.
    pub fn status(&self) -> ConfigStatus {
        self.config.status()
    }

    /// The shortcut settings in use and the status of the file they came from, from one
    /// look at that file.
    pub fn state(&self) -> (ShortcutConfig, ConfigStatus) {
        self.config.snapshot()
    }

    /// Validates and stores `config` in `shortcuts.toml`; the in-memory value changes only
    /// once the file is replaced.
    ///
    /// `baseline` is the configuration `config` was edited from. Only what differs from it
    /// is written, onto the file as it is now, so an edit made outside the app since the
    /// draft was started survives a save of something else. An override is removed only when
    /// it is listed in `removals`.
    ///
    /// # Errors
    ///
    /// [`ShortcutError::InvalidConfig`] for settings outside the schema or its limits,
    /// [`ShortcutError::FileInvalid`] when the file on disk cannot be used, and the
    /// failures of the file write.
    pub fn save(
        &self,
        config: ShortcutConfig,
        baseline: &ShortcutConfig,
        removals: &[(super::ShortcutPreset, super::ShortcutCommandId)],
    ) -> Result<(), ShortcutError> {
        self.config.update(|fresh| {
            let mut merged = fresh.clone();
            if config.version != baseline.version {
                merged.version = config.version;
            }
            if config.preset != baseline.preset {
                merged.preset = config.preset;
            }
            if config.single_keys != baseline.single_keys {
                merged.single_keys = config.single_keys;
            }
            merge_overrides(
                &mut merged.overrides.superhuman,
                &baseline.overrides.superhuman,
                &config.overrides.superhuman,
                removals,
                super::ShortcutPreset::Superhuman,
            );
            merge_overrides(
                &mut merged.overrides.gmail,
                &baseline.overrides.gmail,
                &config.overrides.gmail,
                removals,
                super::ShortcutPreset::Gmail,
            );
            merge_overrides(
                &mut merged.overrides.outlook,
                &baseline.overrides.outlook,
                &config.overrides.outlook,
                removals,
                super::ShortcutPreset::Outlook,
            );
            merged
        })?;
        Ok(())
    }

    /// Takes in an edit made to `shortcuts.toml` outside the app. Says whether the
    /// settings or their status changed.
    pub fn reload(&self) -> bool {
        self.config.reload()
    }

    /// Replaces `shortcuts.toml` with the commented default file after copying it to
    /// `shortcuts.toml.bak`.
    ///
    /// # Errors
    ///
    /// The failures of the copy or of the write.
    pub fn reset(&self) -> Result<(), ConfigError> {
        self.config.reset()
    }
}

/// Only what the draft changed from its baseline is written, and only explicitly requested
/// removals are intentional; entries added on disk since the baseline stay.
fn merge_overrides(
    fresh: &mut std::collections::BTreeMap<super::ShortcutCommandId, Vec<String>>,
    baseline: &std::collections::BTreeMap<super::ShortcutCommandId, Vec<String>>,
    submitted: &std::collections::BTreeMap<super::ShortcutCommandId, Vec<String>>,
    removals: &[(super::ShortcutPreset, super::ShortcutCommandId)],
    preset: super::ShortcutPreset,
) {
    for (removal_preset, key) in removals {
        if *removal_preset == preset {
            fresh.remove(key);
        }
    }
    for (key, value) in submitted {
        if baseline.get(key) != Some(value) {
            fresh.insert(*key, value.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{
        config::{ConfigProblem, ConfigSchema},
        shortcuts::{ShortcutCommandId, ShortcutPreset},
        test_support::TestDirectory,
    };

    fn open(dir: &TestDirectory) -> ShortcutStore {
        ShortcutStore::open(dir.path().join("shortcuts.toml"))
    }

    fn text(dir: &TestDirectory) -> String {
        fs::read_to_string(dir.path().join("shortcuts.toml")).expect("shortcuts.toml")
    }

    fn with_compose(binding: &str) -> ShortcutConfig {
        let mut config = ShortcutConfig {
            preset: ShortcutPreset::Gmail,
            single_keys: false,
            ..ShortcutConfig::default()
        };
        config
            .overrides
            .gmail
            .insert(ShortcutCommandId::Compose, vec![binding.into()]);
        config
    }

    #[test]
    fn unknown_command_values_are_ignored_regardless_of_shape_and_preserved_on_save() {
        let dir = TestDirectory::new();
        let path = dir.path().join("shortcuts.toml");
        fs::write(&path, "preset = \"outlook\"\n[overrides.outlook]\nreply = [\"r\"]\nsoar = { keys = [\"s\"] }\n").expect("fixture");
        let store = ShortcutStore::open(path.clone());
        assert_eq!(
            store.current().preset,
            super::super::ShortcutPreset::Outlook
        );
        assert_eq!(store.status().problem, None);
        assert_eq!(store.status().ignored_keys, vec!["overrides.outlook.soar"]);
        let baseline = store.current();
        store
            .save(
                ShortcutConfig {
                    single_keys: false,
                    ..baseline.clone()
                },
                &baseline,
                &[],
            )
            .expect("save");
        assert!(
            fs::read_to_string(path)
                .expect("file")
                .contains("soar = { keys = [\"s\"] }")
        );
    }

    #[test]
    fn a_stale_toggle_preserves_outside_overrides_and_explicit_removals_work() {
        let dir = TestDirectory::new();
        let path = dir.path().join("shortcuts.toml");
        let store = ShortcutStore::open(path.clone());
        let stale = store.current();
        fs::write(&path, "[overrides.gmail]\nreply = [\"r\"]\n").expect("outside edit");
        store
            .save(
                ShortcutConfig {
                    single_keys: false,
                    ..stale.clone()
                },
                &stale,
                &[],
            )
            .expect("toggle");
        let mut saved = store.current();
        assert_eq!(
            saved
                .overrides
                .gmail
                .get(&super::super::ShortcutCommandId::Reply),
            Some(&vec!["r".to_owned()])
        );
        let baseline = saved.clone();
        saved.overrides.gmail.clear();
        store
            .save(
                saved,
                &baseline,
                &[(ShortcutPreset::Gmail, ShortcutCommandId::Reply)],
            )
            .expect("explicit removal");
        assert!(
            ShortcutStore::open(path)
                .current()
                .overrides
                .gmail
                .is_empty()
        );
    }

    #[test]
    fn a_draft_started_before_an_outside_edit_does_not_revert_it_when_saving_something_else() {
        let dir = TestDirectory::new();
        let path = dir.path().join("shortcuts.toml");
        let store = ShortcutStore::open(path.clone());
        store
            .save(with_compose("Mod+k"), &ShortcutConfig::default(), &[])
            .expect("save");
        // The editor starts a draft from what is in use now.
        let baseline = store.current();
        // An editor outside the app changes the binding and the app takes the change in.
        let edited = text(&dir).replace("Mod+k", "Mod+j");
        fs::write(&path, edited).expect("outside edit");
        assert!(store.reload());

        // The draft still holds the old binding; the person only turns single keys on.
        let draft = ShortcutConfig {
            single_keys: true,
            ..baseline.clone()
        };
        store.save(draft, &baseline, &[]).expect("save");

        let saved = store.current();
        assert!(saved.single_keys, "the person's change is written");
        assert_eq!(
            saved.overrides.gmail.get(&ShortcutCommandId::Compose),
            Some(&vec!["Mod+j".to_owned()]),
            "the outside edit is not reverted by the stale draft"
        );
        assert!(text(&dir).contains("Mod+j"));
    }

    #[test]
    fn a_missing_file_starts_from_the_defaults_and_the_default_file_is_written_on_request() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        assert_eq!(store.current(), ShortcutConfig::default());
        store.create_missing();
        assert_eq!(text(&dir), ShortcutConfig::TEMPLATE);
        assert_eq!(store.status(), ConfigStatus::default());
    }

    #[test]
    fn a_saved_configuration_survives_a_restart_and_keeps_the_comments_in_the_file() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        store
            .save(with_compose("Mod+k"), &ShortcutConfig::default(), &[])
            .expect("save");
        assert_eq!(store.current(), with_compose("Mod+k"));
        assert_eq!(open(&dir).current(), with_compose("Mod+k"));
        let saved = text(&dir);
        assert!(saved.starts_with("# Hotkey keyboard shortcuts."));
        assert!(saved.contains("preset = \"gmail\""));
        assert!(saved.contains("singleKeys = false"));
        assert!(saved.contains("[overrides.gmail]\ncompose = [\"Mod+k\"]"));
    }

    #[test]
    fn a_removed_override_leaves_the_file() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        store
            .save(with_compose("Mod+k"), &ShortcutConfig::default(), &[])
            .expect("save");
        store
            .save(
                ShortcutConfig::default(),
                &with_compose("Mod+k"),
                &[(ShortcutPreset::Gmail, ShortcutCommandId::Compose)],
            )
            .expect("save");
        assert!(!text(&dir).contains("compose = "));
        assert_eq!(open(&dir).current(), ShortcutConfig::default());
    }

    #[test]
    fn invalid_settings_are_refused_and_leave_the_file() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        let invalid = ShortcutConfig {
            version: 2,
            ..ShortcutConfig::default()
        };
        assert_eq!(
            store.save(invalid, &ShortcutConfig::default(), &[]),
            Err(ShortcutError::InvalidConfig)
        );
        assert_eq!(text(&dir), ShortcutConfig::TEMPLATE);
        assert_eq!(
            store.save(with_compose(""), &ShortcutConfig::default(), &[]),
            Err(ShortcutError::InvalidConfig)
        );
    }

    #[test]
    fn a_short_hand_written_file_works_and_unknown_commands_are_kept_and_reported() {
        let dir = TestDirectory::new();
        fs::write(
            dir.path().join("shortcuts.toml"),
            "preset = \"outlook\"\n\n[overrides.outlook]\nsoar = [\"s\"]\nreply = [\"r\"]\n",
        )
        .expect("fixture");
        let store = open(&dir);
        assert_eq!(store.current().preset, ShortcutPreset::Outlook);
        assert!(store.current().single_keys);
        assert_eq!(store.status().ignored_keys, vec!["overrides.outlook.soar"]);
        let baseline = store.current();
        store
            .save(
                ShortcutConfig {
                    single_keys: false,
                    ..baseline.clone()
                },
                &baseline,
                &[],
            )
            .expect("save");
        let saved = text(&dir);
        assert!(
            saved.contains("soar = [\"s\"]"),
            "the unknown command stays"
        );
        assert!(saved.contains("singleKeys = false"));
    }

    #[test]
    fn an_invalid_file_runs_on_the_defaults_is_left_alone_and_replaced_only_by_a_reset() {
        let dir = TestDirectory::new();
        let broken = "preset = \"gmail\"\n[overrides.gmail]\ncompose = [\"Mod+Ctrl+k\"]\n";
        fs::write(dir.path().join("shortcuts.toml"), broken).expect("fixture");
        let store = open(&dir);
        assert_eq!(store.current(), ShortcutConfig::default());
        assert_eq!(
            store.status().problem,
            Some(ConfigProblem::InvalidValue {
                key: Some("overrides.gmail.compose".into()),
                line: Some(3)
            })
        );
        assert_eq!(
            store.save(with_compose("k"), &ShortcutConfig::default(), &[]),
            Err(ShortcutError::FileInvalid)
        );
        assert_eq!(text(&dir), broken);

        store.reset().expect("reset");
        assert_eq!(text(&dir), ShortcutConfig::TEMPLATE);
        assert_eq!(
            fs::read_to_string(dir.path().join("shortcuts.toml.bak")).expect("backup"),
            broken
        );
        assert_eq!(store.status(), ConfigStatus::default());
        store
            .save(with_compose("k"), &ShortcutConfig::default(), &[])
            .expect("saves work again");
    }

    #[test]
    fn a_wrong_kind_of_value_names_its_line() {
        let dir = TestDirectory::new();
        fs::write(
            dir.path().join("shortcuts.toml"),
            "version = 1\npreset = \"vim\"\n",
        )
        .expect("fixture");
        assert_eq!(
            open(&dir).status().problem,
            Some(ConfigProblem::InvalidValue {
                key: None,
                line: Some(2)
            })
        );
    }

    #[test]
    fn an_outside_edit_is_taken_in_on_reload() {
        let dir = TestDirectory::new();
        let store = open(&dir);
        store.create_missing();
        assert!(!store.reload());
        let edited = text(&dir).replace("preset = \"superhuman\"", "preset = \"outlook\"");
        fs::write(dir.path().join("shortcuts.toml"), edited).expect("edit");
        assert!(store.reload());
        assert_eq!(store.current().preset, ShortcutPreset::Outlook);
    }
}
