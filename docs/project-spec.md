# Hotkey project specification

Status: agreed product direction, 2026-11-16. Technical choices marked provisional require evidence before adoption.

## Product

**The email client for what's next.**

A fast, reliable, keyboard-driven email client for technical people and developers. Superhuman is a reference for keyboard operation and fast navigation. The forward-looking promise means extensibility, modern email technology, and subtle local AI assistance.

Initially a solo-maintained community project. Start on macOS and preserve a path to other desktop platforms. Delivery is milestone-based; dates depend on maintainer capacity and feasibility findings.

## Principles

- Offline first: downloaded headers and bodies, local search, drafts, and queued actions remain usable without connectivity.
- Local ownership: connect directly to email providers; no mandatory Hotkey account or hosted backend.
- Open development: application code and bundled dependencies must be open source. Any additional required service must be open source and runnable locally. Platform SDKs, OS components, and the user's chosen email provider are accepted exceptions.
- Responsive interaction: synchronization, indexing, and inference must not block navigation or typing.
- Reliability: persist drafts and pending operations across restarts, expose failures, and recover rather than silently lose work.
- Optional AI: all core email workflows work with models disabled.

## First daily-usable release

Multiple Gmail accounts; inbox and mailbox navigation; conversation threads; local search; compose, reply, and forward; downloaded and on-demand attachments; persistent drafts; archive; read/unread; move; trash; and undo where the action permits reversal.

Keyboard operation must cover the complete core workflow with discoverable commands and visible focus. Final bindings and interaction design remain implementation work.

Deferred: calendars, shared inboxes, send-later, public extensions, plugin marketplace, and AI. Generic IMAP/SMTP ships in the first release ([decision](decisions.md#imapsmtp-ships-in-the-first-release--2026-11-24)); Outlook follows. JMAP is a planned future adapter, not a first-release commitment.

## Offline and synchronization behavior

- Persist synchronized headers and bodies locally. Download attachments on demand, with an explicit keep-offline option.
- Open downloaded attachments and run installed local models offline. Fetching missing content, sending, receiving, and optional cloud services require connectivity.
- Persist queued actions before acknowledging them as saved locally. Distinguish queued, synchronized, and failed states.
- On first connection, immediately explain progress and make recent mail usable before backfilling older history. Never require a complete mailbox download before interaction.
- Clearly indicate incomplete local search coverage during backfill.
- Retain downloaded headers and bodies until explicit removal. Unpinned attachment
  downloads may be evicted; keep-offline and draft attachments must be protected.
- Preserve original downloaded message representations for reparsing and export.
  Copy local draft attachments into application-controlled storage before
  acknowledging safe attachment; include irreplaceable local work in backup/restore.
- Start with word-based search and sender, recipient, date, mailbox and attachment
  filters, with addresses and code-like identifiers as acceptance cases. Fuzzy,
  semantic and attachment-content search are deferred.
- Prioritize responsive navigation, search and drafting over history throughput;
  backfill and indexing may slow or pause. Storage failures must be visible and
  must not trigger silent deletion or acknowledgment of an unsuccessful save.
- Reconcile against provider state after interruptions and changes made in other clients. Define conflict behavior for each operation before implementation.
- Do not blindly retry a send when its outcome is uncertain. Preserve the message and provide a recoverable state.
- Undo is operation-specific; do not imply that a delivered message can be recalled.

## Architecture boundaries

These are responsibilities, not a fixed crate layout or finalized API.

1. Rust engine: accounts, messages, threads, mailbox operations, and capability-aware application commands. No dependency on the UI framework.
2. Persistence and search: durable local state, attachment cache, index, migrations, and pending operations. Per-account SQLite databases and FTS5 are in use. See the [storage gate results](engine/storage.md#storage-gate-results--2026-11-18) for measured limits. Attachment storage remains planned.
3. Synchronization: incremental fetching, progressive backfill, retry policy, reconciliation, and observable progress.
4. Provider adapters: provider-specific authentication, identifiers, mailbox semantics, and capabilities. Order: Gmail, generic IMAP/SMTP, Outlook. Do not force every provider into identical semantics.
5. Desktop interface: keyboard workflow, rendering, composing, accessibility, and platform integration. Tauri is selected for production under the [approved scaffold scope](archive/dependency-records.md#production-scaffold-proposal). Production interaction, isolation, accessibility and performance acceptance remain open.

Use the second adapter to validate the shared engine rather than designing speculative abstractions for every protocol up front.

The engine is command-driven: keyboard shortcuts, menus and other UI controls
invoke the same typed application commands, applied locally and queued durably for
the provider. Synchronization uses opaque per-scope cursors; change notifications
are hints with fallback to polling, including an optional open-source Gmail relay.
See the [email engine design](engine/README.md).

## Privacy and security defaults

- Store credentials in the OS credential store.
- Disable scripting in email content; isolate message rendering from application commands.
- Load remote images and styles by default, with separate persisted controls in
  Privacy & Security to disable either. Explain that remote content can make
  tracking requests. The desktop enforces these controls in the isolated frame.
  Synthetic native checks cover resource loading; full application acceptance remains open.
  See the [2026-11-19 decision](decisions.md#next-desktop-features-and-remote-content-defaults--2026-11-19).
- Make telemetry opt-in. No third-party analytics service is required to run the app.
- Require extensions to declare access to message content, networking, and execution; enforcement design precedes public extensions.
- Initially rely on OS disk protection for local mail. Application-level database encryption is deferred and must not be implied by product claims.

## Performance targets

Provisional targets on the maintainer's development Mac with 100,000 locally indexed messages:

- Usable cached inbox within two seconds of launch.
- Visible feedback to keyboard actions within 50 ms.
- Initial local search results within 200 ms.

Measure while synchronization runs. Record hardware, OS, build mode, dataset, cold/warm conditions, and latency distributions. These are engineering targets, not published guarantees. Memory and idle CPU budgets will be set from production measurements.

## Future extensions and AI

Start with permission-based commands and selected-message actions. Defer a marketplace and unrestricted plugin access. Local AI should assist writing and suggest organization; users explicitly accept suggestions. Automatic mailbox changes are outside the first AI milestone. Read-only, on-device suggestions from message content may ship earlier, under the [2026-11-24 decision](decisions.md#context-aware-palette-reminders-and-on-device-suggestions--2026-11-24). Model installation is optional, and model licenses must satisfy the dependency policy. Cloud inference is not required and needs a separate explicit opt-in policy if introduced.

## Open-source policy

Prefer a copyleft application license so distributed modifications remain open. Exact license selection is deferred until dependency compatibility review. Document a clean-machine setup without mandatory accounts for unrelated infrastructure. Live provider testing and running the app for development require a test email account (Gmail until a local IMAP server is supported); ordinary automated tests must not. See the [decision](decisions.md#accounts-drive-the-engine-providers-first--2026-11-18).
