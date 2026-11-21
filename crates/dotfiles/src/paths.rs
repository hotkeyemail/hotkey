//! The directory that holds the configuration files.
//!
//! In order: `HOTKEY_CONFIG_DIR` as given; else `$XDG_CONFIG_HOME/hotkey` when that is
//! absolute; else `~/.config/hotkey` on macOS and Linux or `%APPDATA%\hotkey` on
//! Windows. A development build uses `hotkey-dev`, so running it never rewrites the
//! files of a real dotfiles repository.
use std::{
    ffi::OsString,
    fmt,
    path::{Path, PathBuf},
};

/// The variable that names the directory outright, in every build.
pub const OVERRIDE_VARIABLE: &str = "HOTKEY_CONFIG_DIR";

/// The settings a person edits, in the configuration directory.
pub const CONFIG_FILE: &str = "config.toml";
/// The shortcut settings a person edits, in the configuration directory.
pub const SHORTCUTS_FILE: &str = "shortcuts.toml";
/// Machine-local state, kept next to the application's other private data, not in the
/// configuration directory a person may keep in a repository.
pub const STATE_FILE: &str = "state.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Build {
    Release,
    Development,
}

impl Build {
    fn folder(self) -> &'static str {
        match self {
            Self::Release => "hotkey",
            Self::Development => "hotkey-dev",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathError {
    /// `HOTKEY_CONFIG_DIR` is set to a path that is not absolute.
    RelativeOverride,
    /// No home or application-data directory is known.
    NoBaseDirectory,
}

impl fmt::Display for PathError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::RelativeOverride => "HOTKEY_CONFIG_DIR must be an absolute path",
            Self::NoBaseDirectory => "no home directory is known",
        })
    }
}

impl std::error::Error for PathError {}

/// The configuration directory for this process.
///
/// # Errors
///
/// [`PathError::RelativeOverride`] when `HOTKEY_CONFIG_DIR` is relative, and
/// [`PathError::NoBaseDirectory`] when no base directory can be found.
pub fn config_dir(build: Build) -> Result<PathBuf, PathError> {
    resolve(build, cfg!(windows), |name| std::env::var_os(name))
}

/// An absolute, non-empty path from an environment variable.
fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty() && Path::new(path).is_absolute())
}

fn resolve(
    build: Build,
    windows: bool,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, PathError> {
    if let Some(set) = variable(OVERRIDE_VARIABLE).filter(|value| !value.is_empty()) {
        return absolute(Some(set)).ok_or(PathError::RelativeOverride);
    }
    let folder = build.folder();
    if windows {
        return absolute(variable("APPDATA"))
            .map(|base| base.join(folder))
            .ok_or(PathError::NoBaseDirectory);
    }
    if let Some(base) = absolute(variable("XDG_CONFIG_HOME")) {
        return Ok(base.join(folder));
    }
    absolute(variable("HOME"))
        .map(|home| home.join(".config").join(folder))
        .ok_or(PathError::NoBaseDirectory)
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! native {
        ($path:literal) => {{
            #[cfg(windows)]
            {
                concat!("C:", $path)
            }
            #[cfg(not(windows))]
            {
                $path
            }
        }};
    }

    fn variables<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    }

    #[test]
    fn the_override_names_the_directory_as_given_in_every_build() {
        let env = variables(&[
            ("HOTKEY_CONFIG_DIR", native!("/tmp/mine")),
            ("HOME", native!("/home/a")),
        ]);
        for build in [Build::Release, Build::Development] {
            assert_eq!(
                resolve(build, false, &env),
                Ok(PathBuf::from(native!("/tmp/mine")))
            );
        }
    }

    #[test]
    fn a_relative_override_is_refused_not_ignored() {
        let env = variables(&[
            ("HOTKEY_CONFIG_DIR", "relative/dir"),
            ("HOME", native!("/home/a")),
        ]);
        assert_eq!(
            resolve(Build::Release, false, env),
            Err(PathError::RelativeOverride)
        );
    }

    #[test]
    fn an_empty_override_is_the_same_as_none() {
        let env = variables(&[("HOTKEY_CONFIG_DIR", ""), ("HOME", native!("/home/a"))]);
        assert_eq!(
            resolve(Build::Release, false, env),
            Ok(PathBuf::from(native!("/home/a/.config/hotkey")))
        );
    }

    #[test]
    fn xdg_config_home_wins_over_home_when_absolute() {
        let env = variables(&[
            ("XDG_CONFIG_HOME", native!("/xdg")),
            ("HOME", native!("/home/a")),
        ]);
        assert_eq!(
            resolve(Build::Release, false, &env),
            Ok(PathBuf::from(native!("/xdg/hotkey")))
        );
        assert_eq!(
            resolve(Build::Development, false, &env),
            Ok(PathBuf::from(native!("/xdg/hotkey-dev")))
        );
    }

    #[test]
    fn a_relative_xdg_config_home_is_ignored() {
        let env = variables(&[("XDG_CONFIG_HOME", "xdg"), ("HOME", native!("/home/a"))]);
        assert_eq!(
            resolve(Build::Release, false, env),
            Ok(PathBuf::from(native!("/home/a/.config/hotkey")))
        );
    }

    #[test]
    fn home_is_the_fallback_and_a_development_build_gets_its_own_folder() {
        let env = variables(&[("HOME", native!("/Users/a"))]);
        assert_eq!(
            resolve(Build::Development, false, env),
            Ok(PathBuf::from(native!("/Users/a/.config/hotkey-dev")))
        );
    }

    #[test]
    fn windows_uses_the_application_data_directory() {
        let env = variables(&[
            ("APPDATA", native!("/Users/a/AppData/Roaming")),
            ("HOME", native!("/home/a")),
        ]);
        assert_eq!(
            resolve(Build::Release, true, env),
            Ok(PathBuf::from(native!("/Users/a/AppData/Roaming/hotkey")))
        );
    }

    #[test]
    fn no_base_directory_is_an_error() {
        assert_eq!(
            resolve(Build::Release, false, variables(&[])),
            Err(PathError::NoBaseDirectory)
        );
        assert_eq!(
            resolve(
                Build::Release,
                true,
                variables(&[("HOME", native!("/home/a"))])
            ),
            Err(PathError::NoBaseDirectory)
        );
    }
}
