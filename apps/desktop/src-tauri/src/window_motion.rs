//! The first-run opening animation, owned by Rust. The window fades in while it
//! grows slightly from its center to its full size. Animating the real window keeps
//! the glass material and shadow attached to it, which a webview-drawn panel could
//! not do.
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use hotkey_window_chrome::Size;
use tauri::WebviewWindow;

use crate::window_chrome::configured_window;

/// The window starts at this fraction of its full size.
const OPENING_SCALE: f64 = 0.9;
/// How quickly the animation closes in on its end, per second. The remaining gap
/// shrinks by a fixed fraction each moment, so the window leaves fast and settles
/// gently: about 95% of the way in `3 / rate` seconds.
const APPROACH_RATE: f64 = 8.0;
/// Progress this close to the end snaps to it, ending the endless tail of
/// ever-smaller steps.
const SNAP_REMAINDER: f64 = 0.004;
/// The window is fully opaque once this share of the animation has run, so it
/// appears quickly and spends the rest of the time settling into place.
const OPAQUE_AT_PROGRESS: f64 = 0.45;
const FRAME_INTERVAL: Duration = Duration::from_millis(16);
/// How long the window waits for the page to report it is ready before opening anyway,
/// so a page that never loads cannot keep the app invisible.
pub const PAGE_LOAD_PATIENCE: Duration = Duration::from_secs(3);
/// A stalled frame never advances the animation further than this much time would.
const MAX_FRAME_SECONDS: f64 = 0.1;

/// One step of exponential smoothing: moves `progress` toward `1.0` by a share of the
/// remaining gap that depends on elapsed time, not on how many frames ran.
fn advance(progress: f64, elapsed_seconds: f64) -> f64 {
    let remaining = 1.0 - progress;
    if remaining <= SNAP_REMAINDER {
        return 1.0;
    }
    let share = 1.0 - (-APPROACH_RATE * elapsed_seconds.min(MAX_FRAME_SECONDS)).exp();
    progress + remaining * share
}

fn size_at(progress: f64, full: Size) -> Size {
    let scale = OPENING_SCALE + (1.0 - OPENING_SCALE) * progress;
    Size {
        width: full.width * scale,
        height: full.height * scale,
    }
}

fn opacity_at(progress: f64) -> f64 {
    (progress / OPAQUE_AT_PROGRESS).min(1.0)
}

/// The size the configuration gives the window, which the animation ends on.
fn full_size(window: &WebviewWindow) -> Option<Size> {
    let config = configured_window(window)?;
    Some(Size {
        width: config.width,
        height: config.height,
    })
}

/// Makes sure the opening animation runs once, whichever of "the page rendered" and
/// "we waited long enough" happens first.
#[derive(Default)]
pub struct Opening {
    started: AtomicBool,
}

impl Opening {
    /// Opens `window` unless an earlier call already did.
    ///
    /// # Errors
    /// Returns the error from showing the window.
    pub fn open_once(&self, window: &WebviewWindow) -> tauri::Result<()> {
        if self.started.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        open_window(window)
    }
}

/// Shows the window with its opening animation, called once the page is ready so the
/// window does not open empty and then wait for its content. The window starts invisible and
/// slightly small, centered, and is shown only once it is in that state so nothing
/// appears at the wrong size. If the animation cannot be set up the window is
/// shown plainly: the animation is cosmetic.
///
/// # Errors
/// Returns the error from showing the window.
fn open_window(window: &WebviewWindow) -> tauri::Result<()> {
    let Some(full) = full_size(window) else {
        return window.show();
    };
    // Center at the full size first, then shrink around that center: sizing the
    // window and then centering it would center on a size not yet applied.
    let _ = window.center();
    let prepared = hotkey_window_chrome::set_opacity(window, 0.0)
        .and_then(|()| hotkey_window_chrome::resize_around_center(window, size_at(0.0, full)));
    if prepared.is_err() {
        let _ = hotkey_window_chrome::set_opacity(window, 1.0);
        return window.show();
    }
    window.show()?;
    let _ = window.set_focus();
    play(window.clone(), full);
    Ok(())
}

/// The frontend calls this once its first screen has rendered, so the window opens
/// together with its content rather than as an empty frosted pane.
#[tauri::command]
#[specta::specta]
pub fn window_ready(window: WebviewWindow, opening: tauri::State<'_, Opening>) {
    // Showing can only fail if the window is already gone, and there is no one to tell.
    let _ = opening.open_once(&window);
}

/// Runs the animation on a background thread. It stops early only if the window
/// goes away, and always leaves the window opaque and at full size.
fn play(window: WebviewWindow, full: Size) {
    thread::spawn(move || {
        let mut progress = 0.0;
        let mut last_frame = Instant::now();
        while progress < 1.0 {
            thread::sleep(FRAME_INTERVAL);
            let now = Instant::now();
            let elapsed = now.duration_since(last_frame).as_secs_f64();
            last_frame = now;
            progress = advance(progress, elapsed);
            let applied =
                hotkey_window_chrome::resize_around_center(&window, size_at(progress, full))
                    .and_then(|()| {
                        hotkey_window_chrome::set_opacity(&window, opacity_at(progress))
                    });
            if applied.is_err() {
                // The window is gone, or no longer reachable; make sure it is not
                // left half transparent if it comes back.
                let _ = hotkey_window_chrome::set_opacity(&window, 1.0);
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 0.016;
    const FULL: Size = Size {
        width: 1200.0,
        height: 720.0,
    };

    #[test]
    fn progress_only_moves_forward_and_never_overshoots() {
        let mut progress = 0.0;
        for _ in 0..200 {
            let next = advance(progress, FRAME);
            assert!(next >= progress, "moved backward");
            assert!(next <= 1.0, "overshot the end");
            progress = next;
        }
    }

    #[test]
    fn the_first_steps_are_the_largest() {
        let first = advance(0.0, FRAME);
        let second = advance(first, FRAME) - first;
        assert!(first > second);
    }

    #[test]
    fn it_finishes_exactly_in_under_a_second() {
        let mut progress = 0.0;
        let mut seconds = 0.0;
        while progress < 1.0 {
            progress = advance(progress, FRAME);
            seconds += FRAME;
            assert!(seconds < 1.0, "still running after a second");
        }
    }

    #[test]
    fn speed_depends_on_elapsed_time_not_on_frame_count() {
        let one_long_frame = advance(0.0, 0.032);
        let two_short_frames = advance(advance(0.0, 0.016), 0.016);
        assert!((one_long_frame - two_short_frames).abs() < 1e-9);
    }

    #[test]
    fn a_stalled_frame_cannot_jump_to_the_end() {
        assert!(advance(0.0, 60.0) < 1.0 - SNAP_REMAINDER);
    }

    #[test]
    fn the_window_starts_slightly_smaller_and_ends_at_full_size() {
        let start = size_at(0.0, FULL);
        assert_eq!(start.width, FULL.width * OPENING_SCALE);
        assert!(start.height < FULL.height);
        assert_eq!(size_at(1.0, FULL), FULL);
    }

    #[test]
    fn the_window_starts_invisible_and_is_opaque_before_the_end() {
        assert_eq!(opacity_at(0.0), 0.0);
        assert_eq!(opacity_at(OPAQUE_AT_PROGRESS), 1.0);
        assert_eq!(opacity_at(1.0), 1.0);
        assert!(opacity_at(0.2) > 0.0 && opacity_at(0.2) < 1.0);
    }
}
