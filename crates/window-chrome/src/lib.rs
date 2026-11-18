//! Window chrome that Tauri does not expose.
//!
//! Tauri can create a macOS window without a title bar but has no API to hide the
//! close, minimize and zoom buttons of an existing one, and recreating the window
//! to change them would lose its overlay title bar. Tauri also cannot resize a
//! window around its center in one step: moving and sizing are separate calls, so
//! an animated resize visibly tears. This crate wraps those AppKit calls behind
//! safe functions so the rest of the workspace can keep forbidding unsafe code. On
//! other platforms there are no buttons to hide, and resizing falls back to
//! Tauri's own size call.

use std::{error::Error, fmt};

#[cfg(target_os = "macos")]
#[allow(unsafe_code)] // The one audited FFI boundary; see the SAFETY note in the module.
mod macos;

/// Where the buttons sit, in points from the window's top-left corner: the same
/// meaning as Tauri's `trafficLightPosition`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inset {
    pub x: f64,
    pub y: f64,
}

/// A window size in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// The window could not be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeError {
    /// The native window was unavailable or the main thread could not be reached.
    Unavailable,
}

impl fmt::Display for ChromeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => formatter.write_str("the native window is unavailable"),
        }
    }
}

impl Error for ChromeError {}

/// Shows or hides the window's close, minimize and zoom buttons.
///
/// When showing, `inset` restores their configured position, which hiding and
/// re-styling the window can otherwise lose. A no-op on platforms without those
/// buttons. The change is applied on the main thread; when called from another
/// thread it is queued and this returns `Ok` once queued.
///
/// # Errors
/// Returns [`ChromeError::Unavailable`] if the native window cannot be reached.
pub fn set_buttons_visible<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
    visible: bool,
    inset: Option<Inset>,
) -> Result<(), ChromeError> {
    #[cfg(target_os = "macos")]
    {
        macos::set_buttons_visible(window, visible, inset)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, visible, inset);
        Ok(())
    }
}

/// Resizes the window to `size` while keeping its center where it is, in a single
/// native step so that calling it every frame animates without tearing.
///
/// Like [`set_buttons_visible`], the change is applied on the main thread; from
/// another thread it is queued and this returns `Ok` once queued.
///
/// # Errors
/// Returns [`ChromeError::Unavailable`] if the native window cannot be reached.
pub fn resize_around_center<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
    size: Size,
) -> Result<(), ChromeError> {
    #[cfg(target_os = "macos")]
    {
        macos::resize_around_center(window, size)
    }
    #[cfg(not(target_os = "macos"))]
    {
        window
            .set_size(tauri::LogicalSize::new(size.width, size.height))
            .map_err(|_| ChromeError::Unavailable)
    }
}

/// Sets the whole window's opacity, shadow included: `0.0` is invisible and `1.0`
/// opaque. Lets a window fade in as it grows. A no-op where the platform has no
/// window-level opacity; the window is then simply shown at full opacity.
///
/// Applied on the main thread like the other calls here.
///
/// # Errors
/// Returns [`ChromeError::Unavailable`] if the native window cannot be reached.
pub fn set_opacity<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
    opacity: f64,
) -> Result<(), ChromeError> {
    #[cfg(target_os = "macos")]
    {
        macos::set_opacity(window, opacity)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, opacity);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_describe_themselves_without_exposing_internals() {
        assert_eq!(
            ChromeError::Unavailable.to_string(),
            "the native window is unavailable"
        );
    }
}
