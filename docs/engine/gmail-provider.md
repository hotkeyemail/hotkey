# Gmail provider

The Gmail provider implements the shared [provider contract](provider-contract.md) in
`crates/gmail`. The engine owns message state, synchronization cursors and user actions;
the provider translates Gmail identifiers, labels, API responses and errors. Desktop Rust
owns OAuth and credentials. The Gmail API is the first provider and uses REST.

## Synchronization

- Import mailbox labels as scopes and preserve Gmail system-label semantics in the
  provider. The interface and engine use folders; Gmail label names stay in the adapter.
- Use `messages.list` and message metadata/raw reads for initial sync. Use
  `history.list` with a durable per-account cursor for incremental changes.
- Treat expired history as a recovery path that re-lists and reconciles; never interpret
  an API error or partial page as an empty mailbox.
- Push notifications are hints only. The desktop owns `users.watch`, and polling
  `history.list` remains the correctness fallback. See the [relay service](../services/relay.md).

## Labels and actions

Map `CATEGORY_*` labels to engine categories, star labels to the engine star state, and
other labels to folder membership. Keep provider IDs opaque. Apply writes idempotently
where possible, and reconcile uncertain outcomes before retrying. Sending is never
retried automatically once Gmail may have accepted the request.

## Quotas and failures

Respect Gmail project quota with a bounded per-account request budget and foreground
capacity for user actions. Retry temporary failures with bounded backoff. Authorization
rejection pauses provider work and requests reconnect; expired cursors trigger recovery.
Errors exposed to the UI must omit raw diagnostics, addresses and message content.

The [decision record](../adr/README.md) and [milestones](https://github.com/hotkeyemail/hotkey/milestones) define accepted
behavior and implementation status.
