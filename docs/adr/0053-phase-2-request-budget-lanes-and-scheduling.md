# Phase 2: request budget, lanes and scheduling

Date: 2026-11-19

Accepted as the implementation of Phase 2 in the
engine completion plan; evidence in
engine-phase2-evidence.md. It refines the plan in these
ways:

- **The budget mechanism is in the engine, the costs are in the adapter.**
  `hotkey_engine::budget` holds `Lane` and `RequestBudget`, a provider-neutral token
  bucket; the Gmail adapter owns one per account and charges the quota table's costs.
  The earlier decision put the limiter "in the Gmail adapter". Only the cost model is
  provider-specific, and an IMAP adapter would otherwise copy the mechanism.
- **Lanes by handle.** `MailProvider::with_lane` returns a handle whose reads use a
  lane; anything that changes state is foreground whatever the handle. A provider that
  ignores lanes returns `None` and is used as is. `set_request_budget(percent)`
  moves the share of the allowance (80% steady, 90% during phases A and B).
- **Adaptive rate.** A throttling answer halves the rate (floor a tenth), pauses the
  non-foreground lanes for `Retry-After` or 5 s doubling to 120 s, and the rate climbs
  10% of normal per 20 quiet seconds (the plan said per minute: a stray 429 should not
  cost minutes). Foreground may borrow up to two bursts of debt. The bucket holds 300
  units, so a minute carries at most 300 plus its share of the refill: under 6,000 even
  at 90%.
- **Places in flight.** Four per account with the background lanes limited to three, so
  one is always free for the person; sixteen per process bound blocking threads.
- **Throttled reads are repeated, writes never.** A throttled Gmail read waits and is
  tried again up to four times in all; a throttled write is reported to its caller,
  which knows whether repeating it is safe (a send never is).
- **One worker, three lanes, independent schedules.** Foreground (outbox, sends,
  drafts, bodies the person opened), incremental (mailboxes, counts, changes) and
  history each have their own due time and backoff. History runs in steps and is
  cancelled the moment foreground work, a wake-up or an incremental check is due;
  incremental is cancelled for foreground work only. Cancelling is safe because every
  write is a transaction and a replayed step skips what is stored. A recorded change
  wakes the foreground lane only; a push that did something makes incremental due, which
  is the pull after the push.
- **Events.** `Retrying` is announced for foreground and incremental failures only: a
  throttled or slow history is not the connection failing, and the request counters show
  it. `Synchronized` follows an incremental success or a recovered foreground; history
  steps emit none (stored mail reaches the list through the store's own notifications).
- **History in the provider's order.** Gmail encodes its order in the page token
  (`<segment>:<Gmail's token>`): Inbox, Sent, everything else without Spam and Trash,
  then Spam, then Trash. The engine pages `list` and never sees segments. A token this
  adapter did not make is `PageExpired`, which restarts the listing. Inbox and Sent are
  listed again inside "everything else" on purpose: a stale search index must never make
  a message look absent, because a complete listing is what removes local copies.
- **Phase B and C in the engine.** B downloads bodies of the newest `prioritized_bodies`
  messages; C fetches each remaining message once with its body, and a message stored
  with headers only gets its body when history reaches it. History skips what it holds
  unless the scope restarted after an expired cursor, when it refreshes known messages
  (migration 0014, `refresh_known`), which keeps the old repair after an expiry without
  paying 20 units a message on a first sync.
- **Downloads run a few at a time** with `JoinSet` (no new dependency); storage writes
  stay on the calling task, one transaction per message. `SyncSettings` gains
  `prioritized_bodies`, `fetch_concurrency` (3), `budget_percent` (80) and
  `first_run_budget_percent` (90); `backfill_pages_per_pass` now means steps of an
  explicit pass and zero still pauses downloads.
- **`Engine::synchronize_once` takes `&Arc<P>`**, because concurrent downloads own their
  provider handle. It runs foreground, incremental and one history step per
  `backfill_pages_per_pass`.
- **Tests.** The first-run timing is checked on the budget with a paused clock and the
  exact request mix, and the engine's own test asserts the mix. The scheduling tests run
  in real time against a quota-emulating provider with the allowance scaled up: SQLite
  runs on its own threads, and a paused clock jumps ahead whenever the runtime waits for
  them, which makes any elapsed-time measurement meaningless.
- **Dependency note.** No crate was added. The dev-dependencies of the engine and the
  Gmail adapter enable tokio's `test-util` feature (a feature of the approved tokio, no
  new package) for the paused-clock tests of the budget and the adapter's retries.
- **Not done.** A cost model for IMAP, concurrent counts requests, and the live
  acceptance run. (Lane attribution and the budget wait reached the inspector later, see
  the W6 and Phase 2 follow-up below.)
