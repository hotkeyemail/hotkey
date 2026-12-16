# Organizing commands in the desktop

Date: 2026-11-18

The user asked to wire the organizing commands into the desktop.

- `organize_message` is the single IPC command for archive, trash and read state.
  Keyboard shortcuts, the command menu and the reader toolbar all send it; the
  frontend re-reads the account's pages from Rust afterwards (also after a
  transport failure) and never predicts the change.
- Undo sends the engine's returned undo command. Only the latest recorded change
  is undoable, in the open inbox only; undoing is not itself undoable.
- New shortcut commands `toggleRead`, `markRead`, `markUnread` and `undo` extend
  the stored schema without a version change. Preset bindings follow the official
  references recorded in [shortcut-system.md](../shortcut-system.md); Outlook's
  Command+T and Command+Z are narrow exceptions to reserved-key validation.
- Not done: manual keyboard, VoiceOver and native checks of the new controls.
