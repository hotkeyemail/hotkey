# Synchronization quota and scheduling

Date: 2026-11-19

Status: accepted

## Context

Early Gmail backfill spent quota on repeated reads and held up user actions. Throttling could slow the whole account, even when only history was behind. The engine needed to make recent mail usable quickly, protect foreground work, and recover when a notification channel fails.

## Decision

- Budget against an assumed 6,000 Gmail quota units per user per minute. A live read-only observation supported this budget without establishing Google's exact enforcement. The engine owns the reusable token bucket. The Gmail adapter runs one per account and charges Gmail-specific request costs. Use 80% of the allowance in steady state and 90% during the first two first-run phases. Of four request slots per account, background work may occupy three. Foreground may borrow against future quota.
- Throttling halves the refill rate down to a floor and pauses background requests for `Retry-After` or exponential backoff. The rate recovers gradually after quiet periods. Reads may retry within a fixed limit. Write failures return to the caller, which owns replay safety.
- One worker per account schedules foreground work, incremental checks, and history independently, with separate due times and backoff. Foreground covers outbox changes, sends, drafts, and bodies requested by opening mail. It can interrupt either other lane, and incremental checks take priority over history. Transactional checkpoints let interrupted work resume. A successful push that made changes schedules an incremental pull. Validated settings reach running workers between steps.
- First-run phase A loads 20 full conversations, then headers and snippets for the newest 1,000 Inbox messages. Phase B prioritizes bodies for the newest 500 messages. Phase C downloads the remaining history in the background, prioritizing Inbox and Sent and leaving Spam and Trash until last. History skips complete local copies on initial sync and refreshes known messages when restarting after an expired cursor. Until a mailbox is complete, Gmail conversation counts are adjusted for pending local changes. Completed mailboxes use local counts.
- The engine monitors optional provider channels. A change hint carries no mail data and schedules an incremental check. Closing, failing to open, or going silent for three heartbeat intervals triggers an immediate check, restores normal polling, and starts channel recovery with backoff. Polling continues even with a healthy channel, using a safety interval of at least the normal poll interval.
- Pure conflict functions apply pending deltas over confirmed state, with the latest decision winning per field. Pushes stay ordered per target, so unresolved work blocks that target only. Undo compensation respects newer decisions. When a last remote copy vanishes, keep the local message if pending work references it and mark those operations obsolete. Otherwise, remove the local copy. Storage supplies the facts and persists the result. A mailbox listing that confirms a remote label was removed clears only that membership and queued changes that reference it. An empty listing is ignored.
- Suspension prevents new work and interrupts incremental and history work. A foreground round already in progress finishes. Local changes still commit to the durable outbox. Resuming makes all lanes due immediately and uses the existing drafts, outbox, and checkpoints.

## Consequences

Safety polls catch missing hints even when a channel still sends heartbeats. Separately scheduled lanes keep a slow history download from controlling foreground work. See the [engine design](../engine/README.md) and [provider contract](../engine/provider-contract.md).

Open: Confirm Gmail project-wide quota and billing requirements before public distribution. Decide which mailbox counts folder providers should show.
