# Provider adapter contract

Status: revised 2026-12-03 from IMAP adapter implementation. The authority is
`crates/engine/src/provider.rs::MailProvider`; this document records its behavioral
obligations. Gmail, IMAP/SMTP and the label/folder fakes exercise it.

## Ownership and identity

An adapter represents one account. It translates provider identifiers, authentication,
protocol semantics and errors. The engine owns durable state, scheduling, retries,
conflict rules, indexing and UI-independent commands. Credentials belong to desktop
Rust and the credential store, not the engine. Opaque identifiers/cursors must never
be parsed by the engine or logged with mail content.

Application capabilities describe local commands and membership semantics;
`supports_*` methods describe remote operations. Unsupported sending is refused
before a connected account queues a send. Unsupported provider drafts stay local.
Do not claim support while relying on the trait's default failure implementations.

### Provider differences

- **Gmail**: Single scope (`account`), labels provide multi-membership, API-based
- **IMAP/SMTP**: One scope per folder, no multi-membership, IMAP for read/organize,
  SMTP for send. Location is `(folder, UIDVALIDITY, UID)`. `UIDVALIDITY` change
  triggers re-import with `Message-ID` + header fingerprint matching.

## Synchronization and cancellation

- List mailboxes with their fixed roles, then list scopes in priority order.
  Labels share a scope; folders may have separate scopes. IMAP returns one scope
  per folder (INBOX first, then special-use, then other subscribed folders).
- Capture a change cursor before listing. Pages must be replayable and stable enough
  to resume; location identity makes repeated imports idempotent. The engine commits
  imported messages before advancing their checkpoint.
- Change pages describe changes since the cursor. Return `CursorExpired` for lost
  history and `PageExpired` for a lost listing token, never a successful empty page.
  Reconciliation compares references before removing missing memberships.
  Adapters with paged history implement `changes_page` to return bounded pages;
  the default single-page implementation is sufficient for providers without paging.
- Metadata, state and raw fetches must agree on location identity. A disappearing
  message returns `MessageMissing`; a transient network failure never means deletion.
- Futures may be dropped during disconnect, suspension or bounded shutdown. Avoid
  orphaned work and unbounded tasks. An externally completed write may outlive its
  future: the rules below determine how to recover.
- Notification channels only hint that a pull is needed. Their heartbeat contract,
  health monitor and safety poll preserve correctness when notifications are lost.
  IMAP uses IDLE with a 29-minute heartbeat (just under the typical 30-minute server
  timeout). Providers without notifications return `None` from
  `open_notification_channel` and fall back to polling.
- Lane handles share the same account and budget. Organizing, sends and drafts stay
  foreground work; background work cannot consume its reserved capacity.
  IMAP implements per-lane handles via `with_lane` with a request budget of
  ~2000 units/minute, 200 burst, 80% default share.

## Writes and uncertainty

Organizing applies absolute deltas, idempotently. The engine may replay an attempt
whose response was lost; newer changes on the same target cannot overtake it.
Report permanent rejection separately from temporary failure.

Sending is not idempotent. Once a request may have reached the provider, never retry
internally. The engine persists the attempt and searches Sent by the generated RFC
Message-ID. A negative lookup does not prove non-delivery; the message stays uncertain,
is rechecked, and is never automatically sent again.

A failed draft save may have created a remote draft. The engine searches by Message-ID
before creating another. Revisions protect acknowledged edits against stale uploads.
Deleting a draft or folder already gone is success. Deleting a folder never deletes its
messages: a label provider only takes the label off, and a provider where each message
lives in one folder moves them to its Archive before it deletes the folder (the engine
refuses when there is no Archive).

## Folders

