# User-editable config files

Date: 2026-11-20

Settings and shortcuts move out of `app_config_dir` JSON into two plain TOML files a
person can keep in a dotfiles repository. **This supersedes the storage location and
format in "Rust-owned preferences and honest Settings — 2026-11-19" and the "Specta
derives stay in the desktop adapter initially" note in the scaffold approval.** The
user chose each point below on 2026-11-20.

- **Files.** `config.toml` holds the portable settings: theme, density, animations,
  remote images and styles, mail notifications, sidebar layout, the developer toggles,
  the undo window and the three sync intervals. `shortcuts.toml` holds the shortcut
  `preset`, `singleKeys` and the sparse per-preset overrides. Each keeps its
  `version = 1` key and the 64 KiB cap. The last viewed account and the folded sidebar
  sections are machine-local (they hold local account ids), so they move to
  `state.json` in `app_config_dir`; their commands keep their names, and saving
  settings still never touches them. The old `preferences.json` and `shortcuts.json`
  are not read, moved or deleted: the app is in alpha and nothing is migrated.
- **Location.** `HOTKEY_CONFIG_DIR`, else `$XDG_CONFIG_HOME/hotkey` when absolute, else
  `$HOME/.config/hotkey` on macOS and Linux or `%APPDATA%\hotkey` on Windows.
  Development builds use `hotkey-dev` as the folder name, so `bun run dev` does not
  rewrite the files in a real dotfiles repository unless `HOTKEY_CONFIG_DIR` names
  that repository. The override applies to both builds.
- **A crate, not the desktop app.** `crates/dotfiles` (package `hotkey-dotfiles`) owns
  the file mechanics, the `Preferences` and `ShortcutConfig` schemas with their
  validation, the stores, the path rules and the default templates, so another front
  end can reuse them. It has no Tauri and no async runtime: blocking I/O, plain
  mutexes never held across an await. Desktop Rust keeps the IPC commands, the
  `spawn_blocking` wrappers and the mapping to the engine's sync settings.
  `AGENTS.md` says so. The crate does not depend on the engine, which would pull its
  storage stack into a reusable crate: it keeps the engine's defaults and the undo cap as
  constants, and a desktop test pins each one to the engine's own value. Generated
  TypeScript types come from an optional `specta`
  feature on the crate that the desktop app enables, so there is one schema and no
  mirrored copy to drift.
- **Symlinks.** A symlink to a regular file is followed, and the temporary file is
  written next to the real target before the rename, so a stow or chezmoi link
  survives. Only these two files follow links; the rest of the app's storage keeps
  refusing them.
- **Edits keep the person's file.** A save compares the submitted values with the
  in-use snapshot and applies only changed fields to a fresh disk read. Shortcut
  overrides removed from that snapshot are explicit removals; overrides newly added
  outside the app survive unrelated saves. `toml_edit` keeps comments, ordering and
  spacing, including comments inside binding arrays. Shortcut saves return the merged
  state, and delayed focus reloads cannot replace a newer cache update.
- **A broken file is never overwritten.** An invalid file (bad TOML, a value outside
  its limits, an unreadable or oversized file) runs on that file's defaults for the
  session, refuses saves to it, and shows a banner with the path and the key or line,
  never raw parser output. "Reset to defaults" first copies the file to `<file>.bak`,
  replacing an earlier regular backup but refusing a symlink at the backup path.
  Each file fails alone: a broken `shortcuts.toml` does not
  stop settings, and the reverse. Unknown keys are ignored and listed as a warning; a
  wrong value for a known key makes the file invalid.
- **Reloading without a watcher.** When the window regains focus the interface calls
  `reload_config`. Rust compares each file's bounded contents and metadata with its
  snapshot, so timestamp-preserving dotfiles edits are detected. It parses what changed
  and returns which files changed and their status; the query cache follows, and a short "Settings reloaded" notice (announced through a live
  region) appears only when something changed. No file watcher is added.
- **Default files.** Each file's template ships in the crate, shows every setting with
  its default and accepted range (every shortcut command, commented out), is written on
  first launch only when the file is missing, and is the file people copy from the
  repository. A test keeps each template parsing to the defaults and naming every
  field. A template that cannot be written (a read-only directory) is reported in the
  banner; the app still starts on the defaults.
- **Dependencies.** `toml_edit` for parsing and in-place edits, in the new crate only;
  see [dependency approvals](../dependency-records.md#dotfiles-crate-dependencies--2026-11-20).
