# Provider adapter contract

Status: implemented interface, 2026-11-19. The authority is
`crates/engine/src/provider.rs::MailProvider`; this document records its behavioral
obligations. Gmail and the label/folder fakes exercise it. A production IMAP adapter
has not validated it yet; revise it from that implementation rather than inventing
IMAP behavior now.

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

## Synchronization and cancellation

- List mailboxes with their fixed roles, then list scopes in priority order.
  Labels share a scope; folders may have separate scopes.
- Capture a change cursor before listing. Pages must be replayable and stable enough
  to resume; location identity makes repeated imports idempotent. The engine commits
  imported messages before advancing their checkpoint.
- Change pages describe changes since the cursor. Return `CursorExpired` for lost
  history and `PageExpired` for a lost listing token, never a successful empty page.
  Reconciliation compares references before removing missing memberships.
- Metadata, state and raw fetches must agree on location identity. A disappearing
  message returns `MessageMissing`; a transient network failure never means deletion.
- Futures may be dropped during disconnect, suspension or bounded shutdown. Avoid
  orphaned work and unbounded tasks. An externally completed write may outlive its
  future: the rules below determine how to recover.
- Notification channels only hint that a pull is needed. Their heartbeat contract,
  health monitor and safety poll preserve correctness when notifications are lost.
- Lane handles share the same account and budget. Organizing, sends and drafts stay
  foreground work; background work cannot consume its reserved capacity.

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
Deleting a draft or label already gone is success. Removing a label does not delete
its messages.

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
