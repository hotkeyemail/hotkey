# User-editable config files

Date: 2026-11-20

Status: accepted

## Context

Settings and shortcuts lived in app-owned JSON files. People who keep their configuration in a dotfiles repository needed plain files they can edit, version and symlink without the app overwriting their work.

## Decision

- Settings live in `config.toml` and shortcuts in `shortcuts.toml`, each versioned and capped at 64 KiB. Machine-local state (the last viewed account and folded sidebar sections, which hold local account ids) lives in `state.json` in the app config directory and is never touched by a settings save. The earlier JSON files are not migrated, because the app is in alpha.
- The location is `HOTKEY_CONFIG_DIR`, else `$XDG_CONFIG_HOME/hotkey` when absolute, else `$HOME/.config/hotkey` on macOS and Linux or `%APPDATA%\hotkey` on Windows. Development builds use `hotkey-dev` so a dev run does not rewrite a real dotfiles repository unless the override names it.
- The `dotfiles` crate owns the schemas, validation, stores, path rules and default templates, with no Tauri and no async runtime and no dependency on the engine. Desktop Rust keeps the IPC commands and the mapping to engine sync settings. Generated TypeScript types come from an optional `specta` feature, so there is one schema.
- A symlink to a regular file is followed for these two files only, and the temporary file is written beside the real target, so stow or chezmoi links survive.
- A save applies only the fields the person changed to a fresh disk read, and `toml_edit` preserves comments, order and spacing. Overrides added outside the app survive unrelated saves.
- A broken file is never overwritten. It runs on that file's defaults for the session, refuses saves, and shows its path and the failing key or line. "Reset to defaults" first copies the file to `<file>.bak`. Each file fails alone. Unknown keys are ignored with a warning; a wrong value for a known key makes the file invalid.
- Edits are picked up when the window regains focus: Rust compares bounded contents and metadata with its snapshot, so timestamp-preserving edits are detected. No file watcher is used.
- Each file's default template ships in the crate, lists every setting with its default and range, and is written on first launch only when the file is missing.

## Consequences

The file format and names are a user-facing contract. `toml_edit` is approved for the `dotfiles` crate only ([dependency record](../dependency-records.md#dotfiles-crate-dependencies--2026-11-20)). The `dotfiles` crate keeps copies of the engine's defaults, and a desktop test pins each to the engine's value.
