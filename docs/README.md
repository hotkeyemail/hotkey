# Documentation

Start with the specification and the roadmap. Decisions are recorded once in the
decision record, and the roadmap is the status index: when an older plan disagrees
with it, the roadmap and the latest decision win.

## Product and delivery

- [Project specification](project-spec.md) — product scope, principles, architecture
  boundaries, privacy defaults and performance targets.
- [Milestones and backlog](roadmap.md) — the status index, from M0 acceptance to the
  deferred work.
- [Decision record](decisions.md) — every accepted and provisional decision, with
  its rationale and date.
- [Development](development.md) — toolchain, commands, verification, generated files
  and the native checks performed.
- [Releasing](releasing.md) — version bumps, changelog, preview and publication.

## Architecture and design

- [Email engine design](email-engine-design.md) — the framework-independent engine:
  domain model, commands, synchronization, sending, drafts, storage and signals.
- [Provider adapter contract](provider-adapter-contract.md) — the behavioral
  obligations every provider adapter implements, and its automated evidence.
- [Storage design](storage-design.md) — the local SQLite direction, the measurement
  gate and its results.
- [Account foundation](account-foundation.md) — account lifecycle, authentication,
  status and the approved storage and credential dependencies.
- [Shortcut system](shortcut-system.md) — shortcut resolution, editing, presets and
  the desktop settings contract.
- [Glyphs design](glyphs-design.md) — the sender icon server: eligibility, BIMI,
  caching, privacy and operations.
- [Gmail relay](gmail-relay.md) — the optional push-hint relay, its cost and
  operation research, and the decisions still open.
- [IMAP/SMTP adapter plan](imap-adapter-plan.md) — the second provider's shape,
  rules and delivery order.
- [Updater service](update-server-design.md) — the release catalog and updater
  contract.

## Dependencies and security

- [Dependency approvals](dependency-approvals.md) — the exact approved versions,
  scope, provenance, alternatives and adoption evidence for every dependency.
- [Agent working rules](../AGENTS.md) — the dependency approval process and the
  repository's safety rules.

## Evidence and history

- [Native UI evidence](ui-evidence/README.md) — the retained baseline and the open
  native checks.
- [Archive](archive/) — superseded plans, phase evidence and research kept for
  provenance. These are historical records, not current instructions:
  - [Code organization plan](archive/code-organization-plan.md)
  - [Engine completion plan](archive/engine-completion-plan.md)
  - [Engine Phase 1 evidence](archive/engine-phase1-evidence.md)
  - [Engine Phase 2 evidence](archive/engine-phase2-evidence.md)
  - [Engine remaining plan](archive/engine-remaining-plan.md)
  - [Reader render smoothness research](archive/reader-render-smoothness-research.md)
