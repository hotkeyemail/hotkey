# Durable drafts in the desktop

Date: 2026-11-19

The desktop uses engine step 7 (drafts stored durably and kept in step with the
provider) in place of the session draft preview.

- **Removed:** the engine's `DraftPreview`, `SessionPreview`, `Session`,
  `update_draft` and `discard_draft`, their IPC commands and the `PreviewTooLarge` and
  `SessionUnavailable` errors with their mirrors. `ReplyMode` moved next to
  `draft_reply`.
- **IPC:** `save_draft`, `list_drafts`, `get_draft`, `discard_draft` and `send_draft`.
  Draft IDs cross as strings like outgoing IDs. `send_message` is gone: sending names a
  stored draft, so a composer is always backed by one. `undo_send` and
  `discard_outgoing` return the restored draft with its id.
- **Autosave:** a framework-independent `DraftSaver` in `lib/composer` keeps the text,
  saves about 600 ms after the last edit, when a field loses focus, on close and before
  sending, one save at a time. "Saving…" shows while changes are waiting or a save is
  in flight, "Saved on this device" after Rust acknowledged it, "Saved" when the drafts
  list reports `on_provider` and has been re-read since the last save. A failed save
  keeps the text, shows a safe message and offers Try again or Close without saving.
  Only failures are announced to assistive technology.
- **When a draft is created:** at the first edit or when sending, not when a reply
  opens, so an untouched reply or blank composer leaves nothing behind. This is a
  product choice; creating the stored draft on open is a one-line change in
  `DraftSaver`.
- **Closing and starting:** closing saves first and the composer stays open, showing
  why, if the save failed. No discard prompt: Discard is an explicit action that
  deletes the stored draft (and the provider copy). Starting a reply, or reopening a
  draft or an undone message, saves the message on screen first and refuses with a plain
  message if that fails.
- **A draft that vanished** (sent or discarded elsewhere) is stored again as a new draft
  when a save finds it gone, rather than losing the text.
- **Drafts view:** the Drafts sidebar entry opens `/drafts` (account in the validated
  search), listing the engine's stored drafts with the provider status and Discard. It
  does not use the Drafts-role mailbox's pages, which hold the provider's copies of the
  same drafts. The sidebar always offers Drafts, even for accounts whose provider lists
  no Drafts mailbox.
- Not done, on purpose: a keyboard command and arrow-key navigation for the drafts list,
  draft attachments, choosing the sending account in the composer, showing unsynced
  drafts in an account-removal confirmation (the desktop has no removal confirmation
  that shows `unsent_work`), and manual keyboard, VoiceOver, IME and real Gmail checks.
