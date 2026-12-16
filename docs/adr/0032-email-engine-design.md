# Email engine design

Date: 2026-11-18

The user confirmed the [email engine design](../engine/README.md) after a
structured review. Decisions:

- **Boundary:** the engine owns per-account mail storage, synchronization, the
  outbox, scheduling and commands. Tokio and SQLx move from desktop-only to the
  engine (scope change of approved dependencies). Provider adapters are separate
  crates created when implemented. Desktop Rust keeps Tauri, IPC, Keychain,
  `app.sqlite` and preferences. This supersedes the earlier rule that the engine
  carries no runtime and that mail persistence lives in desktop Rust.
- **Local-first:** commands apply locally and record a durable outbox operation in
  one transaction; operations are queued, synced, failed, uncertain or obsolete.
- **Model:** logical messages belong to a set of mailboxes with fixed roles, have
  one or more remote locations, internal IDs and provider or engine threading.
- **Commands adopted:** the command-driven candidate is adopted with
  `LocallyApplied` receipts and typed rejections; undo cancels unpushed work or
  queues a compensating operation; undo-send defaults to 10 s.
- **Gmail uses the REST API.** The adapter contract uses opaque cursors per sync
  scope (account for Gmail, folder for IMAP), with IMAP shaping it from the start.
- **Notifications:** hints only, adaptive channel selection with fallback to
  polling and a constant safety poll. Gmail push uses an open-source relay
  (`apps/relay`), because `users.watch` needs a topic in the OAuth client's own
  Cloud project and end-user tokens cannot consume Pub/Sub. Official builds
  enable `relay.hotkey.email` by default as a free optional service; self-hosted
  builds disable the relay and poll. The relay never holds Gmail tokens.
- **Drafts sync to the provider**; conflicts keep both versions. All sends use the
  engine path with a pre-generated `Message-ID` and are never resent automatically
  after an ambiguous outcome.
- **Storage:** SQLite + FTS5 per account remains the store. Attachments use
  content-addressed files with SQLite metadata. `sled` was evaluated and rejected:
  stable 0.34.7 with only alpha 1.0 releases (last published 2024-10-11), a README
  stating "if reliability is your primary constraint, use SQLite. sled is beta",
  a planned on-disk format change, space amplification and 500 ms default
  flushing, which conflicts with durable acknowledgment.
- **Storage gate:** carried out as automated tests on the real schema with
  fake-provider backfill; it must pass before Gmail dogfooding.
- **Views:** unified and per-account layouts share the same queries (account scope
  × role or mailbox); unified is the default for multiple accounts. Keyset
  pagination replaces offset pagination.
- **Content:** the engine sanitizes HTML; the desktop isolates rendering.
- **Search** stays local; provider search is deferred.

New crates listed in the design are candidates only and require separate
proposals. No code, manifest or dependency changed with this decision.
