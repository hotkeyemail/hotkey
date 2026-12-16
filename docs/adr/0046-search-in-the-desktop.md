# Search in the desktop

Date: 2026-11-19

Engine search (FTS5, coverage-aware) now has an IPC and an interface, and the Unread
tab is engine-backed instead of filtering the loaded page.

- **Engine:** `PageRequest::unread_only` lists and counts only unread messages in
  `inbox` and `mailbox_page` (cursors are positions, so paging still works), and
  `Engine::search_filtered` adds the same filter to search. `search` is unchanged.
  The walk choice (arrival order or membership) follows the mailbox's size, not the
  filtered count. A mostly read, large mailbox with the Unread filter walks past the
  read messages; no unread index was added because it was not measured. Measure
  before adding one.
- **IPC:** `search_mail(accountId, query, limit 1-99, unreadOnly)` returns the newest
  matches, the sync coverage, `complete` (every message downloaded) and
  `moreAvailable` (an extra row beyond the limit was found). Queries over 256
  characters or limits outside 1-99 fail with `invalidSearch`. Query text is never
  logged or placed in an error. `rebuild_search_index(accountId)` exists for repairing
  a damaged index; no interface calls it yet. The engine has no paging for search, so
  results are the newest 50 and the interface asks for narrower words.
- **Route:** the inbox route takes `q` (trimmed, at most 256 characters) and
  `unread` (`true`) in its validated search. While `q` is present the list shows
  search results from the whole account, not the chosen mailbox. The search box
  applies about 250 ms after typing stops, on Enter at once, and Escape clears it. It
  replaces the history entry instead of adding one per pause. A failed search does
  not replace the screen with the route error page: the box and the failure stay on
  screen with Try again, and the previous results stay visible while the next ones load.
- **Coverage:** results carry a warning unless coverage is `complete`: nothing
  downloaded, only recent senders and subjects (message text cannot be searched yet),
  or older mail still downloading. This reads the engine's coverage. It does not say
  how many messages are missing; the engine has no such count.
- **Shortcut:** the `filter` command (page filter, `/`) is now `search` ("Search
  mail"), focusing the search box. Saved settings that used `filter` are read as
  `search` when loaded (`ShortcutConfig::from_stored_json`).
- **Not done:** result paging, search filters (sender, date, label), searching only
  within the chosen mailbox, a button for the index rebuild, and manual keyboard,
  VoiceOver and real Gmail checks of search.
