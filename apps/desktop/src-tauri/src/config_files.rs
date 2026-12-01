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
    preference_storage::{self, PreferencesState, PreferencesStore},
    relay_channel::RelayChannel,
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
    relay: tauri::State<'_, RelayChannel>,
) -> Result<ConfigReload, ConfigFileError> {
    let engine = mail.engine();
    let (preference_store, shortcut_store) = (
        Arc::clone(preferences.inner()),
        Arc::clone(shortcuts.inner()),
    );
    let reloaded = tauri::async_runtime::spawn_blocking(move || {
        (preference_store.reload(), shortcut_store.reload())
    })
    .await;
    // A failed worker means nothing was taken in; the next focus tries again.
    let (preferences_changed, shortcuts_changed) =
        reloaded.map_err(|_| ConfigFileError::Unavailable)?;
    if preferences_changed {
        // A changed interval applies to the running workers without a restart.
        preference_storage::apply_sync_settings(&preferences, engine).await;
        preference_storage::apply_relay_setting(&preferences, &relay);
    }
    // The reload is already in the stores, so it must reach the interface even when
    // the model could not be applied; the next reload applies it again.
    let _ = crate::intelligence::apply(&preferences, engine).await;
    Ok(ConfigReload {
        preferences: preferences_changed
            .then(|| preference_storage::preferences_state(&preferences)),
        shortcuts: shortcuts_changed.then(|| crate::shortcuts::shortcuts_state(&shortcuts)),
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
    relay: tauri::State<'_, RelayChannel>,
) -> Result<(), ConfigFileError> {
    let engine = mail.engine();
    let (preference_store, shortcut_store) = (
        Arc::clone(preferences.inner()),
        Arc::clone(shortcuts.inner()),
    );
    tauri::async_runtime::spawn_blocking(move || match file {
        ConfigFileKind::Settings => preference_store.reset(),
        ConfigFileKind::Shortcuts => shortcut_store.reset(),
    })
    .await
    .map_err(|_| ConfigFileError::CommitUncertain)??;
    if file == ConfigFileKind::Settings {
        preference_storage::apply_sync_settings(&preferences, engine).await;
        preference_storage::apply_relay_setting(&preferences, &relay);
        crate::intelligence::apply(&preferences, engine)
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
