# Sync visibility, stuck work and account removal in the desktop

Date: 2026-11-19

Accepted.

- **Sync snapshot and controls:** `sync_snapshot` (coverage, stored message count,
  downloads paused), `sync_account_now` and `set_downloads_paused` are thin commands
  over `Engine::sync_coverage`, `stored_message_count`, `backfill_paused`, `sync_now` and
  `set_backfill_paused`. The last completed pass is `lastSyncedAt` on the account
  status (session-only: it is not persisted, so a fresh launch says "Syncing…" until the
  first pass ends). The provider does not report how many messages remain, so first-sync
  progress is a count ("N messages downloaded so far"), never a percentage.
- **Sidebar:** one status line (syncing, up to date with time, paused, offline, sign-in
  needed, stopped), a check-now button, pause/resume while downloading, and a panel
  during the first download (coverage `notStarted` or `recentHeaders`). The shortcut
  `syncNow` ("Check for new mail", default `Mod+Shift+S`, in the Rust-owned schema) and
  its palette entry run the same command for the viewed account.
- **Persistent indicator:** `Engine::needs_attention` counts refused organizing
  operations and refused or uncertain sends per account (`needs_attention` command).
  An always-mounted live region in the sidebar shows a count and links to Settings →
  Accounts, where the account's Mail changes opens by itself and offers the existing
  Retry, Discard, Send again and Mark as sent. Change events refresh it. Uncertain
  organizing operations are not counted: Rust re-checks them itself and the person has
  no action for them.
- **Removal and disconnect:** both open a confirmation. It reads `Engine::unsent_work`
  fresh (`unsent_work` command) and lists the counts. Removal needs an explicit
  acknowledgement when anything is unsent, and also when the counts could not be read
  (the loss is then unknown, not zero). The result states whether Google revoked access
  or could not be reached (with where to finish it). A failed removal says the account
  may still be listed. Removing clears the account's cached mail snapshots.
- **Unavailable mailbox:** a page read failing with `sourceUnavailable` makes the inbox
  loader succeed with `mailUnavailable`, and the screen shows an inline state with Try
  again and Account settings. `DesktopRequestError` now carries Rust's failure `kind`
  (never shown) so callers can choose a recovery.
- **Organize undo:** `lastChange` moved from inbox state to the query cache, so it
  survives switching mailbox or account. The undo is still the request Rust returned for
  the durable operation, and Rust refuses it if the operation has moved on.
- **Status watcher leak (verified real):** `watch_account_status` spawned a task that
  only ended when sending failed, and a forgotten webview channel does not fail sends, so
  each layout mount (two under StrictMode) kept a task and hub subscription for the
  session. It now returns a listener ID, `unwatch_account_status` aborts the task, and
  the layout cleanup calls it (also when cleanup runs before the ID arrives).
- Not done: the engine has no "active channel", so sync-now wakes the account's worker
  rather than prioritizing a visible mailbox; sync detail is not persisted across
  launches; the new commands are listed in `build.rs` and the capability (the search,
  preference and app-info commands from other branches are not, as merged); no manual keyboard, VoiceOver or
  live Gmail checks were run.
