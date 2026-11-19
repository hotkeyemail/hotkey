# Engine Phase 2 evidence — 2026-11-19

Status: **Phase 2 implemented and locally verified; not yet exercised against a live
Gmail account.** The first-run targets are proven on the request budget and on the
request mix the engine issues, not on Gmail's real latency and quota. This is not
production acceptance. The [roadmap](roadmap.md) remains the status index and the
[decision record](decisions.md#phase-2-request-budget-lanes-and-scheduling--2026-11-19)
lists where the implementation refined the [plan](engine-completion-plan.md).

## Implemented

- **Request budget** (`crates/engine/src/budget.rs`): a token bucket in the provider's
  units with three lanes. Foreground borrows up to two bursts of debt; incremental
  takes tokens when it has them; backfill leaves a reserve. A throttling answer halves
  the rate (floor a tenth), pauses the non-foreground lanes, and the rate climbs back
  10% per 20 quiet seconds. Cancelling a wait spends nothing.
- **Gmail adapter:** one budget per account charged at the documented costs, four
  requests in flight per account (three for the background lanes, one always free for
  the person) and sixteen per process, `Retry-After` honored, throttled reads repeated
  up to four times and writes never. `with_lane` hands the engine one handle per lane.
  History lists in the provider's order (Inbox, Sent, the rest, Spam, Trash) through
  the page token.
- **Engine scheduling:** foreground, incremental and history lanes with their own
  schedules and backoff. History runs in steps that are cancelled for anything more
  urgent; incremental is cancelled for the person's own work. A recorded change or an
  opened message wakes the foreground lane only; a push that did something makes
  incremental due.
- **First-run phases:** A (newest Inbox headers and snippets), B (bodies of the newest
  messages), C (everything else once, with its body, header-only messages upgraded),
  with the larger budget share during A and B. After an expired cursor history
  refreshes the messages it already holds (migration 0014).
- **Concurrent downloads** with `JoinSet` and no new dependency; storage writes stay
  one transaction per message on the calling task.
- **Events:** `Retrying` only for foreground and incremental failures; `Synchronized`
  after an incremental success or a recovered foreground.

## Verification

Run on the maintainer's Mac (Apple M2, macOS 27.0.1, debug test builds).

| Check | Result |
| --- | --- |
| `crates/engine/src/budget.rs` unit tests (15) | passed |
| Engine suite (`cargo test -p hotkey-engine`): 119 unit, integration suites, `phase2` (5) | passed |
| Gmail adapter suite (`cargo test -p hotkey-gmail`): 49 tests plus 3 opt-in | 49 passed |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | passed, no warnings |
| `apps/desktop/src-tauri/scripts/sqlx-prepare.sh` and `--check` | regenerated, no drift |
| `bun run verify` (formatting, lint and Clippy, Rust and frontend tests, binding drift, strict TypeScript) | passed, exit 0; receipt in `target/phase2-verify.log` (not committed) |

What the acceptance tests establish:

- **First-run timing** (`the_first_run_plan_fits_five_and_ten_minutes_inside_the_quota`,
  paused clock, no database): ten listing pages and 1,000 metadata reads finish within
  five minutes and 500 raw reads within ten, three at a time at the 90% share, and no
  sliding minute carries more than 6,000 units.
- **The engine issues that mix** (`a_run_asks_for_the_first_run_share_...`): 100
  metadata reads for the first batch, 50 raw reads for the newest bodies, one fetch for
  every other message, never two bodies for one message, shares asked for `[80, 90,
  80]`, Inbox before Sent before Spam, and two to three downloads overlapping.
- **Foreground never waits for history** (`a_queued_change_reaches_the_provider_within_a_second_...`):
  a change recorded while 1,500 messages download reaches the provider within a second.
- **A throttled history backs off alone** (`throttled_history_backs_off_alone_...`): the
  provider refuses history for two seconds, a change still reaches the provider within a
  second, history resumes afterwards, and no `Retrying` is announced.
- **An opened message jumps the queue** (`an_opened_message_downloads_its_body_ahead_of_history`):
  the body of a message outside the prioritized newest arrives within two seconds as the
  only foreground fetch.
- **Budget properties** (unit tests): a saturated lane stays inside the allowance in
  every sliding minute and uses the share it was given; a throttling storm backs off
  instead of hammering; recovery is stepwise; a cancelled wait spends nothing.

## Limits

- **Nothing here ran against real Gmail.** Real latency, the enforced per-user quota
  (6,000, or the earlier 15,000 the console still lists) and the effect of 90% for the
  first batch are unmeasured. The roadmap keeps a live acceptance item open.
- **The first-run timing is arithmetic over the real budget,** not an end-to-end timing:
  SQLite runs on its own threads, so a paused clock cannot drive the store. The
  scheduling tests run in real time with the allowance scaled up.
- **The inspector does not show lanes** or the time spent waiting for the budget. The
  adapter counts them (`budget_wait_ms` on the provider's metrics); the IPC is unchanged.
- **Backoff time is summed over lanes,** so lanes that back off together count twice.
- **Counts are still requested one mailbox at a time** on every incremental check, and
  the foreground lane lists drafts on each of its runs (5 units): both are small and were
  left alone.
- **The 100,000-message storage gate and the conversation measurements were not re-run**
  for this change.
- **No IMAP cost model** exists; the budget is reusable but only Gmail uses it.
- **The tokio `test-util` feature is enabled in two dev-dependencies**; no new package.
  It is recorded in [dependency-approvals.md](dependency-approvals.md) for acknowledgement.
- Native keyboard, VoiceOver, IME and HTML isolation were not checked by any of this.

## Boundaries

No commit was created. No dependency was added. Generated bindings did not change.

## Live baseline — 2026-11-19

One run of `live_google_sync_baseline` on the maintainer's development account (debug
build, fresh sign-in, disposable database, no mail sent). It stopped when the initial
header batch finished.

| Measure | Result |
| --- | --- |
| Time to the end of the initial batch (`coverage=History`) | about 315 s |
| Messages stored at that point | 650 |
| Requests / quota units | 886 / 15,731 (about 3,000 units a minute on average) |
| Throttled answers (429) | 4, all in the first 75 s; none afterwards |
| Latency p50 / p95 | 500 ms / 1,000 ms (2,500 ms early on) |
| Time spent waiting for the budget | about 504 s summed over concurrent requests |

Reading: the budget kept the average under the 6,000-unit minute, and throttling
stopped after the first minute, so the backoff worked. The first-run target (1,000
Inbox messages listed in about 5 minutes) was **not met on this account**: 650
messages in 315 s. The early throttling (before the 90% share had a rate history) and
the 500 ms median latency are the likely causes, not yet attributed. The enforced
per-user quota was not read from this run. One run is not a benchmark; repeat it,
and run `live_google_quota_observation` for the quota, before tuning.
