# Milestones and backlog

Milestones are ordered by dependency, without delivery dates. Unchecked work is planned, not implemented. Product scope is defined in [the specification](project-spec.md).

## M0 — Resolve the interface risk

- [x] Record repository layout, mandatory Rust skill, safety rules, verification requirements, and dependency approval policy in root `AGENTS.md`.
- [x] Configure the bare isolated Rust workspace and pinned minimal tooling under the user's initial setup authorization; record the dependency assessment.
- [x] Define Turbo orchestration boundaries and optional Just shortcuts around direct Cargo commands.
- [ ] Evaluate Blaze compatibility and incremental build performance when the GPUI prototype exists.
- [ ] Build a throwaway GPUI prototype, separate from production architecture.
- [ ] Exercise a virtualized large inbox, continuous keyboard navigation, and search during background activity.
- [ ] Integrate isolated WebKit-backed message viewing; test representative HTML messages, selection/copy, inline attachments, blocked remote content, and navigation behavior.
- [ ] Exercise composing: IME, undo, clipboard, focus, and attachments.
- [ ] Verify VoiceOver and full keyboard operation.
- [ ] Measure startup, interaction latency, memory, and idle CPU on recorded hardware.
- [ ] Review dependency licenses, embedding feasibility, and clean-machine setup.
- [ ] Record a GPUI go/no-go decision. If unsuitable, evaluate Tauri against the same fixtures before choosing.

Exit: demonstrated feasibility and an explicit framework decision with measured limitations. Rust preference alone is not a pass criterion.

## M1 — Build the local email experience

- [ ] Define shared message/account concepts and provider capability handling.
- [ ] Choose persistence and search tools through a focused design decision.
- [ ] Create synthetic or consented message fixtures, including malformed MIME and large threads.
- [ ] Implement navigation, reading, threading, and local search without a live account.
- [ ] Implement composing, attachments, and crash-recoverable drafts.
- [ ] Define durable pending operations and undo semantics.
- [ ] Establish storage migration and index-rebuild behavior.

Exit: core workflows work offline from fixtures and drafts survive forced restart.

## M2 — Make Gmail usable daily

- [ ] Research current Gmail integration, OAuth setup, scopes, distribution requirements, and credential lifecycle before choosing the adapter implementation.
- [ ] Support multiple Gmail accounts and OS credential storage.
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
