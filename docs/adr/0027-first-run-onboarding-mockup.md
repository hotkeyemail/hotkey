# First-run onboarding mockup

Date: 2026-11-17

The user requested a first-run flow: a translucent welcome ("The Email Client For
What's Next") with an animated ASCII gradient, an account screen offering Gmail,
IMAP / SMTP and Outlook with a mocked sign-in, then theme and shortcut-layout steps.
It is a presentation mockup. The root route only provides UI preferences. A
pathless `_app` layout route owns the mail shell, its account/session/shortcut
loader and the `account`/`starred` search, and redirects to `/onboarding` until
setup finishes, so `/` and `/settings` live under it (`/_app/`, `/_app/settings`).
The `onboarding` route owns the steps and loads nothing mail-related; its shortcuts
step loads the stored configuration itself and saves through the typed command
rather than through the mail shell's shortcut provider, which is not mounted during
setup. Setup is keyboard-complete: Enter continues, Esc goes back (or cancels the
current sign-in phase), arrow keys move through lists and radio groups, and number
keys pick a provider. Key policy is the pure `stepKeyIntent` in `lib/onboarding`.
The window is nearly transparent (light tint over the native effect, with a soft
scrim behind the content), steps have no panels or progress bar, and the ASCII
backdrop ignores the pointer and fades out toward the window borders. The welcome
screen shows the application icon (`src-tauri/icons/icon.png`, imported directly so
there is one source). The mail shell fades in and its sidebar slides in whenever it
mounts. Finishing setup plays a handoff: the panel steps back, the backdrop flares,
and a view transition blooms the app outward from the window center through a
feathered mask while the setup view pushes forward and dissolves (`data-handoff` on
the document root selects the styles; WebKit view transitions and `@property` are
required, otherwise navigation is a plain cut). Opening setup uses the same
feathered bloom on the whole window, and the logo eases in. All of it is gated by
`lib/motion` (system reduced motion and the in-app animation toggle). The mocked sign-in is a pure state machine in `lib/onboarding` and is
labeled as a preview in the UI; no provider is contacted and nothing typed is sent
or stored. Theme and density use the existing session-only preferences. The chosen
shortcut preset and single-key switch stay an unacknowledged React buffer until the
existing typed `save_shortcuts` command succeeds. The ASCII backdrop is a 2D canvas
with a pre-rendered glyph atlas and no new dependency; it stops under reduced motion
or the in-app animation toggle.

Open decision: completion is session-only, so setup reappears after every restart.
A durable first-run flag belongs in desktop Rust preference storage and needs a
typed command and its own review before this ships. Real account creation also
depends on the M2 authentication work. Translucency relies on the existing native
window effect; reduced transparency uses solid surfaces. Text legibility over a
bright or busy wallpaper with the light tint has not been checked in the native
window.
