# Working in Hotkey

## Before making changes

Read `docs/project-spec.md`, `docs/decisions.md`, and the relevant milestone in `docs/roadmap.md`. Read more specific `AGENTS.md` files when working in their directories. Explicit user instructions take precedence. Do not silently change accepted product principles; surface unresolved product tradeoffs and update the decision record when resolved.

The repository has an initial production Tauri desktop scaffold in `apps/desktop` and a framework-independent Rust engine in `crates/engine`, with a root Cargo workspace. Read `docs/development.md` for installed tooling and commands. Tauri production adoption and the initial dependency scope are approved; remaining M0 acceptance gates are still open. Do not claim scaffold builds validate accessibility, HTML isolation, performance or real provider integration.

## Required Rust skill

Before writing, reviewing, or refactoring Rust, read `.agents/skills/rust-skills/SKILL.md` and the detailed rule files relevant to the change. If the skill is missing, report it rather than claiming compliance.

Treat the skill as coding guidance, not authorization to add dependencies, select a runtime, or copy recommended compiler/profile settings without evaluation. Follow the explicit project rules here when they are more specific.

## Repository structure

- `apps/`: production desktop applications.
- `crates/`: shared Rust libraries, created only when a real boundary warrants one.
- `packages/`: shared frontend packages; `packages/ui` owns reusable primitives and theme styles, not app state or provider behavior.
- `docs/`: specifications, decisions, research evidence, and contributor guidance.
- `.agents/skills/`: repository-local skills.

Create directories when needed, not placeholder crates for speculative architecture. Keep production Rust crates in the root Cargo workspace. Organize code by responsibility/feature, keep entry points small, and avoid generic dumping grounds such as an unbounded `utils` crate. The engine must not depend on the UI framework or provider-specific identifiers and behavior.

## Critical architecture guidance — read before organizing code

The user explicitly requires responsibility-based separation and Rust-owned
application behavior. Treat these as primary review criteria, not optional style:

- Desktop `routes/` owns TanStack route declarations, validated navigation state,
  loaders and screen composition. Use framework loading/error/navigation features
  instead of recreating them with effects and synchronized contexts.
  Shared error/loading/not-found defaults are configured in `lib/router/index.ts` and
  rendered by `components/error`, `components/loading` and `components/not-found`.
  Inherit these defaults unless a route needs specialized recovery. Retry reloads
  failed data and resets render errors; never render raw error text or stacks.
- Desktop `components/` owns presentation, including performance metrics,
  developer tools, dialogs and shortcut editing. Focused reusable logic belongs in
  `lib/` (for example `lib/shortcuts`). Do not introduce or perpetuate a desktop
  `features/` catch-all when restructuring code.
- Keep every desktop `lib` module inside a named folder. Colocate its
  implementation, tests and internal helpers: for example `lib/error/index.ts`
  with `lib/error/index.test.ts`, and `lib/router/index.ts` with its route tests.
  Import the module folder (`lib/error`, `lib/router`) from callers. Do not leave
  loose module/test files at the `lib/` root or create forwarding files there.
- Keep the generated Specta IPC contract under `lib/tauri/`; move it through its
  Rust exporter, drift checker and consumers together. Never hand-edit generated
  code or duplicate transport types in TypeScript.
- Rust owns application data and business rules. Keep mail behavior in the
  framework-independent engine and OS/transport/preference persistence in desktop
  Rust. React may hold UI state, query snapshots and unacknowledged editing buffers;
  do not make a global frontend context an authoritative mail store.
- Centralize shared error presentation in `lib/error` using exhaustive generated
  error types and a separate safe fallback for unknown transport failures. Do not
  parse error strings or expose arbitrary backend diagnostics.
- Prefer deep modules with small interfaces and clear locality. Avoid generic
  forwarding layers, global prototype patches and speculative abstractions.
- The reference `/Users/pauchiner/Developer/hotkey` is useful for organization and
  IPC comparison, not blanket permission to copy its code, dependencies or flaws.

