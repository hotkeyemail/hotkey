# Decision record

Agreed during project planning on 2026-11-16.

## Accepted

- Audience: technical people and developers; keyboard speed and navigation inspired by Superhuman.
- Promise: modern technology, extensibility, and subtle AI assistance.
- Offline-first local ownership; direct provider connections and no mandatory application account.
- macOS first; future desktop platforms remain an architectural goal.
- Rust engine independent of UI and provider implementations.
- Provider sequence: Gmail, generic IMAP/SMTP, then Outlook. JMAP remains a future extension.
- Recent mail first with immediate synchronization feedback and background history backfill.
- Durable drafts and pending actions, explicit errors, and cautious uncertain-send recovery.
- Optional local AI suggestions, with explicit acceptance and no core dependency on AI.
- Small permission-based extension API before a marketplace.
- Solo-maintained community project with milestone-based delivery.
- Open-source application and dependencies; no mandatory proprietary infrastructure services. Platform components and email providers are accepted exceptions.
- Copyleft preference; exact application license deferred to dependency review.
- Security defaults and provisional performance targets as recorded in the specification.

## Provisional

- GPUI UI, contingent on M0. Evaluate Tauri if the prototype fails its feasibility checks.
- WebKit-backed email viewing, contingent on integration and isolation validation.
- Performance thresholds are targets, not benchmark results.

## Repository working rules

Agreed after the initial product plan; enforced as agent instructions in `../AGENTS.md`.

- Use `apps/`, `crates/`, `prototypes/`, `fixtures/`, `docs/`, and `scripts/` as needed. Do not scaffold empty production crates.
- Keep the GPUI prototype in an independent Cargo workspace. Establish the production workspace after the framework decision.
- Require the repository-local Rust skill for Rust writing, review, and refactoring; project safety rules also apply to experiments.
- Pin a tested Rust toolchain and commit workspace/application lockfiles. Use Cargo, rustfmt, and Clippy as the authoritative baseline.
- Prefer Turborepo for monorepo orchestration with optional Just shortcuts and documented direct commands. No mandatory hosted caching account.
- Evaluate Blaze for faster development builds; retain Cargo verification with the pinned project toolchain. Blaze adoption is not yet approved for a specific version.
- New external dependencies, tooling installations, and dependency upgrades require a concrete assessment and explicit user approval before adoption. Routine implementation remains autonomous.
- Require relevant verification, protect unrelated work and private data, and report limitations honestly.

The bare scaffold uses Node 24.6.0, Bun 1.2.20, Rust 1.89.0, and Turbo 2.11.11. See `development.md` for the initial dependency assessment, commands, and caching policy. The isolated workspace contains no external Rust dependencies. The user authorized initial structure and tooling installation; future dependencies retain the explicit approval requirement.

Blaze integration remains an evaluation, not installed infrastructure. [Blaze's upstream documentation](https://github.com/indexable-inc/blaze) describes its separate compiler toolchain and recommends Cargo/CI as the final correctness check; compatibility and speed for Hotkey remain unmeasured. Just shortcuts are present but the optional binary is not installed.

## Deferred decisions and their trigger

- UI framework and HTML integration: M0 evidence.
- Persistence, search, provider API/protocol approach, and concurrency implementation: focused design before relevant implementation.
- Gmail authentication and distribution constraints: current official documentation research in M2.
- Exact license: dependency review before public distribution.
- Memory/CPU budgets: prototype baseline.
- Minimum macOS version and supported hardware: prototype requirements, finalized before release.
- Signing, packaging, updates, rollback, and diagnostics policy: before public binary distribution.
- Outlook account types: before the Outlook adapter.
- Extension runtime, sandboxing, and permission enforcement: before public extension support.
- Local model/runtime selection and distribution licenses: before AI implementation.
- Next desktop platform and JMAP implementation: demand and capacity review after the core release.
- Timeline: maintainer capacity and milestone evidence; no date currently promised.

## Research starting points

These links informed the UI shortlist; they do not constitute validation of the prototype or a completed license audit. Recheck current documentation when implementation begins.

- [GPUI](https://gpui.rs/) and [examples](https://gpui.rs/examples/).
- [Tauri source and licensing](https://github.com/tauri-apps/tauri) and [system webview documentation](https://tauri.app/reference/webview-versions/).
- [Apple WebKit for SwiftUI](https://developer.apple.com/documentation/webkit/webkit-for-swiftui), considered during research; SwiftUI is not the selected UI direction because shared-platform UI is preferred.
