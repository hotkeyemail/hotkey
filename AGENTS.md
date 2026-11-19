# Working in Hotkey

## Before changing code

- Read the [product spec](docs/project-spec.md), [decision record](docs/decisions.md), relevant [milestone](docs/roadmap.md), and any more specific `AGENTS.md` in the affected directories. Use the latest applicable decision when reading older plans. Raise unresolved product tradeoffs and record the resolution.
- Tooling, setup, verification commands and generated files are documented in [development](docs/development.md). Use Bun for JS tooling and Cargo for Rust. Keep lockfiles and generated files with the changes that produce them.
- Rust writing, review and refactoring require the [local Rust skill](.agents/skills/rust-skills/SKILL.md) and its relevant detailed rules. Report missing guidance. Project rules and dependency approvals take precedence over skill recommendations.

## Architecture

- The framework-independent Rust engine owns mail state and rules. Keep provider identifiers and protocol behavior in adapters. Desktop Rust owns IPC, OS integration and preference persistence. Add shared crates only for concrete boundaries.
- Desktop `routes/` owns validated navigation, loaders and screen composition. Use TanStack Router's shared loading, error and not-found defaults in `lib/router`. Retry reloads failed data and resets render errors.
- Desktop `components/` owns presentation. Put reusable logic in named `lib/` folders with colocated tests and helpers. Import the module folder. Organize by responsibility and keep entry points small.
- TanStack Query caches Rust snapshots. React owns UI state and edits awaiting acknowledgment. Show drafts as saved only after `save_draft` succeeds. Rust owns the shortcut schema, and `lib/shortcuts` owns browser key-event policy.
- Keep generated Specta IPC in `lib/tauri/` and update the exporter, drift checker and consumers together when moving it. Regenerate contracts from their owners. Use exhaustive generated failures in `lib/error` plus a safe fallback for unknown transport failures. Keep raw diagnostics out of the UI.
- `packages/ui` owns reusable primitives and theme styles. Keep the Tauri → Vite → Tailwind lifecycle in one pipeline.

## Safety and dependencies

- Persist drafts and queued changes before acknowledging success. Surface recovery states and reconcile uncertain sends before retrying. Keep expensive work off the UI thread, bound queues and concurrency, and give workers cancellation and shutdown paths. Release locks before awaiting.
- Use typed Rust errors for recoverable failures. Reserve `expect` for documented programming invariants and `unwrap` for tests. Forbid unsafe code in core crates. Isolate required FFI behind safe interfaces, document each safety invariant and verify it with Miri where supported or platform integration checks.
- Use the OS credential store in production and synthetic fixtures in ordinary tests. Keep secrets and personal mail out of commits and message content, addresses and tokens out of diagnostics. Disable email scripting, block remote images by default and isolate email rendering from app commands.
- Get explicit approval before adding, upgrading, replacing or installing external dependencies, tools, services or vendored code. Propose the need, exact version/source/scope, license, maintenance and security, setup and runtime costs, transitive risks, alternatives and verification. Keep required infrastructure open source and locally runnable, with the accepted OS and email-provider exceptions. See [approved scopes](docs/dependency-approvals.md).

## Verify and hand off

- Use descriptive names, explicit public TypeScript types and straightforward control flow. Review the diff for readability, unrelated changes and stale documentation.
- For code changes, run the applicable checks in [development](docs/development.md). Use root `bun run verify` for workspace verification and `bun run test` for the Cargo-backed script. Keep Biome strict and use its safe fixes. Add regression coverage for fixes and consequential failure or recovery paths using fake providers. Keep live-provider checks opt-in.
- Report checks run, their outcomes and any skips. Record native keyboard, composing, accessibility, HTML isolation and performance evidence when claiming production acceptance. Documentation-only changes need no builds.

## Commits

- Commit only when requested. Push, publish or release only with authorization.
- Stage and inspect each commit separately. Each commit should make one independently reviewable change. Split unrelated fixes, refactors or cleanup into separate commits, even within one module. Include tests, generated outputs and lockfile changes with the change they verify or support.
- Use Conventional Commits with an imperative, lowercase subject of about 72 characters and no trailing period. Include a body when the reason needs explanation. Omit AI attribution and AI co-author trailers.
