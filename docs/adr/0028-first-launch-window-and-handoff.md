# First-launch window and handoff

Date: 2026-11-18

The user asked for setup to open on an invisible or translucent window with no
traffic-light buttons, to grow open, and for a more dramatic handoff into the app.

Findings that shaped it: Tauri ignores `transparent: true` on macOS unless the
`macos-private-api` feature is enabled, so the window was never truly transparent;
and Tauri cannot hide the window buttons (see the
[approval](../dependency-records.md#macos-window-chrome-objc2--objc2-app-kit)).

Decisions. (1) Enable `macos-private-api` and `app.macOSPrivateApi`. Tradeoff: it
uses private WebKit API, which App Store review may reject; direct, notarized
distribution is unaffected. Revisit before any Mac App Store plan. (2) Rust owns the
native chrome: `set_window_chrome(setup | app)` clears or applies the sidebar window
effect and hides or shows the buttons; the window is created hidden, styled for setup
in the startup hook, then shown. The app window removes the config `windowEffects`
and the frontend asks for the `app` chrome when the mail layout mounts, so a missed
call cannot leave the app without buttons for long. Failures there are cosmetic and
never block the app. (3) During setup the webview draws the visible window: a
translucent, rounded, bordered panel that grows from a small rounded rectangle at
the center by animating `clip-path` and a frame together, so content is revealed
rather than squashed. The native window is a fixed 1200x720 rectangle; it does not
resize. (4) Finishing setup restores the app chrome, preloads the mail route during a
short leaving beat, then navigates through a view transition: the app blooms outward
from the center through a feathered mask while the setup view dissolves, and the
sidebar slides in.

Verification: a native macOS run (`tauri dev`) driven by synthetic key events showed
the transparent borderless setup window with its growth and logo, keyboard-only
navigation through every step, buttons returning at handoff, and the iris reveal into
the inbox, captured by screenshots. Not verified: sampled frame pacing of the
animations, behavior on other macOS versions, other platforms, VoiceOver, light/dark
wallpaper legibility (the panel is translucent without a blur, so busy wallpapers show
through faintly), or a release build. Not verified beyond the screenshots above: legibility on every wallpaper.

Follow-up, same day: the transparent panel was hard to read, so setup now adds a
native glass material (`Popover`, corner radius 14 to match the panel, always active)
once the panel has finished growing. The material covers the whole window, so
applying it earlier would show a blurred rectangle around the still-small panel;
`set_window_chrome` therefore has three modes: `setup` (transparent), `glass`, `app`.
The frontend requests `glass` after the grow animation (immediately when motion is
off) and skips it under reduced transparency, where the panel is solid. While glass
is active the CSS tint is lighter. Hiding and re-showing the traffic lights also lost
their configured position: tao only applies `trafficLightPosition` while its own view
redraws, and AppKit resets it on other chrome changes. `window-chrome` now re-applies
the configured inset (same placement as tao) whenever the buttons are shown, and the
configured y moved from 22 to 26 so the buttons centre on the sidebar toggle (both at
about 23.5 pt from the window top, measured on screen).

Second follow-up: (1) The glass is applied from the panel's own `animationend`, not a
timer. The opening animation starts at first paint, which can trail mounting while the
page loads, so a timer could blur the whole window while the panel was still small
(the panel then looked like it grew inside a frosted rectangle); without the animation
(reduced or disabled motion) it applies immediately. The blur still appears at once
rather than fading, because the native material cannot be faded. (2) The mail shell no
longer has its own fade-in. Its animation was switched off while `data-handoff` was set
and the marker is removed after the reveal, which re-enabled the animation and restarted
it from transparent, flashing the whole shell about a second after the reveal. The
sidebar slide remains and nothing there depends on the marker. (3) The app chrome is
requested once: the handoff and the mail layout both ask for it, and applying the
window material twice rebuilds it. Diagnosis of (2) and (3) is from reading the code;
the flash itself was not captured before the fix. After the fix, native captures every
~0.3 s for five seconds after the reveal showed a steady inbox with no dimming.

Third follow-up: the glass appearing suddenly on an invisible window looked wrong and
the CSS opening was slow, so the opening moved from the webview to the native window.
Setup has glass from the first frame (`WindowChrome` is `setup` = glass and button-free,
and `app`; the `glass` mode and the `animationend` trigger are gone) and the CSS
clip-path "window grow" is replaced by a short fade of the tint. A first version opened
the window small and grew it when the user pressed Continue; that was reverted, and the
window opens at its full configured size (1200x720) on the first page.

Opening animation (`window_motion.rs`): the window stays hidden until the frontend's
root layout reports it has rendered (`window_ready`), so it never opens as an empty
frosted pane; Rust shows it anyway after 3 s if that never arrives. It then starts
invisible at 90% of its size, centered, and fades in while growing to full size using
exponential smoothing: each 16 ms step closes a share of the remaining distance that
depends on elapsed time, so it leaves fast and settles gently (about 95% in a third of
a second). The staggered welcome content (logo, title, tagline, button) fades in with
it. Readiness is signalled on mount rather than after a paint because a hidden window
does not run animation frames, so waiting for one only ever fired the 3 s fallback.
Resizing and fading go through `window-chrome` (`resize_around_center`, one
`setFrame:display:` per step, and `set_opacity`): Tauri's size and position calls are
separate and tear when called every frame. The animation does not know the system's
reduced-motion setting (Rust cannot read it from here); it is a short, small scale.
Verified natively by screen recording: with the window hidden-then-shown it fades in
at full size with the content arriving together, and unit tests cover the easing. Not
verified: the smoothness of the per-frame resize and fade (the recording samples every
0.1 s), other macOS versions, other platforms, a release build, and how long the page
takes to render in a release build (3.5 s to first window in the debug build was the
fallback timeout, not rendering).

Fourth follow-up: choosing Dark on a light system left a light frosted panel behind
dark onboarding content, because the native material is drawn in the system
appearance, not the app theme. `UiPreferencesProvider` now calls `syncWindowTheme`,
which sets the native window theme to the chosen one (or back to the system's for
"system"), using Tauri's window API and the `core:window:allow-set-theme` permission.
Checked: typecheck, frontend tests and a debug Rust build. Not checked visually.
