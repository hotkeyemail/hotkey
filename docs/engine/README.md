# Email engine design

Status: agreed design, 2026-11-18, from a structured review with the user. No
code, manifest or dependency change is authorized by this document. Each new
crate still needs its own [approval proposal](../dependencies.md). See the
[decision record](../adr/0006-email-engine-design.md) and the
[milestones](https://github.com/hotkeyemail/hotkey/milestones) for sequencing.

The engine is the provider-agnostic core of Hotkey: it owns mail data, every
user action, synchronization with providers and the state the interface reads.
Gmail is the first provider; IMAP/SMTP is treated as a first-class shape from the
start so the shared design is not Gmail-shaped.

## Contents

1. [Responsibilities and boundaries](#responsibilities-and-boundaries)
2. [Local-first model](#local-first-model)
3. [Domain model](#domain-model)
4. [Commands, receipts and undo](#commands-receipts-and-undo)
5. [Provider adapter contract](#provider-adapter-contract)
6. [Synchronization](#synchronization)
7. [Change notifications and the Gmail relay](#change-notifications-and-the-gmail-relay)
8. [Conflict rules](#conflict-rules)
9. [Sending](#sending)
10. [Drafts](#drafts)
11. [Storage](#storage)
12. [Scheduling, retries and failure states](#scheduling-retries-and-failure-states)
13. [Interface integration](#interface-integration)
14. [Message signals](#message-signals)
15. [Reminders](#reminders)
16. [Content safety](#content-safety)
17. [Runtime and lifecycle](#runtime-and-lifecycle)
18. [Testing](#testing)
19. [Build order](#build-order)
20. [Accounts integration](#accounts-integration)
21. [Dependency candidates](#dependency-candidates)
22. [Relationship to existing code](#relationship-to-existing-code)

## Responsibilities and boundaries

| Owner | Responsibilities |
| --- | --- |
| `crates/engine` | Domain model, per-account mail storage (SQLite + FTS5), attachment file store, synchronization loops, outbox, scheduler, commands, undo, conflict rules, change events, content parsing and sanitization. |
| Provider adapter crates (`crates/gmail`, later `crates/imap`) | Translate between the engine's adapter contract and one provider: authentication use, identifiers, wire formats, capability declaration. Created when each adapter is implemented, not as placeholders. |
| `crates/mail` | Shared runtime for profile startup, account recovery, `app.sqlite` account metadata, credential adapters and Google sign-in. Includes the headless CLI. |
| `apps/desktop` (Rust) | Tauri, IPC and generated bindings, preferences, OS network/focus signals, notifications and build configuration. |
| `apps/desktop` (frontend) | Presentation, keyboard workflow, query snapshots and unacknowledged editing buffers. Never an authoritative mail store. |
| `infra/relay` | Optional Gmail change-notification relay (see [below](#change-notifications-and-the-gmail-relay)). Built after Gmail works with polling. |

The engine takes Tokio and SQLx as dependencies. Both are already approved for
desktop Rust; moving them into the engine is a recorded scope change, not a new
dependency. The engine stays independent of Tauri and of provider identifiers.

Inside the engine, conflict resolution, reconciliation and outbox state
transitions are **pure functions** over plain data, tested without I/O. The
async loops around them are thin.

## Local-first model

The local database is the only source the interface reads. Every user command,
in **one transaction**:

1. applies its effect to local state (optimistic), and
2. records a durable pending operation in the account's **outbox**.

Only after that commit does the engine acknowledge the command. Synchronization
has two halves:

- **Pull** applies remote changes to local state.
- **Push** drains the outbox to the provider.

While an operation is pending, its effect stays layered over incoming remote
state until it succeeds or fails, so a pull never visibly reverts a user's action.

Every operation is in exactly one state, visible to the interface:

| State | Meaning |
| --- | --- |
| `queued` | Durable locally; not yet confirmed by the provider. |
| `synced` | Provider confirmed; retained briefly for undo, then pruned. |
| `failed` | Permanent provider rejection; user can retry or discard. |
| `uncertain` | Outcome unknown and not safely retryable (sends only). |
| `obsolete` | Target no longer exists remotely; no longer meaningful. Not an error. |

## Domain model

### Identity

- Accounts, mailboxes, messages, threads, drafts and attachments have stable
  **internal IDs**. Email addresses are display data.
- Each account stores a mapping from internal IDs to opaque provider references.
  Provider identifiers never leave the adapter or the mapping tables.

### Mailboxes and membership

- A logical message belongs to a **set of mailboxes**. Gmail labels map naturally;
  folder providers are the special case of a set with one member, signalled by
  the `multi_membership` capability.
- Fixed **roles** — Inbox, Sent, Drafts, Trash, Spam, Archive, All — are mapped by
  each adapter onto its provider mailboxes. Custom labels/folders are ordinary
  mailboxes without a role.
- Actions are defined per role and capability. *Archive* removes Inbox membership
  on Gmail and moves to the Archive folder on IMAP.

### Logical messages and remote locations

On IMAP the "same" message in two folders is two server copies. The engine keeps
**one logical message with a set of remote locations**, each a `(sync scope,
provider reference)` pair, for IMAP `(folder, UIDVALIDITY, UID)`.

- Copies within one account are matched by `Message-ID` **plus a content
  fingerprint**. Same `Message-ID` with different content stays separate.
- Membership derives from locations on folder providers. Gmail always has exactly
  one location, with labels as membership.
- Commands target logical messages; the adapter expands them to concrete
  per-location operations (for example `UID MOVE`, or `COPY` + `STORE \Deleted` +
  `UID EXPUNGE`).

### Threads

- Use provider thread IDs when available (`provider_threads`; Gmail `threadId`).
- Otherwise the engine threads by `References` / `In-Reply-To`.
- The conversation is the primary interface unit; actions apply to the whole
  conversation by default.

### Message representation

- Parsed fields (headers, addresses, dates, flags, text parts) live in SQLite.
- Raw MIME is preserved for reparsing and export, compressed, for messages under
  a size threshold (default about 2 MB, set from measurement).
- Larger messages store headers, MIME structure and text/HTML parts and are marked
  `raw_partial`; attachments are fetched on demand. *Keep offline* or export
  completes the raw copy. On IMAP this uses `BODYSTRUCTURE` plus partial
  `BODY.PEEK`; on Gmail, `format=FULL` structure plus attachment fetches.

## Commands, receipts and undo

The [command-driven candidate](../adr/0006-email-engine-design.md) is
adopted. User actions are variants of a typed Rust `Command` enum (archive, move,
add/remove mailbox, read/unread, star, trash, delete permanently, empty trash,
send, save draft, discard draft, …). Keyboard shortcuts, menus and controls all
send the same generated IPC command. Reads and synchronization stay outside the
command path.

`execute(command)` returns either:

- `LocallyApplied { operation_id, undo }` — durable locally, nothing claimed about
  the provider; provider completion arrives later as an event; or
- a typed rejection (unsupported capability, missing target, storage failure, …).

The engine checks capabilities itself; a hidden button is never the only guard.

### Undo

- **Before push:** undo removes the operation from the outbox and restores local
  state. Pending operations on the same target coalesce (archive then unarchive
  cancels out).
- **After push:** undo resolves the receipt in the engine and enqueues the
  compensating changes. It preserves newer local edits to the same fields.
- **While awaiting confirmation:** organizing changes can be replayed safely,
  but undo waits for the provider outcome before choosing how to reverse them.
- **Send:** a configurable undo-send window (default 10 s; 0 disables) holds the
  message in the outbox. Once delivery begins, undo is no longer offered; a
  delivered message is never presented as recallable.
- Undo is available for the last N operations, not an unbounded history.
- Permanent delete and empty trash require confirmation and are not undoable.

## Provider adapter contract

The engine owns loops, cursor-expiry resyncs, retries and progress. Adapters only
translate. The intentionally small contract, revised once the IMAP adapter exists:

| Operation | Purpose |
| --- | --- |
| `capabilities()` | Declare provider behavior (table below). |
| `sync_scopes()` | List scopes: one per account (Gmail) or one per folder (IMAP/JMAP mailboxes), plus the mailbox list and role mapping. |
| `changes_since(scope, cursor)` | Return changes and a new opaque cursor, or `CursorExpired`. |
| `list_page(scope, window)` | Page through messages for initial sync and backfill. |
| `fetch(message refs, parts)` | Fetch headers, structure, text parts, raw MIME or attachments. |
| `apply(operation)` | Perform one pending operation; report success, permanent failure, transient failure or uncertain outcome. |
| `send(mime)` / draft operations | Deliver locally built MIME; create, replace and delete remote drafts. |
| `find_by_message_id(id)` | Locate a message after an uncertain send or a vanished source location. |
| `notification_channels()` | Describe available change-notification channels for the account. |

Cursors are opaque to the engine and stored per sync scope.

### Capabilities (first set)

| Capability | Meaning |
| --- | --- |
| `multi_membership` | A message may be in several mailboxes at once. |
| `provider_threads` | Provider supplies thread identity. |
| `sync_scope` | Change tracking is per account or per folder. |
| `incremental_flags` | Flag changes are reported incrementally (CONDSTORE); otherwise flags are rescanned. |
| `native_move` | Server supports an atomic move. |
| `server_saves_sent` | Server files sent mail itself; otherwise the engine appends to Sent. |
| `push_hints` | Which notification channels are supported. |
| `draft_sync` | Drafts can be stored remotely. |
| `max_message_size` | Largest accepted outgoing message. |
| `custom_keywords` | Server accepts custom flags. |

Add capabilities only when a workflow needs them. The interface disables
unsupported commands; the engine rejects them with a typed `Unsupported` error.

## Synchronization

### Scopes and cursors

The engine stores one opaque cursor per sync scope and schedules scopes by
priority (Inbox, then other roles, then the rest). `CursorExpired` resynchronizes
only that scope: an expired Gmail `historyId` resyncs the account; an IMAP
`UIDVALIDITY` change resyncs one folder.

### First connection and backfill

1. Fetch the mailbox list and role mapping.
2. Fetch the **most recent ~200 Inbox conversations** fully — usable immediately.
3. Fetch the last 30 days across mailboxes, headers first, then bodies.
4. Backfill older history newest to oldest, headers before bodies, in background
   batches. Backfill is lowest priority, pausable, resumable across restarts and
   reports progress and search coverage.
   Each page of conversations carries the coverage of the accounts it lists: the least
   complete one, leaving out accounts without the role or category.

All windows are settings; the default is to backfill the full history.

### Incremental sync

Triggered by change notifications, polling, application focus, network
restoration and after an operation is pushed. Each trigger runs
`changes_since` for the affected scopes and applies results through the pure
reconciliation rules.

## Change notifications and the Gmail relay

Notification channels carry **hints only** ("scope X changed"), never mail data.
A hint triggers `changes_since`; a hint's payload is never trusted as state.

### Channel selection and fallback

Each account uses the best healthy channel:

| Provider | Preferred | Fallbacks |
| --- | --- | --- |
| Gmail | Relay (Pub/Sub) when enabled | `history.list` polling |
| IMAP | `NOTIFY` (RFC 5465) | `IDLE` on INBOX + `STATUS` polling for other folders, then plain polling |

A health monitor demotes to the next channel when a watch call fails, the stream
disconnects, heartbeats stop, no hint arrives within the expected window or the
setting is turned off. It retries promotion with backoff. A long-interval safety
poll always runs because providers may drop notifications. The current channel
is part of account synchronization status.

Polling defaults: about 30 s while focused, 2–5 min in the background; all
intervals are settings. IMAP connections per account are bounded (about 3).

### Why a relay

Google recommends polling for installed applications. Gmail push requires a
Cloud Pub/Sub topic **in the same Google Cloud project as the OAuth client that
calls `users.watch`** ([reference](https://developers.google.com/workspace/gmail/api/reference/rest/v1/users/watch)).
Consuming a subscription requires `pubsub.subscriber` on that project, which an
end user's Gmail sign-in does not grant, and embedding a service-account key in
a distributed app would leak it. A small relay holds the subscriber credentials
instead. Google also documents a limit of one notification per second per user
and occasional delayed or dropped notifications, so polling remains necessary
([push guide](https://developers.google.com/workspace/gmail/api/guides/push)).

### Relay design

- **The desktop calls `users.watch`** with the user's own token, pointing at the
  relay project's topic, and renews it daily (Google requires at least every 7
  days). The relay never holds Gmail tokens and never reads mail.
- The relay pulls `{emailAddress, historyId}` from Pub/Sub and forwards a
  "mailbox changed" hint.
- **Client authentication:** the desktop presents a Google ID token from the same
  OAuth client; the relay checks its audience and that the email matches before
  routing hints for that mailbox. No client can subscribe to another account.
- **Transport:** a long-lived WebSocket with heartbeats; missing heartbeats demote
  the account to polling.
- **Delivery:** at most once. The relay acknowledges Pub/Sub messages immediately;
  polling covers loss. When no client is connected, hints are dropped.
- **Statelessness and privacy:** in-memory routing only, no persistence, no logging
  of addresses or history IDs. The operator can still observe which accounts
  receive mail and when; this is documented, not hidden.
- Open source in this repository (`infra/relay`, Rust) and runnable locally.

### Build configurations

Each build carries the OAuth client ID, the relay URL and whether the relay is
enabled by default.

| Build | OAuth client | Relay |
| --- | --- | --- |
| Official (downloaded from hotkey.email) | Official client | `relay.hotkey.email`, a free service in the same Google Cloud project as the official client; enabled by default and can be turned off in settings. |
| Self-hosted | Builder-supplied client | Disabled by default; Gmail uses polling. The user may configure their own relay URL, which only works in the same Google Cloud project as their OAuth client. |

The relay is never required. Losing it only slows how quickly new mail appears.

## Conflict rules

- **Flags and membership** are recorded as **deltas** ("add Inbox", "remove
  Inbox", "set read") rather than full state. They merge with remote changes;
  the last writer wins per field.
- **Move/archive on IMAP whose source location vanished:** locate the message by
  `Message-ID`. Already in the destination: `synced`. Gone: `obsolete`.
- **Remote deletion:** pending operations on the message become `obsolete`.
  Local drafts are never deleted by remote changes.
- **Ordering:** operations on the same target push strictly in order; different
  targets may push concurrently up to a bound.

## Sending

1. The engine generates the `Message-ID` and builds the final MIME, persisting it
   before any attempt.
2. The message waits out the undo-send window in the outbox.
3. Delivery: Gmail `messages.send`; SMTP for IMAP accounts, then `APPEND` to Sent
   unless `server_saves_sent`.
4. **Ambiguous outcome** (timeout, connection reset, SMTP drop after `DATA`):
   search Sent for the `Message-ID` (Gmail `rfc822msgid:`). Found → `synced`.
   Not found → `uncertain`.
5. An `uncertain` message is **never resent automatically**. The user chooses
   *Send again* or *Mark as sent*; the original is preserved either way.

Sending from a draft always uses this path; Gmail `drafts.send` is not used, so
every provider shares one send and uncertainty model. The remote draft copy is
deleted after a successful send.

## Drafts

- Saved locally first; acknowledgment means durable locally.
- Pushed to the provider (`draft_sync`) after about 5 s without edits and when the
  composer closes. Gmail uses `drafts.create`/`drafts.update`; IMAP appends a new
  copy and deletes the old UID, since IMAP cannot edit in place. The engine
  tracks the current remote location.
- **Conflict:** if the remote copy changed since the last push while the draft was
  edited locally, keep both; the remote version becomes a separate draft.
- Drafts created in other clients are imported and editable.
- Draft attachments are copied into the attachment store and pinned before the
  attachment is acknowledged.

## Storage

### Databases

- One SQLite database (WAL, FTS5) per account, owned by the engine, with checked
  SQLx queries and committed offline metadata.
- The shared `app.sqlite` keeps account metadata, owned by the mail runtime.
- Durability settings follow [engine/storage.md](storage.md)
  (`synchronous=FULL`, macOS full fsync).
- Search index updates commit in the same transactions as message data initially.

### Attachments and raw files

- **Content-addressed files** per account, named by a content hash; duplicate
  attachments share one file.
- SQLite records hash, size, MIME type, referencing message parts, pin state
  (keep-offline, draft) and last access.
- Publication order: write to a temporary file → fsync → rename into place →
  commit the database row. A startup sweep removes files with no row.
- Unpinned downloads are evicted least-recently-used under a size budget. Pinned
  files (keep-offline, drafts, unsent mail) are never evicted.
- `sled` was evaluated and rejected; see the
  [decision](../adr/0006-email-engine-design.md).

### Migrations and recovery

- Forward-only, checked SQLx migrations. Each account database is copied as a
  backup immediately before migrating.
- Disposable data (FTS index, parsed caches) can be dropped and rebuilt with
  visible progress.
- User-authored state (drafts, outbox, unsent mail, pinned attachments) is never
  dropped or reset.
- Failed migration: stop, keep the backup, show the error, and accept no saves
  for that account.

### Storage gate

The [measurement gate](storage.md#experiment-and-decision-gate) is carried
out as **automated tests on the real schema**, driven by fake-provider backfill:
sustained mixed load, checkpoint/FTS maintenance, crash and restart, and multiple
accounts. It must pass before Gmail dogfooding, not before implementation starts.

Implemented in `crates/engine/tests/storage_gate.rs` (killed-process,
interrupted-sync and multi-account tests in the ordinary suite; the 100,000-message
measurement is opt-in), with the disk-full case in the store's unit tests. Results
are recorded in
[engine/storage.md](storage.md#storage-gate-results--2026-11-18).

### Robustness behavior

- **Shutdown:** `Engine::shutdown(grace)` stops workers, aborting any still
  running at the deadline, then checkpoints and closes each database. Aborting is
  safe: writes are transactions, queued changes are in the durable outbox, and sync
  resumes from saved checkpoints.
- **Worker failure:** a panic in a worker is reported as a failure event, not
  silently swallowed.
- **Migrations:** an existing database is copied aside (`VACUUM INTO`) before a
  migration changes it; a failed migration leaves it at its previous version.
- **Write-ahead log:** backfill runs non-blocking `PASSIVE` checkpoints between
  pages and at pass end, escalating to a bounded `TRUNCATE` only when WAL growth
  crosses its compaction or starvation threshold (and always truncating on
  account close; see [ADR 0013](../adr/0013-storage-attachments-and-search.md)).
- **Page queries:** conversation paging, totals, sparse labels, and per-mailbox
  unread counts read from the transactionally maintained `mailbox_conversations`
  projection. Lists start with the newest conversations. Each subsequent page
  starts strictly after the last conversation on the previous page in descending
  order of arrival time, account ID and message ID. New arrivals leave that
  position unchanged. A single-account list rejects another account’s cursor.

## Scheduling, retries and failure states

### Per-account worker priorities

1. Outbox pushes and sending.
2. On-demand fetches (opening a message, attachments).
3. Incremental synchronization.
4. Initial synchronization window.
5. Backfill.

Global limits across accounts bound network concurrency and CPU-heavy work
(parsing, indexing). Backfill writes in **time-bounded batches** (for example
≤ 20 ms per transaction) so a draft save is not queued behind a large import;
the first storage probe saw about 109 ms waits with 100-message batches.

### Retries

- **Transient** (network, 429, 5xx, IMAP `BYE`): per-account exponential backoff
  with jitter and a cap, visible as connection/synchronization status.
- **Permanent** (invalid request, too large, recipient rejected): operation
  becomes `failed` with retry/discard.
- **Credentials rejected:** the existing reconnect-required state pauses push and
  pull and preserves the outbox.

## Interface integration

- The engine emits **typed change events** for threads, mailboxes, counts and
  drafts, plus synchronization progress and operation-state snapshots. It never
  pushes whole datasets.
- The frontend invalidates the affected TanStack Query keys and refetches paged
  queries (thread lists, thread detail, search) over generated IPC. This replaces
  time-based inbox freshness.
- **Pagination is keyset-based**: each page returns a cursor over `(date,
  account, id)`, stable while synchronization inserts mail.
- A conversation's [message signals](#message-signals) are one read, `thread_signals`,
  cached under the account's query key, so the change event that follows a body
  download refetches them. Backfill emits no event; its results show on the next read.

### Unified and per-account views

A view is an **account scope** (all, a chosen set, or one account) combined with a
**mailbox selector** (a role or a specific mailbox).

- Role views work for All Accounts and for one account; *Unified Inbox* is the Inbox role
  across all accounts.
- Custom folders are per-account, listed grouped by account under All Accounts.
- Cross-account pages merge each account's sorted keyset results; unread counts
  sum; cross-account search merges the same way. No cross-account tables.
- Commands always target a concrete `(account, message)`, so actions behave
  identically under either scope.
- Composing: replies send from the receiving account; new messages use the account named
  in the address, else the account the sidebar is filtered to, else the one viewed last, and
  the composer's From field changes it.
- The sidebar's scope (All Accounts or one account) is a saved choice, All by default; the
  command palette and Option or Alt plus a digit switch it. See
  [the decision](../adr/0009-accounts-authentication-and-lifecycle.md).

### Conversation counts

One rule in the engine decides what a mailbox's conversations are counted from, and
the list, its total, its unread badge and the provider's figures all use it:

| Mailbox | Counts |
| --- | --- |
| Inbox | Its conversations, except the [reminded](#reminders) ones |
| Inbox category | The Inbox mail that carries it, except the reminded conversations |
| Starred | Plain and colored stars together, each conversation once |
| Any other mailbox | All of its conversations |

- The unread badge of a mailbox equals the total of its unread list, for one account and
  under All Accounts. A label with labels below it is the exception: its badge sums them,
  as [ADR 0010](../adr/0010-folders-labels-and-conversations.md) decides.
- While older mail is still downloading, the provider's count replaces the local one, with
  queued changes applied and hidden conversations left out, and never goes below zero. A
  provider counts single whole mailboxes, so categories, Starred with colored stars and the
  list of a label with labels below it always use local counts.

### Search

Local only: word-based FTS5 with sender, recipient, date, mailbox and
attachment filters, showing coverage while backfill runs. Provider-side search
for not-yet-downloaded history is deferred and not designed.

The query takes search words and `from:`, `to:`, `after:YYYY-MM-DD`,
`before:YYYY-MM-DD`, `in:Mailbox` (one-word mailbox names) and `has:attachment`.
Predicates combine with AND, date bounds use UTC (inclusive after, exclusive
before), and unknown operators remain literal text.

The engine has one search read, over one account or every readable account. It
lists conversations like the other conversation lists, in the same order and with
the same page position:

- A row is represented by the conversation's newest matching message. Its message
  and unread counts cover the whole conversation, whichever mailbox the messages
  are in.
- Trash and messages the provider no longer has never match. The unread filter
  requires the matching message itself to be unread.
- `in:` is looked up by name in each account; an account without that mailbox has
  no matches.
- A one-account search refuses a position from another account.
- Each page reports the coverage of every searched account and the least complete
  of them.

## Unsubscribe headers

A message that carries `List-Unsubscribe` headers (RFC 2369, RFC 8058) records how it offers to end
a subscription, read when its body is stored. `thread_unsubscribe` returns the method of a
conversation's newest message, or none.

- **One-click:** an `https` address and `List-Unsubscribe-Post: List-Unsubscribe=One-Click`.
- **Mailto:** an address to send to, with the subject the sender asked for. It wins over a plain link.
- **Link:** an `https` page.

Any other scheme, an address with user information, a malformed host, an address over 2,048 bytes or
a header beyond its first 8 KiB and eight entries is ignored. The engine does not contact the address:
that, and its private-network checks, belong to the desktop layer. Mail stored before the headers were
read offers none until its body is downloaded again. The values are message content: `Debug` names
only the method.

## Calendar invitations

A message with a `text/calendar` (or `application/ics`, or `.ics`) part records its first event when
its body is stored: summary, place, start, optional end and the number of the part that holds it.
Only parts of 64 KiB or less, once decoded, are read. A larger part is skipped, so a message whose only
calendar part is larger records no event, and `thread_invite` returns `None` when it is the newest in its
thread. Only the event's own properties are read, not those of a nested alarm.
`thread_invite` returns the newest message's event with the attachment that opens it, so the desktop
can hand the file to the system calendar. The invitation part is listed as an attachment named
`invite.ics` when the sender gave no name, so the system recognizes it.

The reader is plain code with no time-zone database, so only a UTC time is an absolute instant. A time
with a zone name or none is kept as written (`wall`) and a date with no time is `all_day`; both are
counted as UTC and shown as written. A cancellation, reply, counter-proposal or refresh offers nothing,
and an event without a readable start offers nothing. Fields are bounded and one-line. Mail stored
before this was read offers nothing until its body is downloaded again. The event is message content:
`Debug` shows nothing of it.

An invitation that asks for an answer (`METHOD:REQUEST` with a `UID`, a `mailto:` organizer and no
`RECURRENCE-ID`) also records what a reply needs: UID, sequence, organizer and the invited addresses
(at most 100). `thread_invite` sets `can_reply` when the account's own address is invited. A request for a whole
series is answered for the series; one for a single instance (`RECURRENCE-ID`) is not, a request without those fields offers no reply, and an
alias that is not the account's address does not match.

`rsvp` answers it: it queues a calendar reply (`METHOD:REPLY` with the organizer, UID, sequence and the
account's `PARTSTAT`) to the organizer through the outbox, as a `multipart/alternative` of a short note and the
`text/calendar` part. It is stored before it returns and can be undone like any send; an undo puts the
plain note among the drafts. It refuses (`OperationUnavailable`) unless `can_reply`.

## Message signals

Facts found in a message's text, such as a verification code, that the interface can
offer as actions. They are derived data in the account database.

- The extractor runs whenever a body becomes complete: when a complete message is added
  and when sync downloads a body. It reads at most the first 64 KiB of the subject and of
  the body with linear-time scanning and no new dependency. Extraction runs before the
  writer lock is taken on the download path, and the signals commit with the body.
- A run row records the extractor version that analyzed a message, so "found nothing"
  differs from "not analyzed yet". Bumping `EXTRACTOR_VERSION` hides older signals until
  they are recomputed.
- Only the newest message of a conversation counts, so an old signal never outlives a
  newer reply. A message without a complete body has no signals.
- Each signal has a kind, a value, a short whitespace-collapsed excerpt as evidence and a
  confidence from 0 to 100. Precision beats recall: a signal is emitted only when the
  text names its purpose near the value. The list per message is bounded.
- Signals are message content: no `Debug` output of values, never logged.

Mail stored before an extractor existed, or analyzed by an older version, is analyzed by a
small task that starts when the account opens and needs no provider, so an account whose sync
is stopped, offline or signed out still gets its stored mail analyzed. It works newest first.
A step inspects at most 1,024 message IDs and analyzes at most 32 of them, then advances past
everything it inspected, so a mailbox that is already analyzed costs nothing more after one
pass. It extracts outside the writer lock, commits the batch in one transaction and pauses
briefly between steps, so cancelling it loses nothing and foreground writes are not starved.
Removing the account or shutting down stops it. When it has analyzed anything it announces a
change once, so a conversation already open refetches its signals. The cursor lives in the
task, so a restart rescans once. New mail needs no backfill because its signals commit with
its body.

Meeting links are `https` links to a join page of Zoom, Google Meet, Microsoft Teams or Webex.
The host must be the provider's domain or a subdomain of it, with no user information or port,
and the path must have the shape of a join page, so a pricing page, a lookalike host or a link
nested in another address is not a meeting. The value is the link as written, with its query,
since a Zoom passcode lives there; the evidence is only the provider and host. Adding a provider
means adding its domain, its join path and a test.

Dates are found only when a cue word such as "on", "by", "until", "due", "el" or "hasta" stands
within three words before them, so a date in a signature or a past-tense sentence is left alone.
The written forms are `YYYY-MM-DD`, "December 3, 2026", "3 December", "3rd of Dec" and "3 de
diciembre de 2026", in English and Spanish. A numeric day/month form such as "12/3" is never
read, because it can mean two dates. The value is `YYYY-MM-DD`, or `--MM-DD` when the text gives
no year; the interface resolves a missing year from the message's arrival date. The evidence is
the cue and the date only. Adding a language means adding its months and cue words and a test.

Verification codes are recognized by a word for "code" near the digits, in English, Spanish,
Catalan, Italian, French and German, with a linking verb accepted after the digits in the same
languages. A qualifier next to that word, such as postal, ZIP, promo, discount or tracking,
means it is not a verification code. Adding a language means adding its words and a test.
Bumping the extractor version recomputes older results. Recognizing meaning across languages
without word lists is what the on-device model is for (see the
[2026-11-24 decision](../adr/0020-on-device-ai-and-reminders.md)).

The extractors and their fixtures are synthetic. The desktop read is a separate step.

## Reminders

A reminder sets a conversation aside until a time. It is local: no provider operation, no
outbox entry, no synchronization. It lives in the account database as one row per thread
(`reminders`: thread, due time, creation time), so one thread has at most one reminder and
setting another replaces it. Times are milliseconds since the Unix epoch, and the caller
passes `now`, so the engine reads no clock.

- **Hiding.** A conversation with a reminder is left out of the Inbox and its categories: the
  list, its total, the unread badge and the
  [provider's figures](#conversation-counts). Other mailboxes and search still show and count
  it. A due reminder still hides its conversation until it is opened. The Reminded and Remind
  Me lists come from `reminders`, soonest first, capped at 200, across readable accounts. The
  unread filter applies before the cap, and the list's total counts past it.
- **Ending.** A database trigger removes the reminder when a message arrives in its thread at or
  after the time the reminder was set, so a reply returns the conversation to the Inbox
  whichever path inserted it. Recording a change that takes a message out of the Inbox
  (archive, trash, spam, a move into another mailbox) removes it in the same transaction, so a
  reminder never outlives "done". Undoing that change does not bring it back.
- **Undo.** `set_reminder` and `clear_reminder` return the earlier due time; `restore_reminder`
  puts it back. The caller keeps that value as the undo.

## Content safety

- The engine parses MIME, extracts plain text for indexing and produces
  **sanitized HTML**: scripts, event handlers and active elements removed. The
  desktop reader retains formatting and HTTPS image/stylesheet references under
  the [latest remote-content policy](../adr/0012-reader-html-rendering-and-remote-content.md).
  CSS is confined to the frame rather than treated as safe for the application DOM.
- The desktop renders sanitized HTML in an isolated, sandboxed frame with a strict
  content security policy as a second, independent layer.
- Message content has no `Debug` output and is never logged.

## Runtime and lifecycle

- Desktop Rust passes the engine a Tokio runtime handle and its collaborators: a
  small credential-provider trait (Keychain), provider adapters and settings. The
  engine never stores secrets.
- Adapters refresh access tokens through the credential provider.
- The engine runs one worker per account.
- **Shutdown:** stop accepting commands, let in-flight transactions commit, cancel
  network requests, with a time bound. Unfinished work resumes safely on the next
  launch because the outbox is durable and per-target ordered.

## Testing

- In-memory, scriptable **fake providers** ship with the engine's test support
  from the start:
  - *Gmail-like:* labels, one account-wide cursor, provider threads.
  - *IMAP-like:* folders, per-folder cursors, `UIDVALIDITY` resets, no CONDSTORE,
    duplicate copies across folders, no provider threads.
- Fault injection: connection drops at any step, expired cursors, ambiguous sends,
  429 responses, remote deletions and concurrent remote edits.
- Shared behavior tests run against both fakes, so IMAP's shape is exercised
  before an IMAP adapter exists.
- Pure conflict and outbox rules have direct unit tests; persistence tests use real
  disposable SQLite databases.
- Live-provider tests remain opt-in and separate.

## Build order

Revised 2026-11-18 so development starts with real providers
([decision](../adr/0009-accounts-authentication-and-lifecycle.md)).

1. Move mail storage into the engine and let the account lifecycle drive it:
   `accounts/<id>/` layout, open/start/pause/remove interface, access-token
   interface, synchronization status, removal of the demo accounts, Gmail
   full-access consent at sign-in and real sign-in in onboarding.
2. Domain model and schema: mailbox sets with roles, logical messages with
   locations, threads, keyset pagination.
3. Gmail adapter read path together with the synchronization core (scopes,
   cursors, initial sync, incremental sync, backfill, scheduler), with the
   Gmail-like and IMAP-like fake providers for tests.
4. Commands, outbox, undo and change events wired into the desktop.
5. Storage gate as automated tests.
6. Gmail actions, sending and uncertain-send recovery; begin dogfooding.
7. Draft synchronization.
8. Relay (`infra/relay`) and the Gmail relay channel.
9. IMAP/SMTP adapter (M4), validating the shared contract.

## Accounts integration

The account lifecycle decides whether an account exists and is authenticated;
the engine owns its mail.

| Lifecycle event | Engine response |
| --- | --- |
| Startup recovery | Open every non-removed account's store (local mail readable while disconnected); start workers only for authenticated accounts. |
| Connect acknowledged | Create the store, start the worker, begin initial sync. |
| Reconnect, same identity | Resume the worker; mail and outbox kept. |
| Refresh rejected during sync | Report to `credentials_rejected`; reconnect required; worker paused, outbox kept. |
| Disconnect | Pause the worker, then the lifecycle deletes credentials; local mail kept. |
| Remove | Engine reports unsent drafts and pending operations for the confirmation; the row is deleted first (it is the authority), then `accounts/<id>/`; the startup sweep deletes mail whose row is gone, so no separate pending-removal flag is needed. |

Sign-in requests `openid email https://mail.google.com/`. The engine obtains
access tokens through an interface implemented by the Google credential adapter from the Keychain
refresh token; tokens stay in memory.

## Dependency candidates

Candidates only; each needs a full proposal and explicit approval before any
manifest change:

- MIME parsing (for example `mail-parser`) and building (for example `mail-builder`).
- HTML sanitization (for example `ammonia`).
- Compression for raw MIME (for example `zstd`).
- Content hashing for attachments (for example `blake3` or `sha2`).
- Gmail REST transport, reusing the approved HTTP stack where possible.
- Later: IMAP and SMTP clients, WebSocket client/server and a Pub/Sub client or
  plain REST calls for the relay.

Tokio and SQLx moving into the engine is a recorded scope change of approved
dependencies, not a new adoption.

## Relationship to existing code

- Build step 1 is implemented: the engine owns per-account storage
  (`crates/engine/src/store`) and the account registry
  (`crates/engine/src/registry.rs`); the lifecycle opens and removes accounts; the
  demo accounts and the `Mailbox` seam are gone. Pending changes still record the
  value they set. Sync workers, the access-token interface and the sync status
  dimension arrive with their first consumer in build step 3.
- Build step 2 is implemented: mailboxes with roles, set membership, threads,
  server locations and delta-based pending operations (migration 0002), with
  keyset pages through IPC and the inbox. `Folder` remains as the derived
  Inbox/Archive/Trash view the interface organizes by. Still to come: header
  threading, conversation-level lists and actions, cross-account queries.
- The `organize_message` IPC command and the frontend re-read-after-command flow
  remain; change events later replace time-based freshness.
- Build steps 3 to 5 are implemented: Gmail read synchronization with resumable
  backfill, the organizing outbox with undo, and the storage gate (results in
  [engine/storage.md](storage.md#storage-gate-results--2026-11-18)).
- Build steps 6 and 7 are implemented: Gmail actions, sending with an undo window
  and uncertain-send recovery (`crates/engine/src/outgoing.rs`,
  `sync/sending.rs`, `store/outgoing.rs`, migration 0009), reply headers (0010) and
  drafts with provider synchronization and keep-both conflicts
  (`crates/engine/src/drafts.rs`, `sync/drafts.rs`, `store/drafts.rs`, 0011), with
  the Gmail adapter in `crates/gmail`. Decisions and deferrals are in
  [adr/README.md](../adr/0004-sending-drafts-and-uncertain-send-recovery.md).
  Provider `DRAFT`-labelled messages still sync as mail rows, so the interface lists
  drafts from the draft store, never from the Drafts mailbox page.
