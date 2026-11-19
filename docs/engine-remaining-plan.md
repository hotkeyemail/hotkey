# Engine: what is left

Status: **proposed 2026-11-19, after Phase 2 was committed.** It refines the
[engine completion plan](engine-completion-plan.md), which stays the source for
rationale, targets and decisions. The [roadmap](roadmap.md) stays the status index.
Nothing here changes an accepted decision.

## Where the engine stands

Done and verified by automated checks (fake providers and a simulated Gmail), not by a
live account:

- Storage, sync, organizing with receipts, sending with undo and uncertain-send
  recovery, durable drafts, search, conversations, unread counts, unified queries,
  Spam and label management, structured senders and snippets.
- Phase 1 (counters, one metadata fetch, Inbox-first batch, provider counts) and
  Phase 2 (request budget, lanes, concurrent fetching, first-run phases A to C), see
  the [Phase 1](engine-phase1-evidence.md) and [Phase 2](engine-phase2-evidence.md)
  evidence.

Not yet true for any of it: nothing has run against real Gmail, and the 100,000-message
storage gate was not re-run after the Phase 2 and conversation changes.

## Order

| Step | Work | Gate before it starts |
| --- | --- | --- |
| 1. Live proof | Run the opt-in Gmail tests; one timed first sync on the maintainer's account; record the enforced per-user quota; re-run the 100,000-message gate with conversations and search; tune the budget from the result | A Gmail test account and your time. No code needed first. |
| 2. Approvals | Decide `sha2` and `flate2` ([storage proposal](engine-storage-dependencies.md)), `ammonia` ([sanitizer proposal](html-sanitization-dependencies.md)), and acknowledge tokio `test-util` | Your decision. Steps 4 to 6 wait on these. |
| 3. Lifecycle and conflicts (W3) | Pure conflict rules with table-driven tests; start and pause workers from lifecycle events; notification-channel health monitor with polling fallback | Step 1 may adjust the scheduler first. |
| 4. Storage and attachments (W4, W7) | Compressed raw MIME and `raw_partial`; attachment metadata migration; content-addressed file store (temp, fsync, rename, orphan sweep, pinning, LRU eviction); on-demand and offline fetch; draft attachments; index-rebuild progress and failed-migration events | Step 2 approvals. Extend the killed-process and full-disk gate tests to cover attachments. **Done 2026-11-19** for the engine, the desktop transport and a minimal interface; see [the decision](decisions.md#storage-completion-and-attachments-w4-w7-engine-side--2026-11-19). Left: re-run the 100,000-message gate with raw copies, live Gmail checks, and an interface for the rebuild and for a failed migration. |
| 5. Reading and search (W5) | HTML sanitization with remote content blocked by default; search filters (sender, recipient, date, mailbox, attachment) with paging; engine threading from `References`/`In-Reply-To`; remove a label locally when deleted elsewhere; persisted last-viewed account | Sanitizer approval; attachments for the attachment filter. |
| 6. Commands (W6) | Close any core Gmail action still lacking a typed command, receipt or capability check. Permanent delete stays deferred | None. |
| 7. Reliability and dogfood (W8) | Crash and network-loss tests across sync, drafts, sends and operations; revoked credentials and long offline recovery; restricted-scope research; daily use with the core scope; record limitations | Steps 3 to 6. Ends M2. |
| 8. Relay (W9) | `apps/relay`, engine relay channel, health monitor | Step 3; Pub/Sub and WebSocket approvals. |
| 9. IMAP and SMTP (W10) | Second adapter, cross-folder deduplication, the revised contract | Steps 3 and 5; IMAP/SMTP approvals. |

Steps 3 and 4 can run side by side. Step 6 can run at any point.

## Open items found in Phase 2

- The inspector shows no lane breakdown or budget wait time. The adapter already counts
  `budget_wait_ms`; add it to the IPC and inspector.
- Backoff time is summed over lanes, so lanes that back off together count twice.
- Counts are asked for one mailbox at a time on every incremental check, and the
  foreground lane lists drafts on every run. Both are small; revisit with the live
  baseline.
- The budget has no IMAP cost model. Define one in step 9, not before.

## Left after step 4

- Gmail's JSON `drafts` and `send` endpoints may refuse a message with attachments over a
  few megabytes; the media-upload endpoints are not used. Check live, then decide.
- The 100,000-message gate with `message_raw` in the database, and a real-mailbox
  compression ratio.
- The rebuild button and a failed-migration screen (the events and the account field
  exist).
- A native file picker would pass paths instead of base64 over IPC; it needs its own
  dependency approval.
- A draft's files do not follow it to another account.

## Smaller engine gaps from the desktop work

- Poll, re-check and draft-delay settings take effect only after a restart.
- A deleted label elsewhere stays locally (step 5).
- Thread mark-unread and star reach only the newest message; an atomic thread undo
  needs a grouped outbox operation, deferred until after dogfooding.
- Search returns the newest 50 results without paging (step 5).
- First-sync progress is a message count; "last synced" resets on launch.

## Done when

The M2 exit holds: daily Gmail use with the core scope over polling, limitations
recorded, the live suite and the 100,000-message gate passing, and no Gmail
identifiers in `crates/engine`. Relay and IMAP are later milestones.

## Decisions needed from you

1. Approve, change or reject the `sha2`, `flate2` and `ammonia` proposals.
2. Acknowledge or reject the tokio `test-util` dev feature.
3. Provide a Gmail account and time for step 1.