To the interface a label and a folder are the same thing, a folder. An adapter that
manages them implements `supports_folder_management`, `create_folder`, `rename_folder` and
`delete_folder`, whatever the provider calls them. Renaming returns the folder with its
current reference: a label keeps its identity, while a folder provider's reference is its
wire name and changes with the name. The engine stores the returned reference so the
folder keeps its identity locally. Deletion returns a `FolderDeletion`
receipt: label providers return no relocations; folder providers report the old
server location and every replacement location for each moved copy, one entry per copy.
Folder adapters also implement `drain_folder`, which moves the folder's current mail to
the Archive and reports the same receipts; the engine stores those before
`delete_folder` runs, so a failed deletion still leaves the retry a record of every copy
the pre-drain moved. Copies the adapter moves later inside `delete_folder` are reported
only when it succeeds; a failure after those moves loses their receipts until the
deletion is retried, which is why adapters should keep the pre-drain complete. The
engine commits the deletion receipt as soon as the provider answers, then replaces the
moved copies in the transaction that removes the local folder, so a retry after a failed
local removal still applies the moves even though the provider then reports the folder
already gone. A push answered after the deletion stores the replacement copies instead of the moved
one. If committing the receipt itself fails, the moves are lost until the next sync.
The engine's `Change::MoveToMailbox` moves a message into one with the provider's
own meaning. A provider with one folder per
message must resolve each fixed role in this order: the declared special-use flag (RFC 6154
such as `\Archive`), then a well-known name, and otherwise create the mailbox the first
time the role is needed, after a one-time confirmation per account that is remembered. If the
server refuses, the action fails visibly and the account needs attention; it never fails
silently. Fakes cover a folder provider with and without an Archive.

### IMAP folder specifics

IMAP uses `CREATE`/`RENAME`/`DELETE` with `SUBSCRIBE`. A rename returns the new wire
name as the reference. Deletion uses a tombstone rename (`name (deleting)`) before
draining to Archive, so mail arriving during deletion doesn't reach the mailbox being
removed. A folder with children is refused because `RENAME` would carry them to
untracked references. Creation adopts an existing mailbox (retry-safe after failed
subscribe). The `color` field in `RemoteMailbox` is for Gmail labels; IMAP folders
leave it `None`. Conversation counts in `RemoteMailboxCounts` are Gmail-specific;
IMAP returns `None`.

## Request budget and cost model

Adapters that meter requests implement a cost model. IMAP uses a token bucket
with ~2000 units/minute, 200 burst, 80% default share (adjustable via
`set_request_budget`). Costs per operation: SELECT (5), SEARCH (10),
FETCH_SUMMARY (15), FETCH_HEADERS (20), FETCH_MESSAGE (40), STORE_FLAGS (10),
COPY (15), APPEND (30), EXPUNGE (10), LIST (10), STATUS (5), IDLE (1),
CREATE/RENAME/DELETE (10), SUBSCRIBE (5). Three lanes (Foreground, Incremental,
Backfill) share the budget with Foreground borrowing up to 2× burst, Incremental
waiting for tokens, and Backfill leaving a reserve. Throttling halves the rate
and pauses background lanes; recovery is one step per quiet interval.

## Failure mapping and privacy

`Temporary` retries with bounded backoff; `AuthorizationRejected` stops the worker
and requires reconnect; cursor/page expiry follows the recovery paths above;
`Failed` exposes a permanent safe failure. Return no raw diagnostics through UI
errors. Metrics are bounded aggregate counts and latency buckets, never addresses,
message content, tokens or provider identifiers.

## Automated evidence

- `tests/sync.rs`: both membership shapes, replay, expired cursors/listings,
  interrupted reconciliation, persistent checkpoints and requested bodies.
- `tests/outbox.rs`: idempotent replay after lost responses, ordered edits and undo.
- `tests/sending.rs`: lost responses, delayed Sent visibility and repeated restarts
  without duplicate delivery.
- `tests/drafts.rs`: acknowledged local edits, restart, uncertain upload recovery
  and remote changes.
- `tests/lifecycle.rs`: suspension, cancellation, notification loss and polling.
- `tests/reliability.rs`: authorization failure followed by expired-history recovery
  preserves queued intent for label and folder providers.
- `tests/storage_gate.rs`: killed-process acknowledgment, disk-full atomicity and
  account isolation; the large performance measurement remains opt-in.

These are synthetic checks, not live-provider, native isolation, accessibility,
performance or daily-use acceptance.
