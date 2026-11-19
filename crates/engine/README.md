# Hotkey engine

The framework-independent core of Hotkey: each account's local mail storage,
queries and organizing commands. No UI framework, provider identifiers,
credentials or network access. The adapter obligations are in the
[provider contract](../../docs/provider-adapter-contract.md). The agreed direction is in the
[email engine design](../../docs/email-engine-design.md).

## Accounts and storage

Desktop Rust's account lifecycle decides which accounts exist and drives the
engine (see the design's "Accounts integration"):

- `Engine::new(accounts_directory)` starts with no open accounts.
- `Engine::open_account` opens (creating on first use) the account's
  `accounts/<id>/mail.sqlite`, or updates the profile of an open account. If the
  database cannot be opened, the account stays listed and its mail operations fail
  with `SourceUnavailable`, so the failure is visible.
- `Engine::remove_account` closes the account and deletes its directory.
  `Engine::remove_unknown_accounts` deletes mail whose account record is gone,
  repairing a removal interrupted between deleting the record and the mail.
- `Engine::unsent_work` counts what a removal would destroy.

`store` holds the per-account database: plain-text messages, their state and the
changes awaiting synchronization. `store::database` opens every Hotkey database,
including the desktop's `app.sqlite`, with the shared durability settings (WAL,
`synchronous=FULL`, `fullfsync`, one writer and a small read-only pool).
Migrations live in `migrations/`; regenerate the committed SQLx metadata after
changing a query or migration (see
[development instructions](../../docs/development.md)).

## Queries and commands

Queries are bounded; typed errors distinguish invalid pages, missing
accounts/messages, capability restrictions and unavailable storage. Message
content has no `Debug` implementation and must not be logged.

`Engine::execute` takes a typed `Command` (a message target plus a `Change`: move
to Inbox/Archive/Trash, or set unread), checks the account's `organize`
capability, and returns `Outcome::Unchanged` or `Outcome::Recorded { undo }`. The
state change and its pending row commit in one transaction. Changes set values
rather than toggle, so a pending change can be replayed safely; undo is another
recorded command restoring only the changed property. Desktop exposes it as the
`organize_message` IPC command.

`Engine::add_messages` seeds local messages. Connected accounts synchronize through
`MailProvider` and the engine worker; provider-specific behavior stays in adapters.
Search supports `from:`, `to:`, `after:YYYY-MM-DD`, `before:YYYY-MM-DD`,
`in:Mailbox` (one-word mailbox names) and `has:attachment`. Predicates combine
with AND, date bounds use UTC (inclusive after, exclusive before), and unknown
operators remain literal text. Search pages show one newest matching message per
thread. Structured `SearchFilters` also support mailbox IDs and optional grouping.
`search_unified` merges accounts with per-account coverage; `UnifiedRole` lists the
same mailbox role across accounts. These unified extensions are engine APIs;
desktop navigation currently exposes the unified Inbox only.

The `account` module holds pure account rules: provider-verified identity, stored
and displayed authentication state, and the recovery decision for interrupted
setup. Desktop Rust applies its decisions to `app.sqlite` and the OS credential
store.

Run Cargo formatting, Clippy and tests from the repository root.
