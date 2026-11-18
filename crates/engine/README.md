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

This read-only local-source seam is deliberately small. It is not the finalized
provider synchronization API, a public plugin ABI, or validation of Gmail/IMAP
semantics. Real adapters will map provider identifiers internally and synchronize
local data off the UI thread. Persistence and durable acknowledgments must be
designed before mutations or draft saves are introduced.

Run Cargo formatting, Clippy and tests from the repository root; see
[development instructions](../../docs/development.md#initial-production-engine).
