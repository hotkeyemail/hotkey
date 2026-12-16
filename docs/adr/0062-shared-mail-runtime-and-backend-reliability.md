# Shared mail runtime and backend reliability

Date: 2026-11-20

The desktop and headless clients open `hotkey-mail::MailRuntime`. It owns account
metadata, credential adapters, Google authorization and the engine's startup and
shutdown. The engine retains mail commands, storage and provider synchronization.
Tauri owns its IPC contract, native integration and preferences. Existing database
paths, the account migration and the desktop credential namespace are preserved.
Only one runtime owns a profile at a time because it owns the writers, download
workers and attachment maintenance. Rust embedding uses the typed interface and
subscriptions; the CLI exercises the same runtime with local JSON queries and
bounded sync sessions. Dependency versions are unchanged.

Thread edits commit every per-message receipt in one local transaction. Undo
continues to act on individual receipts. Provider draft revisions commit text and
all file references together after the files are durable. A failed import keeps
the previous draft available and is retried on a later sync pass. Draft attachments
enforce limits against the bytes and rows committed and return the specific
attachment ID. Loading draft files for sending verifies their content hash.

Removal now deletes local account state and credentials under the same lifecycle
serialization before waiting for the remote revocation. A completed revocation can
clear only its own account generation. Workers receive shutdown together, and the
Gmail budget records throttling even if the async caller stopped waiting for HTTP.

The conversation count query starts with indexed mailbox membership and checks
the outbox baseline for edited messages. Identical provider counts no longer
invalidate subscribers; complete-history unread views skip provider projections.

On macOS 27.0.1 (arm64), an in-memory SQLite 3.54.0 comparison used 100,000
synthetic messages, two messages per thread, and one outbox baseline per 37
messages. The old and new queries agreed on the counts. Over 30 warm runs, the
median for the 1,000-message mailbox went from 25.29 ms to 0.83 ms for all
conversations and from 14.63 ms to 0.75 ms for unread. For the 50,000-message
mailbox the medians went from 42.40 ms to 30.03 ms and from 22.94 ms to 17.47 ms.
The timings measure the SQL statements in isolation.

Verification passed with `bun run verify` (591 Rust tests, 269 frontend tests,
warnings-as-errors Clippy, TypeScript and generated binding drift), the SQLx
metadata check, and the standalone Cargo CLI. The headless tests exercise
exclusive profile ownership, persisted drafts, event subscriptions and cached
mail through the binary on a synthetic profile. Live Gmail, real Keychain,
native UI acceptance and the full mixed-load storage benchmark remain opt-in.
