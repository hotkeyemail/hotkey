# Working in Hotkey

## Before making changes

Read `docs/project-spec.md`, `docs/decisions.md`, and the relevant milestone in `docs/roadmap.md`. Read more specific `AGENTS.md` files when working in their directories. Explicit user instructions take precedence. Do not silently change accepted product principles; surface unresolved product tradeoffs and update the decision record when resolved.

The repository has bare monorepo tooling and an isolated, dependency-free Rust entry point. Read `docs/development.md` for installed tooling and commands. The next implementation milestone is GPUI integration and feasibility evaluation, not the production application. Do not claim the scaffold validates GPUI.

## Required Rust skill

Before writing, reviewing, or refactoring Rust, read `.agents/skills/rust-skills/SKILL.md` and the detailed rule files relevant to the change. Apply this to prototypes as well as production code. If the skill is missing, report it rather than claiming compliance.

Treat the skill as coding guidance, not authorization to add dependencies, select a runtime, or copy recommended compiler/profile settings without evaluation. Follow the explicit project rules here when they are more specific.

## Repository structure

- `apps/`: production desktop applications.
- `crates/`: shared Rust libraries, created only when a real boundary warrants one.
- `prototypes/`: disposable experiments. The GPUI spike lives in `prototypes/gpui/` with its own Cargo workspace and lockfile.
- `fixtures/`: synthetic email samples and test datasets. Never commit real mailbox exports or personal message data.
- `docs/`: specifications, decisions, research evidence, and contributor guidance.
- `scripts/`: small development and verification scripts.
- `.agents/skills/`: repository-local skills.

Create directories when needed, not placeholder crates for speculative architecture. Establish the production Cargo workspace after the framework decision. Organize code by responsibility/feature, keep entry points small, and avoid generic dumping grounds such as an unbounded `utils` crate. The engine must not depend on the UI framework or provider-specific identifiers and behavior.

## Tooling policy

- Always use Bun for JavaScript/TypeScript dependency management, workspace operations, and package scripts. Use `bun install`, `bun add`, `bun remove`, `bun run <script>`, and `bunx` as appropriate. Do not use npm, pnpm, or Yarn, or introduce their lockfiles. Commit `bun.lock` and respect the Bun version pinned in root `package.json`. Use `bun run test` for the Cargo-backed package script; `bun test` invokes a different test runner. Cargo remains authoritative for Rust.
- Cargo is authoritative for Rust builds, dependency resolution, and tests. Pin a tested Rust toolchain; use rustfmt and Clippy. Commit workspace/application lockfiles. Explain any nightly requirement with concrete dependency evidence.
- Turborepo is the preferred monorepo task orchestration layer. It must wrap documented underlying commands, not replace Cargo's dependency graph. Keep remote caching optional; no hosted account is required.
- A `justfile` may expose convenient local commands through Bun. Avoid duplicating task logic between Just, Turbo, and scripts; document direct commands for contributors without the convenience wrappers.
- Blaze (`https://github.com/indexable-inc/blaze`) is a requested development acceleration candidate. Evaluate a pinned version against the actual GPUI project before adoption. Keep ordinary Cargo builds working; Blaze results do not replace checks with the pinned project Rust toolchain or release validation. Do not infer compatibility or performance from upstream claims.
- Do not add Node-based application tooling merely because Turbo orchestrates tasks. Select and pin package manager/Node/Turbo versions before configuring that layer.
- Tool installation and dependency changes require the approval process below. Existing bootstrap versions and their assessment are documented in `docs/development.md`.

## External dependency approval

Agents are autonomous within the agreed scope and existing approved stack. Before adding, replacing, upgrading, or installing an external dependency, prepare a concrete proposal and obtain explicit user approval. This includes Rust crates, JavaScript packages, development/build tools, services, model artifacts, and vendored code. Do not edit manifests/lockfiles, run installers, or introduce a service to adopt a proposed dependency while approval is pending.

Each proposal must state:

