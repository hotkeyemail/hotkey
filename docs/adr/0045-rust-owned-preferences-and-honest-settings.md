# Rust-owned preferences and honest Settings

Date: 2026-11-19

- **Preference store:** `preferences.rs` (schema, limits, validation) and
  `preference_storage.rs` (file and IPC), modeled on the shortcut settings. One
  `preferences.json` in the app config directory, replaced atomically through the same
  routine as `shortcuts.json`. Theme, density, animations, sender icons, the two
  developer toggles and four engine settings are in it. IPC: `load_preferences`
  (values plus the accepted range of each engine setting) and `save_preferences`.
- **Invalid or unreadable file:** the app starts with the defaults rather than failing
  to open, and the next save replaces the file. This differs from shortcuts, where a bad
  file is an error, because nothing here is worth blocking the window for.
- **Engine settings and their limits:** undo window 0 to the engine's `MAX_UNDO_WINDOW`
  (now exported; 60 s), poll interval and uncertain re-check 15 s to 1 h, draft upload
  delay 1 to 300 s. Rust validates every value; the interface offers presets inside the
  reported limits. `send_draft` lost its `undo_window_seconds` argument and reads the
  saved preference, so the window applies to the next send. Sync workers read their
  settings when they start, so interval changes apply from the next launch (the Settings
  footnote says so); restarting running workers on every change was not worth the risk
  of interrupting a pass.
- **Theme without a flash:** the root route loads the preferences and app info before
  rendering, and the provider applies them in a layout effect, so the first paint has
  the saved theme. The window is also hidden until the first screen reports ready.
  Edits are shown at once and a failed save re-reads Rust's value.
- **One place for each toggle:** Compact and Animations live in Appearance (and in the
  onboarding appearance step, which shares the store); they were removed from General.
  The static "Typeface" tag is gone.
- **Sender icons:** the toggle stays, because the Google favicon lookup still exists
  and the setting still turns it off. It should be removed together with that lookup.
- **Debug-only developer surfaces:** a new `app_info` command reports the build profile
  (`cfg!(debug_assertions)`) and the version. The Developer section (renamed from Labs),
  the performance readout, the sync inspector and the palette's "Open developer tools"
  are available only when `debug_build` is true; a saved developer toggle has no effect
  in a release build. `developer_tools_available` was removed in favor of `app_info`.
- **Version:** the one source is the Cargo package version. `tauri.conf.json` no longer
  sets `version`, and the interface reads it from `app_info`.
- **Copy:** marketing taglines, the "Local preferences" and "Not connected" or "Coming
  soon" placeholders (notifications, launch at login), the synthetic-data statement and
  the literal "Safe defaults" rows were removed or rewritten to describe the current
  build. The credentials text now says the OS credential store in release builds and
  unencrypted development files in debug builds. "Check for updates" was removed until
  an updater exists.
- Not done: a manual run of the Settings screens. The sender-icon flag was removed
  with the lookup (see "Structured senders, snippets and the reader"); a stored
  preferences file that still has it no longer parses and falls back to the defaults.
