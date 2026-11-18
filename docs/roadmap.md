# Milestones and backlog

Milestones are ordered by dependency, without delivery dates. Unchecked work is planned, not implemented. Product scope is defined in [the specification](project-spec.md).

## M0 — Production interface acceptance

Tauri is selected for production under the approved
[scaffold scope](dependency-approvals.md#production-scaffold-proposal). Acceptance remains incomplete.

- [x] Establish the production Rust workspace, desktop app and shared UI package.
- [x] Configure pinned tooling and local task orchestration.
- [ ] Exercise large-inbox navigation and search during background activity.
- [ ] Validate isolated HTML viewing, remote-content controls and native interaction.
- [ ] Exercise composing: IME, undo, clipboard, focus and attachments.
- [ ] Verify VoiceOver and complete keyboard operation.
- [ ] Measure startup, interaction latency, memory and idle CPU on recorded hardware.
- [ ] Verify clean-machine setup, dependency licenses and minimum window size.

Exit: demonstrated production interaction, isolation and accessibility with
measured limitations. A successful build alone does not establish acceptance.

## M1 — Build the local email experience

- [ ] Define shared message/account concepts and provider capability handling.
- [ ] Evaluate the [command-driven engine candidate](decisions.md#command-driven-engine-candidate)
  using archive, move and save-draft workflows shared by keyboard/menu/UI entry
  points; resolve typed results, durable completion, capability checks and undo
  before adopting an interface.
  First slice: engine `execute` for move (inbox/archive/trash) and read state,
  with typed outcomes, capability checks, undo and an atomic per-account
  `Mailbox::record` seam. Desktop persists message state and pending changes in a
  per-account SQLite database (see the
  [decision](decisions.md#durable-message-state-ahead-of-the-storage-gate--2026-11-18)).
  The desktop exposes it over IPC: archive, trash, read state and undo work from
  shortcuts, the command menu and the reader toolbar. Save draft and sync status
  remain open.
- [ ] Choose persistence and search tools through a focused design decision.
- [ ] Validate the [SQLite/FTS5 storage direction](storage-design.md): compare mixed
  foreground/backfill latency, durable-save queueing, checkpoint/FTS maintenance,
  file recovery and backup/restore before adopting production storage dependencies.
  A first synthetic single-account probe exists (see storage-design.md); the gate remains open.
- [ ] Create synthetic or consented message fixtures, including malformed MIME and large threads.
- [ ] Implement navigation, reading, threading, and local search without a live account.
- [ ] Implement composing, attachments, and crash-recoverable drafts.
- [ ] Define durable pending operations and undo semantics.
- [ ] Establish storage migration and index-rebuild behavior.

Exit: core workflows work offline from fixtures and drafts survive forced restart.

## M2 — Make Gmail usable daily

- [ ] Research current Gmail integration, OAuth setup, scopes, distribution requirements, and credential lifecycle before choosing the adapter implementation.
- [ ] Support multiple Gmail accounts and OS credential storage. Done so far: the
  account lifecycle, SQLite metadata, recovery and status observation, tested
  against fake credential-store and provider adapters (see the decision record).
  The macOS Keychain store and the Google OAuth adapter (identity scopes) are
  implemented and tested against fakes. Remaining: frontend subscription/UI, the
  opt-in live run against a development Google account, Gmail scopes with
  synchronization, and Windows/Linux credential-store verification.
- [ ] Show immediate authentication and synchronization feedback.
- [ ] Fetch recent mail first and backfill history without blocking interaction.
- [ ] Implement sending, attachment fetching, and the agreed mailbox actions.
- [ ] Expose pending, synchronized, failed, and uncertain-send states.
- [ ] Dogfood the complete read/compose/send/organize workflow.

Exit: the maintainer can use Gmail daily with the full agreed core scope. Record remaining limitations before inviting testers.

## M3 — Prove reliability and prepare the first release

- [ ] Test crashes and network loss during synchronization, draft saves, and operations.
- [ ] Verify uncertain-send recovery without blind duplicate sends.
- [ ] Test revoked/expired credentials, conflicting remote changes, and recovery after long offline periods.
- [ ] Verify migrations, interrupted migrations, and index reconstruction without losing user-authored state.
- [ ] Implement and validate blocked-by-default external content: per-message load/block controls, clear state, sender-trust policy, redirect/network tests and tracking/privacy coverage.
- [ ] Validate rendering isolation, remote-resource blocking, and credential handling.
- [ ] Measure performance against 100,000 locally indexed messages during sync.
- [ ] Complete keyboard and accessibility checks.
- [ ] Resolve license compatibility and add the application license before public source distribution.
- [ ] Document clean-machine setup, local fixture development, known limitations, and contribution workflow.
- [ ] Determine minimum macOS version, supported hardware, packaging, signing, update, and rollback approach before public binary distribution.

Exit: first Gmail-focused release with documented recovery behavior and measured performance. Gate public distribution on the actual provider authentication requirements discovered in M2.

## M4 — Prove provider independence

- [ ] Add generic IMAP/SMTP accounts, including authentication and provider capability differences.
- [ ] Verify that shared engine behavior remains independent of Gmail identifiers and labels.
- [ ] Decide Outlook.com versus Microsoft 365 scope before implementing Outlook.
- [ ] Add Outlook and repeat offline, reconciliation, sending, and authentication tests.
- [ ] Reassess JMAP priority against user demand and maintenance capacity.

Exit: multiple provider implementations pass shared behavior checks plus their provider-specific cases.

## M5 — Add extensions and subtle local AI

- [ ] Specify a small versioned extension API and enforceable permissions.
- [ ] Support commands and selected-message actions before broader mailbox access.
- [ ] Choose local inference tooling and model artifacts consistent with open-source policy.
- [ ] Add optional writing assistance and organization suggestions with explicit acceptance.
- [ ] Measure resource impact and verify all core workflows with AI disabled.

Exit: optional capabilities do not compromise core responsiveness, privacy, or reliability.

## Later platform expansion

Choose the next OS from actual contributor/user demand. A shared Rust engine does not by itself prove portable HTML rendering, credential storage, accessibility, or packaging. Validate those integrations before committing release dates.

## Production scaffold progress

The user selected Tauri for production. M0 acceptance remains incomplete. The initial root Cargo workspace and
read-only, dependency-free engine are implemented: account-scoped selection,
bounded synthetic pages, a plain-text message model and typed failures. Three
integration tests cover heterogeneous source routing, capability/failure behavior,
duplicate registration and query bounds. Desktop UI and generated IPC integration
are implemented with the approved Vite stack. No real provider,
persistence or production synchronization implementation is complete.

The desktop UI has been refined with native-checked inbox/reader navigation,
settings mockups, theme/density preferences, a command menu and a clearly labeled
session-only composer preview. See [UI evidence](ui-evidence/README.md). These
presentation previews do not complete the M1 persistence/composing exit criteria
or the remaining M0 accessibility, IME, minimum-size and performance checks.

Reusable UI primitives/theme now live in private `packages/ui`, consumed by the
desktop through workspace exports. This structural refactor adds no product
capability or dependency version; see [verification](development.md#ui-and-native-verification).

## Shortcut system implementation

The agreed [modular shortcut design](shortcut-system.md) is implemented in the
desktop: three presets, shared catalog/help/menu hints, context resolution,
sequence handling, customization and durable local configuration. Complete the
remaining manual VoiceOver, real IME and international-layout acceptance checks
before claiming keyboard/accessibility release readiness.

## First-run onboarding mockup

A presentation mockup of the welcome, account, theme and shortcut-layout flow is in
the desktop under `/onboarding` (see the [decision](decisions.md#first-run-onboarding-mockup--2026-11-17)).
Sign-in is simulated, completion is not durable, and no accessibility, VoiceOver or
performance measurement has been done for it; it does not advance M2.
