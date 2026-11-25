//! Launch registration is persisted by the OS, not duplicated in config.toml.
use super::IntegrationError;
use serde::Serialize;
use specta::Type;
use tauri_plugin_autostart::ManagerExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum LoginState {
    Disabled,
    Enabled,
    #[cfg_attr(
        not(any(target_os = "macos", test)),
        expect(dead_code, reason = "shared IPC state for stale macOS registrations")
    )]
    NeedsRepair,
}

pub(super) trait LoginItem {
    fn state(&self) -> Result<LoginState, IntegrationError>;
    fn can_register(&self) -> bool;
    fn set_enabled(&self, enabled: bool) -> Result<(), IntegrationError>;
}

pub(super) fn apply(
    backend: &impl LoginItem,
    enabled: bool,
) -> Result<LoginState, IntegrationError> {
    if enabled && !backend.can_register() {
        return Err(IntegrationError::InstalledAppRequired);
    }
    backend.set_enabled(enabled)?;
    let actual = backend.state()?;
    if actual
        != if enabled {
            LoginState::Enabled
        } else {
            LoginState::Disabled
        }
    {
        return Err(IntegrationError::StartupUnconfirmed);
    }
    Ok(actual)
}

pub(super) struct NativeLogin(pub tauri::AppHandle);

impl NativeLogin {
    #[cfg(target_os = "macos")]
    fn registration(&self) -> Result<std::path::PathBuf, IntegrationError> {
        use tauri::Manager;
        Ok(self
            .0
            .path()
            .home_dir()
            .map_err(|_| IntegrationError::StartupUnavailable)?
            .join("Library/LaunchAgents/dev.hotkey.desktop.plist"))
    }

    #[cfg(target_os = "macos")]
    fn current_registration(&self) -> Result<bool, IntegrationError> {
        let file = self.registration()?;
        let size = std::fs::metadata(&file)
            .map_err(|_| IntegrationError::StartupUnavailable)?
            .len();
        if size > 65536 {
            return Ok(false);
        }
        let output = std::process::Command::new("/usr/bin/plutil")
            .args(["-extract", "ProgramArguments", "json", "-o", "-"])
            .arg(&file)
            .output()
            .map_err(|_| IntegrationError::StartupUnavailable)?;
        if !output.status.success() {
            return Ok(false);
        }
        let arguments = match serde_json::from_slice::<Vec<String>>(&output.stdout) {
            Ok(arguments) => arguments,
            Err(_) => return Ok(false),
        };
        let Some(program) = arguments.first() else {
            return Ok(false);
        };
        let current = std::env::current_exe()
            .and_then(|path| path.canonicalize())
            .map_err(|_| IntegrationError::StartupUnavailable)?;
        Ok(std::path::Path::new(program).canonicalize().ok().as_ref() == Some(&current))
    }
}

impl LoginItem for NativeLogin {
    fn state(&self) -> Result<LoginState, IntegrationError> {
        if !self
            .0
            .autolaunch()
            .is_enabled()
            .map_err(|_| IntegrationError::StartupUnavailable)?
        {
            return Ok(LoginState::Disabled);
        }
        #[cfg(target_os = "macos")]
        if !self.current_registration()? {
            return Ok(LoginState::NeedsRepair);
        }
        Ok(LoginState::Enabled)
    }

    fn can_register(&self) -> bool {
        let Ok(path) = std::env::current_exe() else {
            return false;
        };
        // The plugin writes XML without escaping its path. Do not acknowledge a
        // broken plist, or register a transient target/debug development binary.
        #[cfg(target_os = "macos")]
        let is_installed = path
            .ancestors()
            .any(|path| path.extension().is_some_and(|extension| extension == "app"));
        #[cfg(not(target_os = "macos"))]
        let is_installed = true;
        is_installed && !path.to_string_lossy().contains(['&', '<', '>'])
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), IntegrationError> {
        let manager = self.0.autolaunch();
        if enabled {
            manager.enable()
        } else {
            manager.disable()
        }
        .map_err(|_| IntegrationError::StartupUpdateFailed)?;
        #[cfg(target_os = "macos")]
        {
            let file = self.registration()?;
            if enabled {
                std::fs::File::open(&file)
                    .and_then(|file| file.sync_all())
                    .map_err(|_| IntegrationError::StartupUnconfirmed)?;
            }
            if let Some(parent) = file.parent().filter(|parent| parent.exists()) {
                std::fs::File::open(parent)
                    .and_then(|directory| directory.sync_all())
                    .map_err(|_| IntegrationError::StartupUnconfirmed)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    struct Fake {
        state: Cell<LoginState>,
        installed: bool,
        fail: bool,
        stale: bool,
    }
    impl LoginItem for Fake {
        fn state(&self) -> Result<LoginState, IntegrationError> {
            Ok(self.state.get())
        }
        fn can_register(&self) -> bool {
            self.installed
        }
        fn set_enabled(&self, enabled: bool) -> Result<(), IntegrationError> {
            if self.fail {
                return Err(IntegrationError::StartupUpdateFailed);
            }
            if !self.stale {
                self.state.set(if enabled {
                    LoginState::Enabled
                } else {
                    LoginState::Disabled
                });
            }
            Ok(())
        }
    }
    fn fake() -> Fake {
        Fake {
            state: Cell::new(LoginState::Disabled),
            installed: true,
            fail: false,
            stale: false,
        }
    }
    #[test]
    fn enable_disable_and_moved_app_repair_use_the_os_record() {
        let backend = fake();
        assert_eq!(apply(&backend, true), Ok(LoginState::Enabled));
        backend.state.set(LoginState::NeedsRepair);
        assert_eq!(apply(&backend, true), Ok(LoginState::Enabled));
        assert_eq!(apply(&backend, false), Ok(LoginState::Disabled));
    }
    #[test]
    fn failed_or_unconfirmed_registration_is_never_acknowledged() {
        let backend = Fake {
            fail: true,
            ..fake()
        };
        assert_eq!(
            apply(&backend, true),
            Err(IntegrationError::StartupUpdateFailed)
        );
        assert_eq!(backend.state.get(), LoginState::Disabled);
        let backend = Fake {
            stale: true,
            ..fake()
        };
        assert_eq!(
            apply(&backend, true),
            Err(IntegrationError::StartupUnconfirmed)
        );
        let backend = Fake {
            installed: false,
            ..fake()
        };
        assert_eq!(
            apply(&backend, true),
            Err(IntegrationError::InstalledAppRequired)
        );
        assert_eq!(apply(&backend, false), Ok(LoginState::Disabled));
    }
}
