# Hotkey engine

The initial production Rust boundary for local email behavior. No UI framework,
provider API, external dependency, storage, credentials or network access.

`Engine` routes account-scoped queries to registered `Mailbox` implementations.
`synthetic::demo_engine()` provides two temporary fixture accounts. Queries are
bounded; typed errors distinguish invalid pages, missing accounts/messages,
capability restrictions and unavailable sources. Message content has no Debug
implementation and must not be logged.

The `account` module holds pure account rules: provider-verified identity, stored
and displayed authentication state, and the recovery decision for interrupted setup.
It performs no I/O; desktop Rust applies its decisions to SQLite and the OS
credential store.

The `organize` module is the first slice of the M1
[command-driven engine evaluation](../../docs/decisions.md#command-driven-engine-candidate).
`Engine::execute` takes a typed `Command` (a message target plus a `Change`:
move to Inbox/Archive/Trash, or set unread), checks the account's `organize`
capability, and returns `Outcome::Unchanged` or `Outcome::Recorded { undo }`.
Changes set values rather than toggle, so a pending change can be replayed safely;
undo is just another recorded command restoring the changed property only.
`Mailbox::record` is the per-account seam: an adapter applies the local state
change and records it for synchronization atomically, returning only once both
are saved. `Mailbox` methods return boxed std futures so storage-backed adapters
never block, without tying the engine to an async runtime. Desktop Rust's SQLite
`MailStore` is the durable adapter; the in-memory `SyntheticMailbox` is not durable.
Desktop exposes `execute` as the `organize_message` IPC command. Not yet covered:
drafts, sync status (queued/synchronized/failed) and cancellation; the interface
is not adopted yet.

The read side of the seam is deliberately small. It is not the finalized
provider synchronization API, a public plugin ABI, or validation of Gmail/IMAP
semantics. Real adapters will map provider identifiers internally and synchronize
local data off the UI thread. Draft saves need their own durable design.

Run Cargo formatting, Clippy and tests from the repository root; see
[development instructions](../../docs/development.md#initial-production-engine).
