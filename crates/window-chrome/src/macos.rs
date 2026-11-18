use std::ptr::NonNull;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSWindow, NSWindowButton};
use tauri::{Runtime, WebviewWindow};

use crate::{ChromeError, Inset, Size};

const BUTTONS: [NSWindowButton; 3] = [
    NSWindowButton::CloseButton,
    NSWindowButton::MiniaturizeButton,
    NSWindowButton::ZoomButton,
];

pub(crate) fn set_buttons_visible<R: Runtime>(
    window: &WebviewWindow<R>,
    visible: bool,
    inset: Option<Inset>,
) -> Result<(), ChromeError> {
    on_main_thread(window, move |ns_window| {
        apply_buttons(ns_window, visible, inset);
    })
}

pub(crate) fn resize_around_center<R: Runtime>(
    window: &WebviewWindow<R>,
    size: Size,
) -> Result<(), ChromeError> {
    on_main_thread(window, move |ns_window| {
        let mut frame = ns_window.frame();
        frame.origin.x += (frame.size.width - size.width) / 2.0;
        frame.origin.y += (frame.size.height - size.height) / 2.0;
        frame.size.width = size.width;
        frame.size.height = size.height;
        ns_window.setFrame_display(frame, true);
    })
}

pub(crate) fn set_opacity<R: Runtime>(
    window: &WebviewWindow<R>,
    opacity: f64,
) -> Result<(), ChromeError> {
    on_main_thread(window, move |ns_window| {
        ns_window.setAlphaValue(opacity.clamp(0.0, 1.0));
    })
}

/// Runs `change` against the window's `NSWindow` on the main thread, immediately
/// when already there and queued otherwise. These changes are cosmetic and nothing
/// on the main thread can act on a failure, so a queued result is dropped.
fn on_main_thread<R, F>(window: &WebviewWindow<R>, change: F) -> Result<(), ChromeError>
where
    R: Runtime,
    F: FnOnce(&NSWindow) + Send + 'static,
{
    if MainThreadMarker::new().is_some() {
        return with_ns_window(window, change);
    }
    let queued_window = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = with_ns_window(&queued_window, change);
        })
        .map_err(|_| ChromeError::Unavailable)
}

/// Must run on the main thread; verified here rather than assumed from the caller.
fn with_ns_window<R: Runtime>(
    window: &WebviewWindow<R>,
    change: impl FnOnce(&NSWindow),
) -> Result<(), ChromeError> {
    let _main_thread = MainThreadMarker::new().ok_or(ChromeError::Unavailable)?;
    let pointer = window.ns_window().map_err(|_| ChromeError::Unavailable)?;
    let ns_window = NonNull::new(pointer.cast::<NSWindow>()).ok_or(ChromeError::Unavailable)?;
    // SAFETY: `ns_window()` returns the `NSWindow` that backs `window`, which stays
    // alive at least as long as the `&WebviewWindow` borrowed here. We are on the
    // main thread (checked above), where AppKit objects may be used, and only a
    // shared reference is created: every method called on it takes `&self`.
    let ns_window = unsafe { ns_window.as_ref() };
    change(ns_window);
    Ok(())
}

fn apply_buttons(ns_window: &NSWindow, visible: bool, inset: Option<Inset>) {
    for button in BUTTONS {
        if let Some(control) = ns_window.standardWindowButton(button) {
            control.setHidden(!visible);
        }
    }
    if let (true, Some(inset)) = (visible, inset) {
        place_buttons(ns_window, inset);
    }
}

/// Positions the buttons like Tauri's `trafficLightPosition` does at window creation.
///
/// Tao only applies that inset while its own view redraws, and AppKit resets the
/// buttons when the window chrome changes underneath it, so a window whose buttons
/// were hidden and shown again has to restore it. This mirrors tao's own placement:
/// the title-bar container is resized to the button height plus `inset.y` and the
/// buttons are laid out from `inset.x` at their existing spacing.
fn place_buttons(ns_window: &NSWindow, inset: Inset) {
    let (Some(close), Some(miniaturize), Some(zoom)) = (
        ns_window.standardWindowButton(NSWindowButton::CloseButton),
        ns_window.standardWindowButton(NSWindowButton::MiniaturizeButton),
        ns_window.standardWindowButton(NSWindowButton::ZoomButton),
    ) else {
        return;
    };
    // SAFETY: `superview` is only marked unsafe because the binding cannot prove the
    // view hierarchy is unchanged while the result is used. We are on the main thread
    // (callers check), the buttons are alive for this call, and the returned views are
    // retained and used immediately below without running other code that could
    // restructure the title bar.
    let title_bar = unsafe { close.superview().and_then(|view| view.superview()) };
    let Some(title_bar) = title_bar else {
        return;
    };

    let close_frame = close.frame();
    let mut title_bar_frame = title_bar.frame();
    title_bar_frame.size.height = close_frame.size.height + inset.y;
    title_bar_frame.origin.y = ns_window.frame().size.height - title_bar_frame.size.height;
    title_bar.setFrame(title_bar_frame);

    let spacing = miniaturize.frame().origin.x - close_frame.origin.x;
    for (index, button) in [close, miniaturize, zoom].into_iter().enumerate() {
        let mut origin = button.frame().origin;
        origin.x = inset.x + (index as f64) * spacing;
        button.setFrameOrigin(origin);
    }
}
