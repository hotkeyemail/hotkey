//! Native window appearance, owned by Rust. First-run setup is a button-free glass
//! window from the moment it appears; the mail app uses the sidebar material with
//! the standard buttons.
use hotkey_window_chrome::Inset;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{
    Manager, WebviewWindow,
    utils::config::{WindowConfig, WindowEffectsConfig},
    window::{Effect, EffectState, EffectsBuilder},
};

/// Corner radius, in points, of the setup panel the webview draws. The glass
/// material is clipped to the same radius so the blur follows the panel's shape.
const SETUP_PANEL_RADIUS: f64 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum WindowChrome {
    /// Blurred glass behind the webview's panel, without window buttons.
    Setup,
    /// Sidebar material behind the webview, with the standard window buttons.
    App,
}

#[derive(Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WindowChromeError {
    Unavailable,
}

/// Native material behind the webview.
fn effects_for(chrome: WindowChrome) -> WindowEffectsConfig {
    match chrome {
        WindowChrome::Setup => EffectsBuilder::new()
            .effect(Effect::Popover)
            .state(EffectState::Active)
            .radius(SETUP_PANEL_RADIUS)
            .build(),
        WindowChrome::App => EffectsBuilder::new()
            .effect(Effect::Sidebar)
            .state(EffectState::FollowsWindowActiveState)
            .build(),
    }
}

fn buttons_visible(chrome: WindowChrome) -> bool {
    chrome == WindowChrome::App
}

/// The window's entry in `tauri.conf.json`.
pub fn configured_window(window: &WebviewWindow) -> Option<WindowConfig> {
    let config = window.app_handle().config();
    config
        .app
        .windows
        .iter()
        .find(|candidate| candidate.label == window.label())
        .cloned()
}

/// The button position from the window's configuration, so the app keeps the layout
/// its header was designed around.
fn configured_inset(window: &WebviewWindow) -> Option<Inset> {
    let window_config = configured_window(window)?;
    let position = window_config.traffic_light_position.as_ref()?;
    Some(Inset {
        x: position.x,
        y: position.y,
    })
}

/// Applies `chrome` to `window`. Both parts are attempted even if one fails, so a
/// partial failure never leaves the window without any usable controls.
pub fn apply(window: &WebviewWindow, chrome: WindowChrome) -> Result<(), WindowChromeError> {
    let buttons = hotkey_window_chrome::set_buttons_visible(
        window,
        buttons_visible(chrome),
        configured_inset(window),
    );
    let effects = window.set_effects(Some(effects_for(chrome)));
    if buttons.is_err() || effects.is_err() {
        return Err(WindowChromeError::Unavailable);
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn set_window_chrome(
    window: WebviewWindow,
    chrome: WindowChrome,
) -> Result<(), WindowChromeError> {
    apply(&window, chrome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_is_glass_with_the_panel_radius_and_no_buttons() {
        let effects = effects_for(WindowChrome::Setup);
        assert_eq!(effects.effects, vec![Effect::Popover]);
        assert_eq!(effects.radius, Some(SETUP_PANEL_RADIUS));
        assert!(!buttons_visible(WindowChrome::Setup));
    }

    #[test]
    fn app_uses_the_sidebar_material_and_shows_buttons() {
        let effects = effects_for(WindowChrome::App);
        assert_eq!(effects.effects, vec![Effect::Sidebar]);
        assert!(buttons_visible(WindowChrome::App));
    }
}