The user approved the implemented [organization plan](docs/code-organization-plan.md).
Keep this ownership model in future changes. Stars are engine organizing changes
and drafts are durable engine state; React editing buffers (the composer's text)
remain unacknowledged until `save_draft` succeeds, and only then may the interface
say saved. Rust owns the typed shortcut settings schema; browser key-event policy
remains in `lib/shortcuts`.

Development uses Tauri → Vite with the official Tailwind Vite plugin. Do not add
custom process supervisors or parallel CSS watchers. Root `bun run verify` includes
frontend tests explicitly; `bun run test` retains its Cargo-backed meaning.

## Code readability

- Optimize for human readability and long-term maintainability, not token efficiency or minimum line count.
- Write code that a developer unfamiliar with the implementation can understand quickly.
- Prefer descriptive names for variables, functions, parameters and types.
- Prefer straightforward control flow over clever abstractions.
- Avoid nested ternaries, dense one-liners and unnecessarily chained transformations.
- Extract intermediate variables when they clarify intent, not merely to increase line count.
- Prefer early returns to deeply nested conditionals.
- Keep functions focused on a single responsibility. Split complex logic into well-named helpers when it improves clarity.
- Use explicit TypeScript types at public API boundaries and where inference obscures intent. Avoid `any` and unnecessary type assertions.
- Avoid unnecessary generics, complex conditional types and premature abstractions.
- Prefer named functions for substantial logic; use arrow functions where they are idiomatic, such as short callbacks.
- Add comments to explain non-obvious decisions, invariants and trade-offs, not to narrate obvious code.
- Follow existing project conventions unless they conflict with readability or correctness.
- Never minify or compact source code to save tokens.
- Before completing a task, review changed code for readability and simplify unnecessarily complex expressions without changing behavior.
- Run the project's formatter, linter, type checker and relevant tests when available.

Readability is a primary quality requirement, alongside correctness, performance and security.

## Tooling policy

- Always use Bun for JavaScript/TypeScript dependency management, workspace operations, and package scripts. Use `bun install`, `bun add`, `bun remove`, `bun run <script>`, and `bunx` as appropriate. Do not use npm, pnpm, or Yarn, or introduce their lockfiles. Commit `bun.lock` and respect the Bun version pinned in root `package.json`. Use `bun run test` for the Cargo-backed package script; `bun test` invokes a different test runner. Cargo remains authoritative for Rust.
- Cargo is authoritative for Rust builds, dependency resolution, and tests. Pin a tested Rust toolchain; use rustfmt and Clippy. Commit workspace/application lockfiles. Explain any nightly requirement with concrete dependency evidence.
- Turborepo is the preferred monorepo task orchestration layer. It must wrap documented underlying commands, not replace Cargo's dependency graph. Keep remote caching optional; no hosted account is required.
- Do not add Node-based application tooling merely because Turbo orchestrates tasks. Select and pin package manager/Node/Turbo versions before configuring that layer.
- Tool installation and dependency changes require the approval process below. Existing bootstrap versions and their assessment are documented in `docs/development.md`.

## Biome formatting and linting

- Use the exact root-pinned Biome version through Bun for JavaScript, TypeScript, JSX, TSX, JSON/JSONC and CSS. The shared configuration is `biome.json` (Biome’s supported configuration filename).
- Run `bun run fmt` to format and `bun run lint:fix` for safe lint/import fixes. Review fixes; do not apply unsafe fixes indiscriminately.
- Before completion, run `bun run fmt:check` and `bun run lint`; `bun run verify` includes both alongside existing checks. Warnings fail lint. Biome does not replace TypeScript checks, rustfmt or Clippy.
- Preserve strict rules. Fix violations rather than disabling rules, widening exclusions or adding blanket suppressions. Any narrow exception must explain the invariant beside the code.
- Generated outputs and build artifacts are excluded deliberately; regenerate outputs through their owning tools.

## External dependency approval

Agents are autonomous within the agreed scope and existing approved stack. Before adding, replacing, upgrading, or installing an external dependency, prepare a concrete proposal and obtain explicit user approval. This includes Rust crates, JavaScript packages, development/build tools, services, model artifacts, and vendored code. Do not edit manifests/lockfiles, run installers, or introduce a service to adopt a proposed dependency while approval is pending.

Each proposal must state:

1. The problem and why existing code/tools cannot reasonably solve it.
2. The proposed package/tool and version or revision, scope, and source.
3. Open-source license compatibility, maintenance status, and relevant security implications.
4. Runtime, build-time, platform, and setup costs; any accounts, network services, or transitive risks.
5. Alternatives, recommendation, and how adoption will be verified.

Research and read-only inspection may proceed without approval. A named candidate or roadmap preference is permission to evaluate, not blanket permission for arbitrary packages or versions. Do not re-request approval already given for a concrete dependency and scope. Report automatically resolved transitive changes with the approved adoption; unexpected service/license requirements or material scope changes need a revised proposal.

No mandatory proprietary infrastructure services. Required additional services must be open source and runnable locally. OS SDKs/system components and the user's email provider are accepted exceptions. Ordinary automated tests must not require provider accounts; they use fake providers. Running the app for development may require a provider test account (see `docs/decisions.md`).

## Rust safety and reliability

- Use typed errors and `Result` for recoverable failures. No production `unwrap()`; `expect()` requires a documented invariant indicating a programming bug. Tests may assert/unwrap setup and expected results.
- Ordinary core crates must forbid unsafe code. Isolate necessary platform/FFI unsafety behind small safe interfaces. Every unsafe block needs a precise `SAFETY` justification; unsafe functions need documented caller obligations. Verify ownership, lifetimes, threading, and callback behavior at the boundary. Use Miri for supported unsafe components; explain platform/FFI exclusions and provide appropriate integration checks.
- Keep blocking I/O, indexing, and expensive computation off the UI thread. Bound background concurrency, queues, and resource consumption. Do not hold locks across await points. Give background tasks explicit cancellation/shutdown behavior.
- Persist drafts and pending actions durably before acknowledging local success. Do not blindly retry uncertain sends or silently discard errors.
- Keep provider differences behind capability-aware adapters. Do not build speculative abstractions before concrete needs demonstrate them.
- Prefer clear ownership and simple code. Profile before adding performance complexity. No unsafe shortcuts to meet a benchmark.

## Privacy and untrusted content

Never commit secrets, credentials, personal email fixtures, or mailbox exports. Never log message bodies, subjects, recipient addresses, credentials, or tokens; review automatic tracing/debug serialization for accidental leakage. Use synthetic fixtures and sanitized diagnostics.

Store credentials in the OS credential store. Email content is untrusted: disable scripting, block remote images by default, and isolate rendering from application commands. Core email workflows must remain usable with AI disabled and without an application backend.

## Verification and completion

For Rust changes, run formatting checks, Clippy with warnings treated as errors for project code, and relevant tests using the affected workspace's pinned toolchain. Once manifests exist, the baseline commands from each workspace root are:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Add explicit supported feature/platform configurations where needed; do not blindly enable incompatible feature combinations. Keep lint configuration centralized within each workspace. Do not suppress or weaken checks to make a change pass; narrowly justified exceptions must be documented beside the code.

Test behavior and failure modes, not implementation details. Cover regression cases for bug fixes and meaningful parsing, persistence, synchronization, and recovery behavior. Ordinary tests must be deterministic and not depend on live providers. Keep live-provider checks separate and opt-in. Documentation-only changes do not require Rust builds.

Production acceptance requires manual keyboard, HTML isolation, composing and accessibility checks, with measurements and limitations recorded. A successful build alone does not validate these requirements.

Report exactly which checks ran and their outcomes. State unavailable or skipped checks and the reason; never imply they passed. Update affected documentation and decisions.

## Commit conventions

Commit only when the user asks, and never push without authorization. Follow [Conventional Commits](https://www.conventionalcommits.org/): `type(scope): subject`.

- Types: `feat`, `fix`, `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `style`, `revert`. Use `!` after the type or scope (or a `BREAKING CHANGE:` footer) for incompatible changes.
- The scope is optional and names the module touched, such as `engine`, `desktop`, `onboarding`, `ui` or `window-chrome`.
- Write the subject in the imperative mood, lower case, without a trailing period, and keep it to about 72 characters.
- Keep commits small and modular: one logical change per commit, grouped by module or responsibility. Do not mix unrelated changes, and keep generated files (bindings, lockfiles, route trees) with the change that produced them.
- Add a body when the reason is not obvious from the subject; explain why, not what.
- Run the relevant checks before committing, and say in the message or handoff which ones did not run.

## Scope and handoff

Preserve unrelated and user-authored work. Make focused changes. Routine reversible implementation within the approved scope needs no repeated permission. Ask when a dependency approval or unresolved product decision is actually required; continue independent authorized work while waiting.

Do not publish, push, or create releases without user authorization. Do not change the product scope or accepted architecture silently. Finish with behavior changed, verification performed, and material limitations or remaining decisions.
