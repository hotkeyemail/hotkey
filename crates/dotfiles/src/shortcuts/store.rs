//! Reading and replacing the shortcut settings file.
use std::{fmt, path::Path};

use super::ShortcutConfig;
use crate::file::{self, FileError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutError {
    Unavailable,
    TooLarge,
    InvalidEncoding,
    /// The settings are not in the schema, or break one of its limits.
    InvalidConfig,
    WriteFailed,
    /// The file was replaced but the directory could not be synchronized: load again to
    /// reconcile.
    CommitUncertain,
}

impl fmt::Display for ShortcutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "the shortcut settings file is not available",
            Self::TooLarge => "the shortcut settings file is too large",
            Self::InvalidEncoding => "the shortcut settings file is not valid UTF-8",
            Self::InvalidConfig => "the shortcut settings are not valid",
            Self::WriteFailed => "the shortcut settings could not be written",
            Self::CommitUncertain => {
                "the shortcut settings were written but could not be synchronized"
            }
        })
    }
}

impl std::error::Error for ShortcutError {}

impl From<FileError> for ShortcutError {
    fn from(error: FileError) -> Self {
        match error {
            FileError::Unavailable => Self::Unavailable,
            FileError::TooLarge => Self::TooLarge,
            FileError::InvalidEncoding => Self::InvalidEncoding,
            FileError::WriteFailed => Self::WriteFailed,
            FileError::CommitUncertain => Self::CommitUncertain,
        }
    }
}

/// Reads and validates the shortcut settings, or `None` when there is no file.
///
/// # Errors
///
/// The file's failures, and [`ShortcutError::InvalidConfig`] for settings outside the
/// schema or its limits.
pub fn load(path: &Path) -> Result<Option<ShortcutConfig>, ShortcutError> {
    let Some(contents) = file::read(path)? else {
        return Ok(None);
    };
    let config = ShortcutConfig::from_stored_json(&contents.text)?;
    config.validate()?;
    Ok(Some(config))
}

/// Validates `config` and replaces the file with it.
///
/// # Errors
///
/// [`ShortcutError::InvalidConfig`] for settings outside the schema or its limits, and
/// the file's failures.
pub fn save(path: &Path, config: &ShortcutConfig) -> Result<(), ShortcutError> {
    config.validate()?;
    let json = serde_json::to_string(config).map_err(|_| ShortcutError::InvalidConfig)?;
    file::write(path, &json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{
        shortcuts::{ShortcutCommandId, ShortcutOverrides, ShortcutPreset},
        test_support::TestDirectory,
    };
    use std::collections::BTreeMap;

    fn config() -> ShortcutConfig {
        ShortcutConfig {
            version: 1,
            preset: ShortcutPreset::Gmail,
            single_keys: false,
            overrides: ShortcutOverrides {
                superhuman: BTreeMap::new(),
                gmail: BTreeMap::from([(ShortcutCommandId::Compose, vec!["Mod+k".into()])]),
                outlook: BTreeMap::new(),
            },
        }
    }

    #[test]
    fn a_missing_file_loads_as_none_and_a_saved_file_roundtrips() {
        let dir = TestDirectory::new();
        let path = dir.path().join("settings/shortcuts.json");
        assert_eq!(load(&path), Ok(None));
        save(&path, &config()).expect("save");
        assert_eq!(load(&path), Ok(Some(config())));
    }

    #[test]
    fn invalid_settings_are_refused_and_leave_the_saved_file() {
        let dir = TestDirectory::new();
        let path = dir.path().join("shortcuts.json");
        save(&path, &config()).expect("save");
        let invalid = ShortcutConfig {
            version: 2,
            ..config()
        };
        assert_eq!(save(&path, &invalid), Err(ShortcutError::InvalidConfig));
        assert_eq!(load(&path), Ok(Some(config())));
    }

    #[test]
    fn a_corrupt_oversized_or_misencoded_file_is_a_visible_failure() {
        let dir = TestDirectory::new();
        let path = dir.path().join("shortcuts.json");
        fs::write(&path, "not json").expect("fixture");
        assert_eq!(load(&path), Err(ShortcutError::InvalidConfig));
        fs::write(&path, [255]).expect("fixture");
        assert_eq!(load(&path), Err(ShortcutError::InvalidEncoding));
        fs::write(&path, vec![b'x'; file::MAX_BYTES + 1]).expect("fixture");
        assert_eq!(load(&path), Err(ShortcutError::TooLarge));
    }
}
