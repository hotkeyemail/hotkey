# Engine completion plan, including sync speed

Status: **accepted by the user on 2026-11-19; Phase 1 closed as stable with the
pre-change comparison limitation explicitly accepted by the user.**
See [Phase 1 evidence](engine-phase1-evidence.md) for implemented scope, verification
and accepted limitations. The
resolutions are in [Decisions](#decisions) and recorded in
[decisions.md](../decisions.md#engine-completion-and-sync-speed--2026-11-19). Work that
needs a new dependency waits for that dependency's approval (see
[Dependency approvals needed](#dependency-approvals-needed)). Items are checked off
in the [roadmap](../roadmap.md), which stays the source of truth for status.

This plan covers every unchecked engine item in the roadmap and adds the work to make
synchronization fast within Gmail's quota. [Traceability](#traceability) maps each
roadmap item to a workstream so nothing is silently dropped.

## Contents

1. [Why synchronization is slow](#why-synchronization-is-slow)
2. [First-run target](#first-run-target)
3. [Speed design](#speed-design)
4. [Workstreams](#workstreams)
5. [Phases and order](#phases-and-order)
6. [Decisions](#decisions)
7. [Dependency approvals needed](#dependency-approvals-needed)
8. [Verification and evidence](#verification-and-evidence)
9. [Traceability](#traceability)
10. [Not covered](#not-covered)

## Why synchronization is slow

Read from the code on 2026-11-19. **No timings have been measured yet**; the first
workstream (W1) exists to replace these inferences with numbers.

**Gmail's quota is the real ceiling.** The
[usage limits page](https://developers.google.com/workspace/gmail/api/reference/quota)
(updated by Google on 2026-05-01) gives:

| Limit | Value |
| --- | --- |
| Per user per minute, per Cloud project | 6,000 quota units |
| Per minute, per Cloud project (all users of the official client) | 1,200,000 quota units |
| Per day per project (billing threshold) | 80,000,000 quota units |

| Method | Units |
| --- | --- |
| `messages.get` | 20 (60 for `raw`, `full`, `html`); `metadata` is not listed, 20 assumed |
| `threads.get` | 40 (120 for `full`) |
| `messages.list` | 5 |
| `threads.list` | 10 |
| `history.list` | 2 |
| `labels.list` | 1 |
| `messages.modify` | 5 |
| `messages.batchModify` | 50 |
| `drafts.create`, `drafts.delete` | 10 |
| `drafts.update` | 15 |
| `messages.send`, `drafts.send` | 100 |

The page also says exceeding the quota is planned to incur charges later in 2026, and
that projects created on or after 2026-05-01 get the new quotas. The page states no
concurrent-request or per-second limit.

The development project's Quotas page (read 2026-11-19) lists *Units per minute per
user* at **6,000** and *Units per minute* at 1,200,000, both adjustable, with no
usage. It also still lists earlier values as "Previous quota" (15,000 per user,
1,200,000 per project), and Google's note says projects that used the API before May
2026 keep their earlier quotas, so **which per-user limit is enforced is not
certain**. The plan budgets against 6,000. The Phase 1 isolated observation (S1), after a fresh sign-in and cooldown with the
normal app closed, throttled after 304 metadata reads / 6,080 estimated units.
Retain the **6,000-unit** budget rather than depending on the earlier value; this
does not independently expose Google’s exact server configuration. See
[the live receipt](engine-phase1-evidence.md#live-baseline-and-quota-observation). The console also offers a "quota adjustment" setting that automates
increases from usage, relevant to the [launch gate](#decisions). Gmail's error guide mentions a per-user concurrency limit, and
[batching](https://developers.google.com/workspace/gmail/api/guides/batch) does not
reduce quota (n calls count as n), so it is not part of this plan.

**What the engine spends today.**

| Where | Behavior | Units per message |
| --- | --- | --- |
| `import` with headers first (`backfill.rs`) | `states()` (metadata) then `headers()` (the same metadata again), one at a time | 40 |
| `advance_backfill`, body phase | `raw()` for each pending message, one at a time | 60 |
| Backfilled message in total | three round trips | **100** |
| Incremental or priority import of a new message | `states()` then `raw()`, though `raw` already carries the state | 80 |
| `priority_list` (initial Inbox) | one `threads.get` per conversation, serially | 40 per conversation, about 8,000 for the 200 recent conversations |
| `reconcile_missing` after a cursor expiry | `states()` for every stored message | 20 per message, about 2,000,000 for 100,000 messages |

At 80% of the per-user budget (4,800 units a minute) today's backfill ceiling is
about 48 messages a minute, roughly 35 hours for 100,000 messages. The serial loop
may already exceed the budget on paper (about 100 messages a minute at 200 ms a
call, about 10,000 units a minute). If it does, Gmail answers 429, the worker backs
off for 5 seconds up to 5 minutes, and much of the slowness is throttling rather than
latency. That hypothesis is the first thing to test.

**Structure that makes it worse.**

- The pipeline is serial, so the process-wide limit of 4 requests in flight
  (`crates/gmail/src/http.rs`) is never used: each account has one request in flight.
- A pass runs under one lock and does mailboxes, outbox push, sends, drafts,
  incremental sync and then backfill in order (`pass.rs`). A user's archive or send
  waits for the current backfill page (up to 100 messages, two serial calls each) to
  finish before the next pass can push it, because the worker is woken but the pass
  holds the account's synchronization lock.
- A temporary failure from any step ends the pass and backs off the whole worker
  (`worker.rs`), so a 429 during backfill also delays queued sends and organizing
  pushes.
- Backfill runs one page per pass with a 250 ms gap, and a page with pending bodies
  returns early, so every page costs several passes.
- The local store is not the limit: the storage gate imported 288 messages a second
  through the real worker with a fake provider
  ([results](../storage-design.md#storage-gate-results--2026-11-18)). Write batching is
  not part of this plan.

## First-run target

Agreed 2026-11-19. On a first sync the person should feel the inbox is already
synced.

- Within about **5 minutes** of connecting, the newest 1,000 Inbox messages are
  listed with sender, subject, date, read state and a preview snippet.
- Within about **10 minutes**, the newest 500 are also fully downloaded.
- Opening any message downloads its body at once.
- The full history stays the default and downloads in the background.
- 1,000 messages fully downloaded in 10 minutes is **not possible** within the
  documented quota: it needs about 8,000 units a minute against 6,000.

**Phases.** They replace the 30-day recent window and the 200-conversation start.

| Phase | What | Units |
| --- | --- | --- |
| A | A first page of 20 complete conversations (`threads.get`), then the newest 1,000 Inbox messages as headers plus Gmail's snippet (`messages.list` on the Inbox label, then metadata `messages.get`) | about 800 + 20,000 |
| B | Full bodies for the newest 500 of those, one `raw` fetch each | about 30,000 |
| C | Everything else in role order: rest of the Inbox, then Sent, Archive and the other roles, then Spam and Trash; each message fetched once as `raw`, with no separate headers or body step | 60 per message |

A and B together cost about 51,000 units: 9.4 minutes at 5,400 units a minute (90%)
and 10.6 minutes at 4,800 (80%), which is why the first batch gets the higher budget
(S3). Phase C is the cheapest way to fetch a whole mailbox: 60 units a message
against 80 for headers followed by bodies. The window setting and the 200 recent
messages become two `SyncSettings` values: the first batch size (1,000) and the
bodies to prioritize (500).

**Counts and previews.**

- **Provider counts.** While a mailbox's history is still downloading, the list
  header, the "N of M conversations" line and the sidebar counts show Gmail's own
  conversation counts (`threadsTotal`, `threadsUnread` from `labels.get`; 1 unit,
  verified against Google’s method table on 2026-11-19) for the Inbox and every sidebar mailbox that shows a count.
  The person's own actions adjust the number at once from the pending operations
  Gmail has not confirmed yet, so an archive or read-mark moves it immediately, even
  offline. Once a mailbox is fully downloaded the number comes from local storage,
  which is exact and instant. Changes made in other clients appear at the next
  provider refresh. Counts refresh at the start of each pass. The list says it is
  still downloading while it is incomplete. Local counts remain the fallback when the
  provider is unreachable or cannot report counts.
- **Snippets.** Header-only rows show Gmail's `snippet` from the metadata response
  until the body is stored, then the locally derived snippet. This adds a snippet to
  what the provider contract returns for a header fetch.
- **Opening a message** requests its body on the foreground lane, ahead of all
  backfill and listing. Today the request waits for the recent listing to finish and
  for a later pass.

## Speed design

Goal: use close to the quota, not more, without slowing foreground work.

### Achievable throughput

At 80% of 6,000 units a minute (4,800 units a minute), per account:

| Fetch strategy | Units per message | Messages per minute | 100,000 messages |
| --- | --- | --- | --- |
| Today (metadata twice, then raw) | 100 | 48 | about 35 h |
| Metadata once, then raw (headers-first, deduplicated) | 80 | 60 | about 28 h |
| One `raw` fetch (state, headers and body together) | 60 | 80 | about 21 h |
| Headers only (metadata once) | 20 | 240 | about 7 h |

A full 100,000-message history is hours either way. The aim is that the first screen
and the recent window are usable quickly, backfill finishes as fast as the quota
allows, and the quota is never exceeded. Gmail's `raw` response is expected to
include `labelIds`, `threadId` and `internalDate`; verify that in the fake and in
the opt-in live test before relying on it.

### S1. Measure (W1)

Count, per account and per lane (see S3): requests, quota units, 429 and
rate-limit responses, time spent in backoff, and latency percentiles. Show them in
the sync inspector. Counters only: no addresses, message content or token text.
Record a baseline run before any change so improvements are measured, not assumed.

### S2. Stop paying twice

- Add `MailProvider::heads(scope, references)` returning each message's
  `RemoteState` together with its headers. The default implementation composes
  `states` and `headers`, so the fakes and IMAP keep working. Gmail overrides it with
  one `messages.get` per message. `import` uses it when `headers_first` is set.
- Add `MailProvider::full(scope, reference)` returning state and raw message
  together. Gmail answers with one `format=raw` call. Incremental and priority
  imports use it instead of `states()` then `raw()`.
- `refresh` of already-stored messages keeps using `states` (20 units), but only for
  messages whose history entry says labels changed; see S6.

Effect: 100 to 80 units per backfilled message and 80 to 60 for new mail, with a
third fewer round trips.

### S3. A per-account quota budget in the adapter (W2)

Replace the process-wide `REQUESTS_IN_FLIGHT` semaphore in `crates/gmail`.

- **Token bucket in quota units**, one per `Gmail` instance (so per account, matching
  the per-user quota). Refill rate: 80% of 6,000 units a minute in steady state and 90%
  while the first batch (phases A and B) runs, then back to 80%. Both are `SyncSettings`
  values, not user settings. Capacity: a few seconds of refill, so bursts stay small. The cost table is a
  constant in the adapter with the quota page and date in its doc comment; an unknown
  call costs 20.
- **Three lanes.** *Foreground* (organizing push, sends, drafts, label commands)
  never waits for tokens beyond a short bound and may borrow against the bucket.
  *Incremental* (`history.list`, refresh and import of changed mail) is next.
  *Backfill* takes tokens only while the bucket is above a reserve, so queued user
  work always finds budget. The engine tags each call with its lane.
- **Adaptive rate (AIMD).** On a 429 or `rateLimitExceeded`/`userRateLimitExceeded`,
  halve the refill rate (floor 10%), honor a `Retry-After` or retry timestamp when
  Gmail sends one, and pause the non-foreground lanes for that period. After a quiet
  stretch raise the rate by 10% of the base per minute until the base is reached.
  This covers what the page does not say (concurrency, per-second limits, the shared
  project quota) without hard-coding guesses.
- **Concurrency per account**, default 4, configurable, plus a smaller process-wide
  cap to bound blocking threads. Raise it only with measurements.
- Quota-exhaustion errors are `Temporary` for the failing call only; see S5.

### S4. Concurrent fetching inside a page (W2)

`import` fetches up to `fetch_concurrency` messages at once with
`tokio::task::JoinSet` (no new dependency), parses on the existing bounded parser
pool, and writes through the single writer exactly as today, so storage behavior and
crash safety do not change. This requires the worker to hand `import` an
`Arc<dyn MailProvider>` rather than a borrowed reference, because spawned tasks must
own their provider handle. Dropping the set on shutdown cancels in-flight fetches,
which keeps the existing bounded-shutdown guarantee. Results are independent per
message, so completion order does not matter; keyset order comes from arrival time.

### S5. Scheduling that keeps the app responsive (W2)

- **Time-bounded batches.** Backfill runs in slices of about two seconds of work,
  checkpointing after each as it does after each page now, and checks for waiting
  foreground work between slices.
- **Foreground does not wait for backfill.** Outbox push, sends and draft pushes get
  their own path that can run while a backfill slice is idle between slices, instead
  of waiting for the whole pass and the pass lock. A user action wakes it directly.
- **Failures are per lane.** A 429 or temporary error in backfill backs off backfill
  only; the outbox, sends and incremental sync keep their own retry state. The worker
  still reports one account status and still stops on authorization failure.
- **No per-page pass overhead.** Remove the one-page-per-pass and early-return
  structure: one backfill slice loops through list, headers and bodies until its time
  bound ends, so the 250 ms gap stops multiplying across phases.

### S6. Cheaper cursor-expiry recovery and first screen

- **`reconcile_missing`:** page through `list` (5 units per up to 500 messages),
  collect the provider's references, diff against `scope_references_after`, and remove
  stored locations that are absent. Delete only after the listing completed
  successfully, preserving today's guarantee that a failed request is never mistaken
  for an empty mailbox. About 1,000 units for 100,000 messages instead of about
  2,000,000. Spool references to a temporary table if memory matters.
- **History refresh:** `history.list` reports label additions and removals
  separately from new messages. Use that to refresh only messages whose labels
  changed instead of calling `states` for every changed reference. This depends on the
  adapter returning that distinction in `Changes`; see the contract work in W2.
- **Initial Inbox (`priority_list`):** `threads.get` per conversation costs 40 units
  and runs serially. Only the first page of 20 conversations is fetched complete
  (about 800 units); the rest of the first batch is listed with `messages.list` on
  the Inbox label. A thread with older messages elsewhere shows what has downloaded
  until backfill reaches the rest.

### S7. Phases A to C in the engine

Implements the [first-run target](#first-run-target). The first batch lists the Inbox
newest first, then the other roles, with Spam and Trash last, the order the engine
design already specifies. Headers come from one metadata call per message (S2).
Phase B takes bodies from a `raw` fetch ordered newest first, with requested bodies
first (the foreground lane). Phase C fetches each remaining message once as `raw`,
so an older message is complete when it appears and the separate body phase
disappears for most of the mailbox. This changes the design's "headers before
bodies" rule for older history; the rule stays for the first batch.

### S8. Provider counts and snippets

The contract gains an optional mailbox-count call (Gmail: `labels.get`, returning
messages and conversations, total and unread) and a snippet beside the headers.
Folder providers report message counts, not conversation counts, so the engine's
display rule must name which it shows; revisit with IMAP (W10). The count rules are
in the [first-run target](#first-run-target).

### Acceptance for speed

Tested against a fake Gmail that emulates the quota (the cost table, 6,000 units a
minute per user, 429 beyond it, configurable latency) with Tokio's paused clock so
the tests are fast and deterministic:

1. At steady state the account never exceeds its quota budget and never receives a
   429 once the rate has settled.
2. Throughput reaches at least 90% of the budgeted ceiling for the chosen fetch
   strategy.
3. An archive or send queued during backfill starts its push within one second.
4. A 429 storm in backfill delays backfill but not the outbox, and recovers.
5. Two accounts each get their own budget; one account's throttling does not slow the
   other.
6. Killing the process mid-batch loses nothing and duplicates nothing (the existing
   killed-process tests, extended to the concurrent importer).
7. Shutdown stays bounded with fetches in flight.
8. First-run timing against the quota-emulating fake: the newest 1,000 Inbox
   messages are listed within 5 minutes and the newest 500 fully downloaded within 10,
   at the budgeted rates and without a 429.
9. While a mailbox is incomplete, its displayed count equals the provider's count
   adjusted by pending operations; once complete it equals the local count.
10. A body requested by opening a message is fetched ahead of backfill and listing,
    within one slice of work.

Then an opt-in live run on a development account records requests, units per minute,
429s and total time for a bounded backfill, next to the baseline from S1.

## Workstreams

Each workstream lists its work, what must exist first, and what must be true when it
is done. Items are the roadmap's unchecked engine items unless marked **new**.

### W1. Measurement and test infrastructure (new, then roadmap)

- Request, quota-unit, 429 and backoff counters; sync inspector display (S1).
- One timed live baseline on a fresh sign-in of the maintainer's account, which also
  shows which per-user quota is enforced.
- A quota-emulating fake Gmail with latency and fault injection; a benchmark harness
  that reproduces the baseline.
- Synthetic fixtures for the fake providers: malformed MIME, large threads, large
  attachments.
- Measure conversation lists, search and unread counts against the 100,000-message
  storage-gate database.

Done when: a recorded baseline exists, the quota emulator runs in the ordinary test
suite, and the conversation-list measurement is recorded in
[storage-design.md](../storage-design.md).

### W2. Provider contract, scheduler and speed

- Formalize the adapter contract: capabilities, sync scopes, `changes_since`
  (including label-change versus new-message distinction), paging, `heads`, `full`,
  fetch, apply, send, draft operations, lookup by `Message-ID`, notification
  channels. Keep the contract free of Gmail identifiers.
- Speed design S2 to S8, split across Phases 1 and 2 (see the phase table).
- Per-account worker with priority scheduling, global concurrency limits and
  time-bounded backfill batches.

Needs: W1 for the baseline and emulator.
Done when: the speed acceptance list passes, both fakes pass shared behavior tests
with the revised contract, and no Gmail identifiers appear in `crates/engine`.

### W3. Lifecycle, conflicts and change notifications

- Start and pause per-account sync workers from lifecycle events.
- Pure conflict rules: flag and membership deltas, vanished-source resolution, remote
  deletion to `obsolete`, per-target ordering. Pure functions over plain data, tested
  without I/O, per the engine design.
- Notification channel health monitor with fallback to polling and a safety poll,
  exercised with fakes.

Needs: W2 (the revised contract and per-lane scheduling).
Done when: lifecycle events pause and resume workers without losing the outbox,
conflict rules have table-driven tests, and a fake notification channel that fails
silently is detected and replaced by polling.

### W4. Storage completion

- Compressed raw MIME with `raw_partial`, and attachment metadata (next migration).
- Content-addressed attachment file store: temp, fsync, rename, commit; orphan
  sweep; pinning and least-recently-used eviction.
- Index-rebuild progress and failed-migration reporting as engine events (the
  account is only listed as unavailable today).
- Re-run migration and index-reconstruction checks with drafts and attachments.

Needs: the compression and hashing decisions in
[Dependency approvals needed](#dependency-approvals-needed).
Done when: raw messages round-trip and reparse, an interrupted attachment write
leaves no visible partial file, eviction never removes a pinned or draft-attached
file, and the killed-process and full-disk gate tests cover attachments.

### W5. Reading, search and organization

- HTML sanitization in the engine, with a policy for remote content (blocked by
  default, per-message and per-sender decisions) that the desktop renders.
- Search filters (sender, recipient, date, mailbox, attachment) with result paging
  and coverage reporting; conversation-level search.
- Engine threading from `References` and `In-Reply-To`, with the provider's thread as
  a hint, and Message-ID or fingerprint matching of copies across folders (needed by
  W10).
- Grouped operation in the outbox so a thread change has one atomic undo. **Deferred
  until after dogfooding**; thread changes keep one undoable operation per message
  and a single Undo in the interface.
- Unified queries beyond the Inbox; a persisted last viewed account.
- Remove a label locally when it is deleted elsewhere; nested labels and colors.

Needs: W4 for attachment filters; the sanitizer approval for the first item.
Done when: sanitization has an adversarial corpus and isolation tests, search filters
meet the 200 ms target at 100,000 messages during sync, and remote content stays
blocked until the person allows it. The atomic thread undo is deferred (above).

### W6. Commands

- Receipts and engine-side capability checks for any core Gmail action still missing.
- Permanent delete is **deferred**: it is outside the first-release scope (Gmail
  empties Trash after 30 days) and the one core action that cannot be undone. It
  stays a roadmap item with its own confirmed command path when it is taken up.

Needs: nothing outside the engine.
Done when: every core action the specification lists has a typed command with a
receipt and an engine-side capability check.

### W7. Attachments end to end

- On-demand attachment fetch, keep-offline, and raw MIME completion for messages
  stored without a body.
- Draft attachments: copied into application-controlled storage before the draft is
  acknowledged, protected from eviction, and synchronized to Gmail drafts.

Needs: W4, W2 (budget: attachment fetch is a foreground-lane request).
Done when: an attachment downloads on demand and offline afterwards if kept, a draft
attachment survives forced restart and eviction, and large attachments respect the
memory bounds.

### W8. Reliability, content safety and dogfooding

- Crash and network-loss tests during sync, draft saves, sends and operations.
- Uncertain-send recovery verified without blind duplicate sends.
- Revoked or expired credentials, conflicting remote changes and recovery after long
  offline periods.
- Run the opt-in live Gmail suite and record the results; dogfood the whole workflow.
- Research restricted-scope verification for `https://mail.google.com/` (also a
  gate for public distribution).
- Measure 100,000-message performance during sync in the real app, with native
  feedback, memory and idle CPU.

Needs: W2 to W7 for a complete workflow; the live account.
Done when: the M2 exit holds (daily Gmail use with the core scope, using polling) and
limitations are recorded before testers are invited.

### W9. Relay (build step 8)

- `apps/relay`: Pub/Sub pull, Google ID-token client authentication, WebSocket hints
  with heartbeats, at-most-once delivery, no persistence and no logging of addresses
  or history IDs.
- Engine relay channel: daily `users.watch` renewal, health monitor, fallback to
  polling; build configurations for official and self-hosted builds; privacy cost and
  local development documentation; deployment of `relay.hotkey.email`.
- Sender icons are a separate roadmap item, not part of this plan.

Needs: W3 (the notification channel monitor), approvals.
Done when: hints reduce latency in a live test, the app behaves identically with the
relay down, and the relay's logs contain no addresses or history IDs.

### W10. IMAP/SMTP and the second adapter (M4)

- IMAP adapter: authentication, per-folder scopes, `UIDVALIDITY`,
  CONDSTORE/QRESYNC with flag rescans as the fallback, bounded connections.
- Logical-message deduplication across folders and per-location operation expansion.
- `NOTIFY`, then `IDLE` plus `STATUS`, then polling.
- SMTP sending with `APPEND` to Sent and Sent-folder lookup after ambiguous outcomes;
  IMAP drafts by append and delete.
- Revise the contract with what the second adapter teaches; Outlook scope decision;
  JMAP reassessment.

Needs: W2, W3, W5 (cross-folder matching), approvals. Its per-account budget and
lanes reuse the S3 design with an IMAP-specific cost model (connections and command
rates instead of quota units).
Done when: both adapters pass the shared behavior suite and each passes its own
provider-specific cases.

## Phases and order

Order follows dependencies. Items inside a phase can run in parallel.

| Phase | Contents | Why here |
| --- | --- | --- |
| 0. Approvals and research | Dependency proposals (sanitizer, raw-MIME compression, content hash); restricted-scope research; billing terms for the daily quota threshold | Decisions are made; these gate later phases and cost no engine code. |
| 1. Measure and what the person notices | W1 (counters, inspector, live baseline); S2 (one metadata fetch); S7 Inbox-first batch with snippets; S8 provider counts; S6 cheaper `reconcile_missing` | Fixes what is visible without a new scheduler; the baseline decides what Phase 2 must do. |
| 2. Budget, concurrency, scheduling | W2: S3 (limiter, 90% first-run budget), S4, S5 (including the foreground body path), phases B and C, contract formalization | The core speed work, tuned from the Phase 1 baseline; shapes the contract IMAP will need. |
| 3. Lifecycle and conflicts | W3 | Needs the revised scheduler. |
| 4. Storage and attachments | W4, W7 | Independent of Phases 2 to 3 after the contract settles; the schema work can start in Phase 2. |
| 5. Reading, search, commands | W5, W6 | Sanitization starts as soon as it is approved. |
| 6. Reliability and dogfood | W8 | Needs a complete workflow; ends M2. |
| 7. Relay | W9 | After Gmail works with polling, as designed. |
| 8. IMAP/SMTP | W10 | Validates the contract. |

Critical path: Phases 1, 2, 3 and 6. Phases 4 and 5 run beside 3,
and Phase 7 can start once Phase 3 lands.

## Decisions

Accepted by the user on 2026-11-19 and recorded in
[decisions.md](../decisions.md#engine-completion-and-sync-speed--2026-11-19).

| Topic | Resolution |
| --- | --- |
| What was slow | The first sync of a real account: under 100 messages after a few minutes. The cause (serial fetching or throttling) is unmeasured; Phase 1 measures it first. |
| Target | Newest 1,000 Inbox messages listed in about 5 minutes; newest 500 fully downloaded in about 10; bodies on open at once. |
| History default | Full history stays the default and downloads in the background at the budgeted rate. |
| First batch | Phases A to C of the [first-run target](#first-run-target), by count instead of the 30-day window; Inbox first, then other roles, Spam and Trash last. |
| Initial Inbox listing | Complete threads for the first 20 conversations only; the rest listed with `messages.list`. |
| Counts | Provider counts while a mailbox downloads, adjusted by pending operations; local counts once complete. |
| Snippets | Gmail's snippet until the body is stored. |
| Opening a message | Foreground request for its body, ahead of backfill. |
| Budget | 80% of the per-user quota in steady state, 90% during phases A and B; halve on any 429 and recover gradually; 4 requests in flight per account. |
| Where it lives | The limiter is in the Gmail adapter; the engine tags each call Foreground, Incremental or Backfill. |
| Settings | The new values stay in `SyncSettings`; only pause-downloads and the inspector counters are user-facing. |
| Order | Phase 1 measures and fixes what is visible; Phase 2 builds the limiter, concurrency and lanes from the baseline. |
| Shared project quota | Not engineered around now. Before public binaries: confirm Google's billing terms for the daily threshold and request a quota increase if needed (release gate). Self-hosted builds use their own OAuth client and project. |
| Dependencies | Proposals for the HTML sanitizer, raw-MIME compression and content hash are drafted now; IMAP/SMTP and relay proposals wait for those phases. |
| Deferred | Grouped outbox operation for atomic thread undo (after dogfooding), permanent delete (outside the first-release scope), sender icons (a separate roadmap item). |

Still open:

- Which per-user quota the development project enforces (6,000, or the earlier
  15,000); the live baseline answers it.
- Google's billing terms for the daily quota threshold and whether the official
  client needs an increase.
- At M4, which count a folder provider shows, since IMAP `STATUS` counts messages and
  not conversations.

## Dependency approvals needed

Per the project rules, none of these is added until it is approved. Proposals for the
first three were drafted on 2026-11-19; the others wait until their phases are next.

| Need | Used by | Proposal |
| --- | --- | --- |
| Content hash for the attachment store | W4 | `sha2 =0.11.1`, a scope change: [the engine storage proposal](../dependency-approvals.md#proposal-1-sha-256-for-the-attachment-store-sha2-scope-change) |
| Raw MIME compression | W4 | `flate2 =1.1.11` with the pure-Rust backend, a scope change; `zstd` is the fallback: [the engine storage proposal](../dependency-approvals.md#proposal-2-raw-mime-compression-flate2-scope-change) |
| HTML sanitizer | W5 | [the sanitizer proposal](../dependency-approvals.md#engine-storage-and-html-sanitization-proposals) |
| IMAP client and SMTP client | W10 | [the IMAP/SMTP dependency record](../dependency-approvals.md#imapsmtp-adapter--2026-11-24) (proposed, awaiting approval). |
| WebSocket server and Pub/Sub access | W9 | Drafted when W9 is next. REST over the existing HTTP client versus a gRPC client. |

Deliberately avoided: no new crate for concurrency (`JoinSet` is in the approved
`tokio`) and none for rate limiting (the token bucket is small and Gmail-specific).

## Verification and evidence

- Code changes: the checks in [development](../development.md) (`bun run verify`,
  `bun run test`), regression tests for every fix, fake providers for failure and
  recovery, live-provider checks opt-in only.
- Speed: the acceptance list above, plus the recorded baseline and live run, with
  hardware, OS, build mode, dataset and cold or warm conditions noted.
- Safety rules stay in force: persist before acknowledging, bound queues and
  concurrency, cancellation and shutdown paths for every worker, release locks before
  awaiting, no message content or addresses in diagnostics, and typed errors.
- Rust changes use the local Rust skill and its relevant rules.
- Production acceptance claims need the native keyboard, composing, accessibility,
  HTML isolation and performance evidence already required in the roadmap.

## Traceability

| Roadmap item (unchecked) | Workstream |
| --- | --- |
| Start and pause sync workers from lifecycle events | W3 |
| Removal disclosure UI | Desktop (see [Not covered](#not-covered)) |
| Engine threading from `References`; cross-folder copy matching | W5, W10 |
| Grouped operation for atomic thread undo | W5 (deferred until after dogfooding) |
| Raw MIME with `raw_partial`; attachment metadata | W4 |
| Content-addressed attachment file store | W4 |
| Index-rebuild progress; failed-migration reporting | W4 |
| Remaining core Gmail actions | W6 |
| Permanent delete | Deferred (outside first-release scope) |
| Unified queries beyond the Inbox; persisted last viewed account | W5 |
| Label deleted elsewhere; nested labels and colors | W5 |
| Conversation-list measurement at 100,000 messages | W1 |
| On-demand attachment fetch | W7 |
| Provider adapter contract | W2 |
| Per-account worker, priority scheduling, concurrency limits, time-bounded backfill | W2 |
| Pure conflict rules | W3 |
| Notification channel health monitor | W3 |
| Synthetic fixtures for the fakes | W1 |
| HTML sanitization | W5 |
| Conversation-level search; search filters and paging | W5 |
| Draft attachments | W7 |
| Restricted-scope verification research | W8 |
| Attachment fetching, keep-offline, raw MIME completion | W7 |
| Dogfood the full workflow | W8 |
| Crash and network-loss tests; uncertain-send; revoked credentials; long offline | W8 |
| 100,000-message performance in the real app | W8 |
| Blocked-by-default external content | W5 (engine policy), desktop |
| Relay: server, desktop channel, build configurations, docs, deployment | W9 |
| Sender icons decision | Separate roadmap item |
| IMAP/SMTP, deduplication, notifications, SMTP sending, IMAP drafts | W10 |
| Contract revision; Outlook scope; JMAP reassessment | W10 |
| **New:** sync measurement, quota budget, concurrency, scheduling, cheaper recovery | W1, W2 |
| **New:** first-run phases A to C, Inbox-first ordering, provider counts, snippets, foreground body fetch | W2 (Phases 1 and 2) |
| **New:** quota billing terms and quota increase before public binaries | W8, Phase 0 |

## Not covered

- Desktop-only work: the account-removal disclosure UI, rendering isolation and
  VoiceOver, IME and keyboard checks, release preparation (license, packaging,
  signing, update and rollback, minimum macOS). These stay in the roadmap.
- M5 extensions and local AI.
- Provider-side search for history not yet downloaded, which the roadmap defers.
