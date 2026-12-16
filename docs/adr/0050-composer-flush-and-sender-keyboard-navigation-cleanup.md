# Composer flush and sender, keyboard navigation, cleanup

Date: 2026-11-19

- **macOS window close — 2026-12-02:** Closing the main window hides it, keeping
  mail sync and the composer running. Reopening from the Dock restores the same
  window. Explicit quit and window close on other platforms use the draft flush below.
- **Flush on close and quit:** the composer's text is an unacknowledged React buffer, so
  Rust cannot save it. `quit_flush.rs` holds a window close or quit (both `CloseRequested`
  of the main window and an app-initiated `ExitRequested` with no exit code) while the page
  has said it is listening (`set_quit_flush_ready`), emits `quit-requested`, and exits when
  the page calls `finish_quit(saved)`. If the save failed the app stays open and the
  composer shows the failure; a page that never answers is abandoned after three seconds
  and the app exits; a repeated close or quit goes through at once. Without a listening page
  (first-run setup) nothing waits. Only the first request waits, tracked by an attempt
  number so an abandoned wait's timeout cannot cut a later one short. The state machine is
  unit-tested; no live quit (Cmd+Q, red button, Dock quit) was exercised by hand.
- **Sending account:** a new message can move between accounts in the composer (a native
  `<select>`: a Base UI Select portals outside a modal `<dialog>` and cannot be used there).
  The text is stored in the new account first and the old stored copy is discarded only
  after that is acknowledged, serialized with autosaves in `DraftSaver.changeAccount`, so
  the text is never held by neither. A failed store leaves the message where it was; a
  failed discard still moves it and says an earlier copy remains. A reply stays with the
  account it answers.
- **Keyboard:** `goStarred`, `goSent`, `goDrafts`, `goTrash`, `switchAccount` and
  `openLabels` joined the Rust-owned schema (bindings regenerated). Go-to commands find the
  mailbox by fixed role in the viewed account's mailbox list; `switchAccount` goes to the
  next account (staying in Drafts when there). Superhuman and Gmail bind `G` then
  `S`/`T`/`D`/`#` and `L`; `Mod+Shift+O` switches account in every preset; Outlook leaves
  the single-key ones unbound. The Drafts list registers next, previous, first and last
  over its rows. Spam navigation is left to the Spam work.
- **Accessibility (static):** the active settings section and sidebar entry expose
  `aria-current`. `Dialog` no longer forwards the native `close` event to `onClose`, which
  could only report a close twice (Escape is already intercepted by `cancel`); every
  caller keeps its dialog open until it decides otherwise. Not checked with VoiceOver.
- **Removed:** twelve unused CSS rules; unused `packages/ui` exports (`Text`, the variant
  helpers, `SidebarGroupContent`, three `Select` parts, the Bell and Laptop icons and the
  `@hotkey/ui/lib` subpath); and **`storage_probe`**. The probe was evaluation-only and the
  real-schema storage gate (see "Storage gate passed") supersedes it, so its example,
  its SQL in `sqlx-prepare.sh` and its `.sqlx` entries are gone; its recorded numbers stay
  in `engine/storage.md` and cannot be reproduced without an earlier revision.
- **Kept deliberately:** `AccountLifecycle::credentials_rejected` keeps its
  `expect(dead_code)` outside tests: nothing calls it until a provider request reports a
  rejection, which needs the sync path to surface authorization failures. `resetOnboarding`
  is used by tests and the "replay setup" idea, so it stays.
- **Stale statements corrected:** the desktop README, roadmap, organization plan state
  table, onboarding "connected" copy and the Viewed account description.