1. The problem and why existing code/tools cannot reasonably solve it.
2. The proposed package/tool and version or revision, scope, and source.
3. Open-source license compatibility, maintenance status, and relevant security implications.
4. Runtime, build-time, platform, and setup costs; any accounts, network services, or transitive risks.
5. Alternatives, recommendation, and how adoption will be verified.

Research and read-only inspection may proceed without approval. A named candidate or roadmap preference is permission to evaluate, not blanket permission for arbitrary packages or versions. Do not re-request approval already given for a concrete dependency and scope. Report automatically resolved transitive changes with the approved adoption; unexpected service/license requirements or material scope changes need a revised proposal.

No mandatory proprietary infrastructure services. Required additional services must be open source and runnable locally. OS SDKs/system components and the user's email provider are accepted exceptions. Local fixture development and ordinary tests must not require provider accounts.

## Rust safety and reliability

- Use typed errors and `Result` for recoverable failures. No production `unwrap()`; `expect()` requires a documented invariant indicating a programming bug. Tests may assert/unwrap setup and expected results.
- Ordinary core crates must forbid unsafe code. Isolate necessary platform/FFI unsafety behind small safe interfaces. Every unsafe block needs a precise `SAFETY` justification; unsafe functions need documented caller obligations. Verify ownership, lifetimes, threading, and callback behavior at the boundary. Use Miri for supported unsafe components; explain platform/FFI exclusions and provide appropriate integration checks.
- Keep blocking I/O, indexing, and expensive computation off the UI thread. Bound background concurrency, queues, and resource consumption. Do not hold locks across await points. Give background tasks explicit cancellation/shutdown behavior.
- Persist drafts and pending actions durably before acknowledging local success. Do not blindly retry uncertain sends or silently discard errors.
- Keep provider differences behind capability-aware adapters. Do not build speculative abstractions before concrete needs demonstrate them.
- Prefer clear ownership and simple code. Profile before adding performance complexity. No unsafe shortcuts to meet a benchmark.

## Privacy and untrusted content

Never commit secrets, credentials, personal email fixtures, or mailbox exports. Never log message bodies, subjects, recipient addresses, credentials, or tokens; review automatic tracing/debug serialization for accidental leakage. Use synthetic fixtures and sanitized diagnostics.

Store credentials in the OS credential store. Email content is untrusted: disable scripting, block remote images by default, and isolate rendering from application commands. Prototype status does not waive these requirements. Core email workflows must remain usable with AI disabled and without an application backend.

## Verification and completion

For Rust changes, run formatting checks, Clippy with warnings treated as errors for project code, and relevant tests using the affected workspace's pinned toolchain. Once manifests exist, the baseline commands from each workspace root are:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Add explicit supported feature/platform configurations where needed; do not blindly enable incompatible feature combinations. Keep lint configuration centralized within each workspace. Do not suppress or weaken checks to make a change pass; narrowly justified exceptions must be documented beside the code.

Test behavior and failure modes, not implementation details. Cover regression cases for bug fixes and meaningful parsing, persistence, synchronization, and recovery behavior. Ordinary tests must be deterministic and not depend on live providers. Keep live-provider checks separate and opt-in. Documentation-only changes do not require Rust builds.

Prototype completion additionally requires the M0 manual keyboard, HTML, composing, and accessibility checks, with measurements and limitations recorded. A successful build alone does not validate the framework choice.

Report exactly which checks ran and their outcomes. State unavailable or skipped checks and the reason; never imply they passed. Update affected documentation and decisions. No promotion of prototype code to production without an explicit review of retained code and limitations.

## Scope and handoff

Preserve unrelated and user-authored work. Make focused changes. Routine reversible implementation within the approved scope needs no repeated permission. Ask when a dependency approval or unresolved product decision is actually required; continue independent authorized work while waiting.

Do not publish, push, or create releases without user authorization. Do not change the product scope or accepted architecture silently. Finish with behavior changed, verification performed, and material limitations or remaining decisions.
