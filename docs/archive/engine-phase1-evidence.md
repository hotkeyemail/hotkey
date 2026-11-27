# Engine Phase 1 evidence — 2026-11-19

Status: **Phase 1 closed as stable on 2026-11-19**, with the user’s explicit
acceptance of the missing pre-change live comparison. Local verification, the live
baseline and isolated quota observation pass.
This is not production acceptance. The [roadmap](../roadmap.md) remains the status index.

## Implemented

- Combined `heads` and `full` adapter reads; Gmail uses one metadata or raw call.
  Existing adapters have default implementations. Header snippets are bounded and
  saved atomically with the incomplete message; they are not body/search content.
- The first Gmail thread page covers at most 20 conversations. The subsequent
  newest-first Inbox header scan consumes at most 1,000 listed message references,
  with a durable page/count checkpoint independent of older history. A failed page
  replays idempotently; an expired page restarts the bounded listing.
- Provider conversation totals/unread counts during incomplete account coverage,
  with the outbox's confirmed-versus-visible thread projection. Complete coverage
  or unavailable counts falls back locally. Folder message counts are explicitly
  represented separately and are not substituted for conversation counts.
- Cursor recovery lists all remote references before removing absent local copies.
  A failure or page cycle before the end removes nothing. The reference set is
  in memory; a temporary-table spool for exceptionally large accounts is deferred.
- Conversation page queries use thread-first lookups rather than repeatedly scanning
  the mailbox; both page directions and unread filtering retain their behavior.
- Per-account numeric HTTP counters, estimated units, throttling, elapsed backoff,
  and bounded latency histogram, exposed through regenerated IPC and the inspector.
  Lane attribution belongs to Phase 2, when lanes exist.
- Provider-only count changes and fallback invalidate mail observers, so the
  sidebar/list cache refreshes even if no stored message changed.
- Quota/latency/fault HTTP emulation; regression fixtures for restart, recovery,
  count projection, shared threads, malformed MIME and a large attachment.
- A disposable, opt-in Google sign-in baseline and expanded 100,000-message
  conversation/search/unread storage measurement.

## Verification

- `bun run verify`: passed after the notification and conversation-query fixes:
  formatting, warnings-as-errors lint/Clippy, Rust tests, 246 frontend tests,
  generated binding drift and strict TypeScript. The later absolute-path guard in
  the measurement-only helper passed in the final release measurement.
- `apps/desktop/src-tauri/scripts/sqlx-prepare.sh --check`: passed after regeneration.
  Two SQLx metadata files were replaced with the two rewritten queries.
