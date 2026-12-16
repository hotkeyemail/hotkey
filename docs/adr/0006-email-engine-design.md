# Email engine design

Date: 2026-11-20

Status: accepted

## Context

Hotkey needed one set of mail rules for keyboard shortcuts, menus, and other controls, with durable local acknowledgment and recovery when the provider is unavailable. The same mail model had to support both Gmail labels and providers that keep a message in one folder. Desktop and headless use also had to share ownership of the same profile data.

## Decision

- The framework-independent Rust engine owns mail commands, storage, the outbox, scheduling, and synchronization. Desktop and headless clients open the same `MailRuntime`, which owns account metadata, credential adapters, Google authorization, and engine startup and shutdown. One runtime at a time owns a profile because it coordinates writers, download workers, and attachment maintenance. Tauri owns IPC, native integration, and preferences. The headless CLI uses the runtime for local JSON queries and bounded sync sessions.
- Typed commands return a `LocallyApplied` receipt after committing the local edit and its outbox operation in one transaction. Typed rejections represent failures to apply the command. The outbox records queued, synced, failed, uncertain, and obsolete work. Operations set values so they can be replayed safely. Undo cancels unpushed work or queues compensation. Thread edits commit all per-message receipts together, with undo still acting on individual receipts.
- Model a logical message with an internal ID, membership in a set of mailboxes, and one or more remote locations. Mailboxes can have fixed roles and opaque provider references. Provider or engine rules establish threads. Label providers can keep other memberships when a message moves, while folder providers replace the current folder. Undo restores the previous membership set. Account and unified views use the same scoped queries and keyset pagination.
- Use SQLite and FTS5 per account, with content-addressed attachment files and SQLite metadata. Search runs locally. The engine sanitizes mail HTML and the desktop isolates its rendering. Provider draft revisions commit text and file references together after the files are durable. Draft conflicts keep both versions. Sends use a pre-generated `Message-ID`, and ambiguous delivery requires reconciliation before any explicit retry.
- Use Gmail REST behind an adapter. Sync cursors are opaque and scoped to an account for Gmail or to a folder for IMAP. The Gmail push design uses an optional open-source relay because Gmail's watch endpoint requires a Pub/Sub topic in the OAuth client's Cloud project and end-user tokens cannot consume it. Official builds default to the relay, which sends change hints and holds no Gmail tokens. Self-hosted builds default to polling.

## Consequences

SQLite supports durable acknowledgment alongside local search. The `sled` evaluation found beta reliability guidance, a planned format change, space amplification, and a default flush delay at odds with durable acknowledgment. The storage gate calls for measurements on the real schema with fake-provider backfill before Gmail dogfooding. The engine uses the approved Tokio and SQLx dependencies. See the [engine design](../engine/README.md), [storage decision gate](../engine/storage.md), and [dependency records](../dependency-records.md).

Open: Full mixed-load storage verification remains opt-in.
