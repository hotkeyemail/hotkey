# Engine completion and sync speed

Date: 2026-11-19

Accepted. Plan: engine-completion-plan.md. Nothing is
implemented yet; the roadmap tracks the items.

- **The problem.** A first sync of a real Gmail account showed under 100 messages after
  a few minutes. From the code, each backfilled message costs 100 quota units over
  three serial calls (metadata twice, then raw), a pass holds the account's sync lock
  so queued user actions wait for a backfill page, and a 429 in backfill backs off the
  whole worker. No timings exist yet: Phase 1 measures first, with counters and one
  timed live baseline, before the limiter is built.
- **Quota.** Gmail's page (updated 2026-05-01) gives 6,000 units per user per minute and
  1,200,000 per project per minute; `messages.get` costs 20 (60 for `raw`), `threads.get`
  40, `messages.list` 5, `history.list` 2. The development project's console shows
  6,000 per user and also a "Previous quota" of 15,000, so which is enforced is
  unconfirmed; the plan budgets against 6,000. Batching does not reduce quota and is
  not used.
- **First-run target.** The newest 1,000 Inbox messages listed in about 5 minutes (sender,
  subject, date, read state, snippet) and the newest 500 fully downloaded in about 10;
  a body requested by opening a message is fetched at once. 1,000 complete in 10
  minutes is not possible within the quota. Full history stays the default,
  downloading in the background.
- **First batch.** Phase A: 20 complete conversations through `threads.get`, then the newest
  1,000 Inbox messages as headers plus Gmail's snippet. Phase B: bodies for the newest
  500, one `raw` fetch each. Phase C: everything else in role order (Inbox, other roles,
  Spam and Trash last), each fetched once as `raw`. This replaces the 30-day window
  and the 200-conversation start with two `SyncSettings` values, and changes the
  "headers before bodies" rule for older history only.
- **Counts.** While a mailbox downloads, the list count and sidebar counts show Gmail's
  conversation counts (`labels.get`), adjusted at once by the person's pending
  operations; once the mailbox is complete they come from local storage. The cause of
  the "growing" Inbox number was that both were local counts.
- **Budget and scheduling.** A per-account token bucket in quota units lives in the Gmail
  adapter; the engine tags each call Foreground, Incremental or Backfill. 80% of the
  per-user budget in steady state, 90% during phases A and B (A and B cost about
  51,000 units, 9.4 minutes at 90%, 10.6 at 80%); halve on any 429 and recover
  gradually; 4 requests in flight per account. Backfill runs in time-bounded slices,
  failures back off per lane, and foreground work no longer waits for the pass. These
  values stay internal in `SyncSettings`; only pause-downloads and the inspector
  counters are user-facing.
- **Cheaper recovery.** `reconcile_missing` lists references and diffs them locally (about
  1,000 units for 100,000 messages instead of about 2,000,000).
- **Deferred.** The grouped outbox operation for atomic thread undo (after dogfooding),
  permanent delete (outside the first-release scope), and sender icons (a separate
  roadmap item).
- **Release gate.** The shared project quota is not engineered around. Before public
  binaries: confirm Google's billing terms for the 80,000,000-unit daily threshold and
  request a quota increase if needed. Self-hosted builds use their own OAuth client.
- **Dependencies.** Proposals for an HTML sanitizer, raw-MIME compression and content
  hashing are drafted for approval; none is added. IMAP/SMTP and relay proposals wait
  for those phases.
- **Not decided.** Which per-user quota is enforced; the billing terms; which count a
  folder provider shows at M4 (IMAP `STATUS` counts messages, not conversations).
