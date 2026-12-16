# Continuous message list

Date: 2026-11-22

The user chose to replace the previous/next page footer with one continuous
timeline for every conversation list (single-account mailboxes, the unified "All
inboxes", unread-only, labels and folders). The engine's keyset cursors are
unchanged; this is a design decision, and implementation details are tracked
separately. Search keeps its explicit "Show more": its results are a bounded,
ranked set. The list stays a timeline; pressure to clear the inbox waits for any
later AI-assisted triage.

- **Orientation.** The footer keeps a quiet count ("125 of 8,431"). The bottom shows
  "You've reached the oldest message", or "Older mail is still syncing…" while any
  account in the list is still downloading older mail, including in "All inboxes".
- **Loading.** The next page loads ahead, about 10 rows before the end, so a normal
  session shows no loading state. A held key that outruns it stops the selection on
  the last loaded row under an inline "Loading…" row and never skips or wraps. A
  failed load shows an inline "Couldn't load older conversations" row with Try
  again; loaded rows and keyboard navigation keep working.
- **Stability.** New mail never moves scroll or selection; an "N new" indicator
  appears instead, and rows slide in directly only when the list is at the very top
  with nothing selected below. Loaded rows are never dropped while the list stays
  open; a list or filter change, or a refresh, resets it. Opening and closing a
  thread leaves the list unchanged; switching mailbox and returning starts at the
  newest row.
- **G then G (supersedes the "current list/page" wording above and in the
  [shortcut system](../shortcut-system.md)).** It selects and scrolls to the newest row,
  absorbs pending new mail, and keeps the loaded rows. It is the only keyboard route to
  the "N new" indicator; the indicator is also clickable. No shortcut is added.
- **Removing a row.** The selection moves to the next older row (the previous row at
  the end), the gap closes at once and undo restores the row in place. Exits animate
  in about 150–200 ms and overlap; animation never blocks input. New rows slide in at
  the top, older pages appear without animation, and reduced motion makes every
  change instant.
- **Accessibility.** The listbox exposes the true position and total ("120 of 8,431")
  to VoiceOver. Page loads are silent; load failure, the end and syncing states, and
  an archive with its undo are announced. Focus never moves when rows load.
- **Acceptance.** On the 100,000-message dataset while sync runs, J/K and scrolling
  show feedback within 50 ms with several thousand rows loaded, and held-key
  navigation does not reach the unloaded tail in normal use. Hardware, OS, build mode
  and dataset are recorded. Windowing of loaded rows is added only if these numbers
  fail.
