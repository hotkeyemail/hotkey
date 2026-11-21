use std::fmt;
use std::str::FromStr;

/// An operating system an update can target, named as the Tauri updater names it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Target {
    Darwin,
}

/// A processor architecture, named as the Tauri updater names it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Arch {
    Aarch64,
    X86_64,
}

/// A supported target and architecture pair.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Platform {
    pub target: Target,
    pub arch: Arch,
}

/// The target or architecture is not one Hotkey ships for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlatformError;

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unsupported target or architecture")
    }
}

impl std::error::Error for PlatformError {}

impl FromStr for Target {
    type Err = PlatformError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "darwin" => Ok(Self::Darwin),
            _ => Err(PlatformError),
        }
    }
}

impl FromStr for Arch {
    type Err = PlatformError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "aarch64" => Ok(Self::Aarch64),
            "x86_64" => Ok(Self::X86_64),
            _ => Err(PlatformError),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Arch, Target};

    #[test]
    fn parses_updater_names() {
        assert_eq!("darwin".parse(), Ok(Target::Darwin));
        assert_eq!("aarch64".parse(), Ok(Arch::Aarch64));
        assert_eq!("x86_64".parse(), Ok(Arch::X86_64));
    }

    #[test]
    fn rejects_platforms_hotkey_does_not_ship() {
        for text in ["", "windows", "linux", "Darwin", "macos"] {
            assert!(text.parse::<Target>().is_err(), "accepted {text:?}");
        }
        for text in ["", "arm64", "i686", "AARCH64"] {
            assert!(text.parse::<Arch>().is_err(), "accepted {text:?}");
        }
    }
}
