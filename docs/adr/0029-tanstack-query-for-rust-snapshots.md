# TanStack Query for Rust snapshots

Date: 2026-11-18

The user approved adopting TanStack Query (see
[dependency approval](../dependency-records.md#tanstack-query-tanstackreact-query))
ahead of the research note's M1 recommendation. Router keeps navigation, validated
search state, route composition and loading/error/not-found recovery. Query holds
replaceable snapshots of Rust data; Rust stays authoritative for mail rules,
persistence and retries. Query caches are never persisted or used as an outbox.

- One `QueryClient` per app (`lib/query`) is passed through Router context and
  `QueryClientProvider`. Policy: `networkMode: "always"` (local IPC must work while
  the browser reports offline), no query or mutation retries, no refetch on focus,
  reconnect or failed remount. Resources set their own freshness.
- `lib/mail` owns keys, query options and session commands for accounts, the
  global session preview and inbox pages (`["mail", accountId, "inbox", {offset,
  limit}]`). `lib/shortcuts/storage.ts` owns the stored shortcut configuration;
  `lib/developer-tools` owns build eligibility. Components use these; they do not
  call generated read commands or write cache keys themselves.
- Loaders prefetch/ensure the same query options components subscribe to. The
  `_app` layout prefetches without throwing, so one failed snapshot keeps the shell
  usable; route retry refetches only failed snapshots. The inbox loader returns
  the resolved `{ accountId, offset }` so the screen subscribes to exactly that page.
- Session commands (star, reply preparation, draft update) share one mutation
  scope so Rust's snapshots apply in order, cancel older in-flight session reads,
  and replace the cached snapshot with the command's response instead of
  reloading. A transport failure (`DesktopTransportError`, a new typed subclass of
  the sanitized request error) may follow a committed command, so it triggers a
  session re-read rather than a retry. The shortcut save replaces the cached
  configuration only after Rust acknowledges it.
- Freshness: accounts, session and shortcuts are cached indefinitely because only
  their own commands change them. Inbox pages are fresh for 30 s and dropped 60 s
  after leaving the screen, bounding message bodies held in webview memory. Replace
  time-based inbox freshness with scoped Rust change events once Rust emits them.
- Not adopted: optimistic mail updates, Query devtools, cache persistence, infinite
  queries, or a Router–Query integration package. Opening developer tools and the
  bridge measurement remain direct commands because they change no cached data.