- `cargo test -p hotkey-gmail --locked --quiet`: passed (44 ordinary tests).
- Opt-in synthetic metadata benchmark: passed; Gmail Clippy passed.
- 100,050-message / 33,351-thread query, coverage, database and FTS integrity checks:
  passed using the preserved synthetic gate database. The query-plan fix and final
  timings are in [storage design](../engine/storage.md#phase-1-conversation-query-measurement--2026-11-19).
  The initial measurement assertion confused messages with threads; that harness
  assertion is fixed. A 62-message smoke run passed. The subsequent full import
  completed, but slow query sampling was stopped to fix its plan and re-measure
  against the same completed dataset. No new end-to-end import-rate result is claimed.
- Closure refresh: `bun run verify`, the release `measure_completed_gate_queries`
  check against the retained 100,050-message fixture, and SQLx metadata drift all
  passed. Persistent receipts: `target/phase1-final-verify.log`,
  `target/phase1-final-query.log`, `target/phase1-final-sqlx.log`. The first refresh
  was interrupted; the subsequent complete run exited successfully.
- The closure repeat measured search p95 at 221.5 ms, above the provisional 200 ms
  target, versus 173.1 ms in the earlier recorded run. That target is not reliably
  established by these samples. Phase 1 records the measurement; it does not close
  performance or native acceptance gates.
- `git diff --check` and final Rust formatting check: passed.
- Fresh Google baseline: **passed** after a successful sign-in callback. The initial
  header batch reached `History` at the 405-second sample, with 650 stored messages,
  989 requests, 16,317 estimated units, four rate-limit responses and 38,808 ms of
  retry backoff. Initial sign-in attempts had expired before any callback. A normal
  Hotkey process was running alongside part of this successful run; the user closed
  it, and process inspection confirmed exit. This run does not isolate the enforced
  quota or prove the five-minute first-run target.
- Isolated `live_google_quota_observation`: **passed**, after a fresh sign-in and
  61-second cooldown, with no normal Hotkey process. The first rate-limit response
  stopped issuance after 304 metadata requests / 6,080 estimated units in 33 seconds.
  All issued reads drained before the receipt. Latency histogram p50 upper bound
  250 ms, p95 upper bound 500 ms. This supports budgeting at the documented 6,000
  units, not relying on the console’s earlier 15,000 value. It does not independently
  prove an exact server threshold or distinguish every possible quota bucket.
  The helper uses no engine/mail database or provider writes; concurrency is four,
  the ceiling is 240 seconds / 2,400 requests, and a non-rate-limit read failure is
  reported as inconclusive.

The live baseline is post-change. No pre-change timing exists, so it cannot prove
an elapsed-time improvement relative to the earlier code. Synthetic HTTP tests
establish request reduction, not real Gmail throughput. The isolated observation
supports the conservative 6,000-unit budget. The five-minute Inbox target was
not demonstrated by this baseline; limiter/concurrency work remains Phase 2.

## Live baseline and quota observation

2026-11-19, Apple M2 / macOS 27.0.1, debug test build, maintainer account, fresh
Google sign-in and a disposable mail database. Only aggregate counters are retained.
The first header batch ended before the configured 1,000-reference ceiling, with
650 messages stored across the initial complete conversations and header imports.
No claim is made that 650 is the provider’s exact Inbox count.

| Elapsed after sign-in | Stored messages | Requests | Estimated units | Rate-limit responses | Backoff ms |
| --- | --- | --- | --- | --- | --- |
| 0 s | 0 | 0 | 0 | 0 | 0 |
| 15 s | 0 | 43 | 485 | 0 | 0 |
| 30 s | 21 | 80 | 2,230 | 0 | 0 |
| 60 s | 101 | 155 | 3,711 | 1 | 0 |
| 120 s | 201 | 290 | 5,759 | 4 | 16,903 |
| 210 s | 351 | 540 | 9,595 | 4 | 16,903 |
| 300 s | 501 | 723 | 12,057 | 4 | 16,903 |
| 360 s | 601 | 858 | 14,120 | 4 | 28,306 |
| 405 s | 650 | 989 | 16,317 | 4 | 38,808 |

Coverage was `History` at the 405-second sample. The test stopped the worker,
closed its database and removed temporary mail. Request latency histogram upper
bounds were p50 500 ms and p95 1,000 ms. Four rate-limit responses and later
additional temporary-failure backoff occurred, but the worker recovered and
completed the header checkpoint. A normal Hotkey process was present during the
initial portion; the user reported closing it, and its exit was verified. The
baseline is not an isolated quota experiment and does not establish a before/after
speedup or the five-minute first-run target.

The separate quota observation then ran without that process, after a new sign-in
and 61-second cooldown. It read one existing message’s metadata repeatedly, never
logged its identity or headers, and made no provider writes or local mail database.
At 15 seconds: 120 issued / 118 successful reads, 2,360 estimated units, no rate-limit
response. At 30 seconds: 270 issued / 268 successful, 5,360 units, no rate-limit
response. Final: 304 completed HTTP requests, 6,080 estimated units, one rate-limit
response, 33 seconds. The helper immediately stopped issuance on failure and drained
its remaining bounded reads. This is evidence to retain the 6,000-unit budget;
assuming the console’s previous 15,000 allowance would be unsafe for scheduling.

The local aggregate transcripts are retained under `target/phase1-live-baseline.log`
and `target/phase1-quota-observation.log`. They contain no message text, addresses,
provider identifiers or tokens. The documentation above is the durable evidence
record; generated transcripts and synthetic databases stay out of version control.

## Synthetic metadata benchmark

100 synthetic metadata reads, debug build, local HTTP server, 2 ms injected delay
per request, unthrottled budget. This isolates the adapter from SQLite and Gmail.

| Path | Requests | Estimated units | Elapsed |
| --- | --- | --- | --- |
| State, then headers | 200 | 4,000 | 952 ms |
| Combined heads | 100 | 2,000 | 442 ms |

Run `measure_metadata_round_trips` as described in development.md to replay a
measured latency. This run proves duplicate-request removal only; it is not a
first-Inbox timing acceptance or a substitute for the live baseline.

## Boundaries

The scheduler, limiter, concurrent fetches, foreground body lane, 500-body phase B,
and role-ordered single-raw phase C remain Phase 2. No external dependency was
added or approved by this work. No commit was created. Native inspector layout,
keyboard, VoiceOver, IME and HTML isolation were not verified by these checks.

## Phase 1 completion audit

Audited against the phase table and W1/S2/S6/S7/S8 in the accepted plan. The local
and live requirements passed; the user accepted the comparison deviation.

| Phase 1 requirement | Authoritative evidence | Result |
| --- | --- | --- |
| Request/unit/throttling/backoff/latency counters and inspector | `crates/gmail/src/metrics.rs`, HTTP instrumentation, generated `SyncSnapshot`, inspector; workspace verification | Locally verified; scheduler-lane attribution is Phase 2 |
| One metadata or raw fetch with state | `crates/gmail/src/fetch.rs`, `metadata_and_raw_each_use_one_request_and_keep_state`; synthetic metadata benchmark | Verified at adapter boundary |
| Bounded Inbox headers, snippets, checkpoint and replay | `inbox_header_batch_resumes_after_failure_and_restart_and_stops_at_limit`, header/snippet storage test, Gmail HTTP integration test | Locally verified; five-minute real-provider timing remains unverified |
| Provider conversation counts with pending edits and local fallback | `provider_counts_cover_unloaded_mail_and_project_queued_read_and_archive`, shared-thread and observer notification regressions | Locally verified; no live Gmail count comparison captured |
| Reconcile missing copies only after a complete listing | `failed_reconciliation_listing_keeps_even_copies_absent_from_the_first_page`, expired-cursor tests | Verified with synthetic providers |
| Quota/latency/fault emulation and MIME/thread/attachment fixtures | Ordinary Gmail emulator tests and `synthetic_large_thread_malformed_mime_and_attachment_survive_the_real_import_path` | Verified locally |
| Conversation/search/unread reads at 100,000 messages | Final release `measure_completed_gate_queries` receipt and storage-design results | Verified for 100,050 synthetic messages and 33,351 threads; warm OS cache |
| Fresh-sign-in live baseline and quota observation | Baseline passed at the 405-second sample; isolated read probe throttled after 6,080 estimated units | Recorded; use 6,000-unit budget, exact server configuration not claimed |
| Pre-change live timing comparison | No pre-change live receipt exists; user explicitly accepted closure with this limitation on 2026-11-19 | Accepted methodology deviation; no before/after speedup claimed |

The original audit found no live process after two expired sign-ins. The user later
confirmed that the page appeared and completed a fresh sign-in. The successful
baseline above supersedes that blocker. Workspace verification was repeated after
adding the isolated quota helper and passed. Browser preview availability did not
prevent the OS-launched Google flow from succeeding.

The user explicitly chose “Close Phase 1 with the comparison limitation documented”
on 2026-11-19. The missing pre-change comparison remains documented; it is not
replaced by an inferred speedup. The budget, throughput, lane-isolation and foreground-body
acceptance tests listed in the speed design depend on Phase 2's limiter/scheduler;
they are not claimed by this audit.
