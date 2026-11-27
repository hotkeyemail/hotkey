# Engine: what is left

Status: **updated 2026-11-19 after the reading, search and recovery continuation.** It refines the
[engine completion plan](engine-completion-plan.md), which stays the source for
rationale, targets and decisions. The [roadmap](../roadmap.md) stays the status index.
Nothing here changes an accepted decision.

## Continuation update — 2026-11-19

Implemented after the storage merge:

- Derived HTML sanitization and isolated desktop rendering, with remote content
  denied. Explicit remote loading, inline CID images and native network/isolation
  evidence remain open.
- Sender/recipient, UTC date, mailbox and attachment search filters, conversation
  grouping before paging, and typed cross-account search.
- Durable RFC header-thread placeholders for providerless threads, missing parents
  and thread bridges; provider threads remain authoritative. Cross-folder logical
  deduplication stays with IMAP.
- Unified conversation pages for any role in the engine. The desktop still exposes
  unified Inbox and single-account search.
- [Provider contract and synthetic recovery evidence](../provider-adapter-contract.md),
  including repeated restart/late Sent visibility and revoked-credential plus
  expired-history recovery. Daily use is not established by automated tests.

The historical order below remains rationale. The current checkbox index is the
[roadmap](../roadmap.md); live Gmail, native acceptance and the large performance gate
are not claimed complete by this continuation.

## Historical snapshot before this continuation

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
| 2. Approvals | Decide `sha2` and `flate2` ([storage proposal](../dependency-approvals.md#engine-storage-and-html-sanitization-proposals)), `ammonia` ([sanitizer proposal](../dependency-approvals.md#engine-storage-and-html-sanitization-proposals)), and acknowledge tokio `test-util` | Your decision. Steps 4 to 6 wait on these. |
| 3. Lifecycle and conflicts (W3) | **Done 2026-11-19** (fakes only; see [decisions](../decisions.md#w3-conflict-rules-notification-channels-and-suspension--2026-11-19)): pure conflict rules with table-driven tests; suspend and resume workers; notification-channel health monitor with polling fallback | Step 1 may adjust the scheduler first. |
| 4. Storage and attachments (W4, W7) | Compressed raw MIME and `raw_partial`; attachment metadata migration; content-addressed file store (temp, fsync, rename, orphan sweep, pinning, LRU eviction); on-demand and offline fetch; draft attachments; index-rebuild progress and failed-migration events | Step 2 approvals. Extend the killed-process and full-disk gate tests to cover attachments. **Done 2026-11-19** for the engine, the desktop transport and a minimal interface; see [the decision](../decisions.md#storage-completion-and-attachments-w4-w7-engine-side--2026-11-19). Left: re-run the 100,000-message gate with raw copies, live Gmail checks, and an interface for the rebuild and for a failed migration. |
| 5. Reading and search (W5) | HTML sanitization with remote content blocked by default; search filters (sender, recipient, date, mailbox, attachment) with paging; engine threading from `References`/`In-Reply-To`; remove a label locally when deleted elsewhere; persisted last-viewed account | Sanitizer approval; attachments for the attachment filter. |
| 6. Commands (W6) | Close any core Gmail action still lacking a typed command, receipt or capability check. Permanent delete stays deferred | None. |
| 7. Reliability and dogfood (W8) | Crash and network-loss tests across sync, drafts, sends and operations; revoked credentials and long offline recovery; restricted-scope research; daily use with the core scope; record limitations | Steps 3 to 6. Ends M2. |
| 8. Relay (W9) | `apps/relay`, engine relay channel, health monitor | Step 3; Pub/Sub and WebSocket approvals. |
| 9. IMAP and SMTP (W10) | Second adapter, cross-folder deduplication, the revised contract | Steps 3 and 5; IMAP/SMTP approvals. |

Steps 3 and 4 can run side by side. Step 6 can run at any point.

## Open items found in Phase 2

- ~~The inspector shows no lane breakdown or budget wait time.~~ Done: the IPC and the
  debug-only inspector show requests, estimated units and budget wait per lane.
- ~~Backoff time is summed over lanes.~~ Done: backoff shared by lanes is charged once.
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

- ~~Poll, re-check and draft-delay settings take effect only after a restart.~~ Done:
  `Engine::update_sync_settings` reaches running workers; saving preferences calls it.
- ~~A deleted label elsewhere stays locally.~~ Done: the mailbox sync removes labels the
  provider no longer lists (never on an empty list), keeping each message's other
  memberships and dropping queued changes that mention the label.
- Thread mark-unread and star reach only the newest message; an atomic thread undo
  needs a grouped outbox operation, deferred until after dogfooding.
- ~~Search returns the newest 50 results without paging.~~ Done: keyset paging in the
  engine and IPC, "Show more" in the list. Search filters (sender, date, mailbox,
  attachment) remain step 5.
- ~~Persisted last-viewed account.~~ Done in the preference file
  (`lastViewedAccountId`, set by `set_last_viewed_account`, never by saving settings).
- First-sync progress is a message count; "last synced" resets on launch.

## W6 audit of the core actions

The specification's first release lists: archive, read/unread, move, trash, undo where
reversible, compose, reply, forward, persistent drafts, and attachments.

| Action | Typed command | Receipt or result | Engine-side check |
| --- | --- | --- | --- |
| Archive, trash, spam, not spam | `Change::Move(Folder)` | `Outcome::Recorded` with an undo command | `capabilities.organize`, role mailboxes present |
| Move to an own mailbox | `Change::MoveToMailbox` (added) | `Outcome::Recorded` with undo | organize; target must be a mailbox without a role |
| Read, unread | `Change::SetUnread` | `Outcome::Recorded` | organize |
| Star, labels | `SetStarred`, `AddLabel`, `RemoveLabel` | `Outcome::Recorded` | organize and label model |
| Undo | `Change::Undo(OperationId)` | `Outcome::Undone` | operation must be the recorded one |
| Whole threads | `execute_thread` | `ThreadOutcome` with every receipt | organize |
| Create, rename, delete label | `create_label`, `rename_label`, `delete_label` | the provider's answer (not queued) | label-capable provider and account |
| Send, undo send | `send`, `send_draft`, `cancel_send` | `OutgoingEntry` | account address; **connected provider must support sending (added)** |
| Reply, reply all, forward | `draft_reply` | a `Draft` (nothing stored) | message must exist; sending is checked at send |
| Drafts | `save_draft`, `discard_draft_by_id` | `DraftEntry` | local always; provider copy only if it supports drafts |
| Attachments | other work (W4, W7) | | |
| Permanent delete | deferred | | |

A queued send is refused with `SendUnavailable` while a connected provider cannot send;
with no provider connected (offline or signed out) it is queued and the capability is
checked when one connects. Tests: `crates/engine/tests/commands.rs`.

## Done when

The M2 exit holds: daily Gmail use with the core scope over polling, limitations
recorded, the live suite and the 100,000-message gate passing, and no Gmail
identifiers in `crates/engine`. Relay and IMAP are later milestones.

## Decisions needed from you

The dependency proposals and tokio `test-util` were approved on 2026-11-19.
Live account checks still require an interactive development-account session.
No new dependency approval is requested by this continuation.
