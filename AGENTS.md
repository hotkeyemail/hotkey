# Working in Hotkey

## Start a thread

- Before editing any tracked file, give each new change thread its own branch and worktree. Reuse the thread's existing branch and worktree for follow-up work. Keep the primary checkout on the default branch for coordination.
- Inspect the current branch, worktree list and working-tree status first. For independent work, fetch the remote and branch from its default branch. For dependent work, use the required branch as the base and identify that dependency in the PR. Honor an explicitly requested base.
- Keep all edits, checks and Git operations in the thread's worktree. Preserve unrelated changes and other threads' worktrees; stage only files and hunks owned by the task.

## Before changing code

- Read the [product spec](docs/project-spec.md), [decision record](docs/adr/README.md), relevant [milestone](docs/roadmap.md), and any more specific `AGENTS.md` in the affected directories. Use the latest applicable decision when reading older plans. Raise unresolved product tradeoffs and record the resolution.
- Tooling, setup, verification commands and generated files are documented in [development](docs/development.md). Use Bun for JS tooling and Cargo for Rust. Keep lockfiles and generated files with the changes that produce them.
- Rust writing, review and refactoring require the [local Rust skill](.agents/skills/rust-skills/SKILL.md) and its relevant detailed rules. Report missing guidance. Project rules and dependency approvals take precedence over skill recommendations.

## Architecture

- The framework-independent Rust engine owns mail state and rules. Keep provider identifiers and protocol behavior in adapters. Desktop Rust owns IPC, OS integration and the mapping from settings to the engine. The `dotfiles` crate owns the user-editable config files: schemas, validation, persistence and path rules, with no Tauri or async runtime. Add shared crates only for concrete boundaries.
- `apps/` holds client applications and `infra/` holds server-side applications that run apart from the desktop.
- Desktop `routes/` owns validated navigation, loaders, screen composition and the shared router configuration in `routes/router.ts`, including TanStack Router's shared loading, error and not-found defaults. Retry reloads failed data and resets render errors.
- Desktop `components/` owns presentation. A feature folder holds its components, a `hooks/` folder with one React hook per `use-<name>.ts` file, a `helpers/` folder for pure single-feature logic, and colocated tests. No hook is exported from a provider or component file. `index.tsx` is the feature's screen or section entry. App-level pieces live in `shell/`; cross-cutting preferences live in `preferences/`.
- `lib/` holds only React-free logic shared by two or more features: one folder per module with an `index.ts` entry and colocated tests, imported by folder. `lib/` imports no React and no TanStack Query hooks, and Biome enforces the boundary.
- TanStack Query hooks live in the feature that calls them. React owns UI state and edits awaiting acknowledgment. Show drafts as saved only after `save_draft` succeeds. Rust owns the shortcut schema, and `lib/shortcuts` owns browser key-event policy.
- Keep generated Specta IPC in `lib/tauri/` and update the exporter, drift checker and consumers together when moving it. Regenerate contracts from their owners. Use exhaustive generated failures in `lib/error` plus a safe fallback for unknown transport failures. Keep raw diagnostics out of the UI.
- `packages/ui` owns reusable primitives and theme styles. Keep the Tauri → Vite → Tailwind lifecycle in one pipeline.

## Implementation discipline

- Keep code self-explanatory through names, types, structure and tests. Do not add comments to code; put durable rationale in the appropriate design documentation instead.
- Keep React declarative. Do not introduce `useEffect` in new code. Prefer event handlers, derived state, TanStack Query, and explicit state transitions; if an integration genuinely cannot use those seams, surface the design tradeoff before adding an effect.
- Avoid timing-based UI fixes and imperative timers such as `setTimeout`, `setInterval`, and `requestAnimationFrame`. Resolve ordering with state transitions, lifecycle-owned asynchronous work, query invalidation, CSS transitions, or platform APIs.
- Document only durable design concepts and real architectural foundations. Do not add routine implementation narration or documentation that duplicates readable code. When documentation is warranted, keep it concise enough for a human to understand in five minutes and update the authoritative document rather than creating a parallel explanation.

## Safety and dependencies

- Persist drafts and queued changes before acknowledging success. Surface recovery states and reconcile uncertain sends before retrying. Keep expensive work off the UI thread, bound queues and concurrency, and give workers cancellation and shutdown paths. Release locks before awaiting.
- Use typed Rust errors for recoverable failures. Reserve `expect` for documented programming invariants and `unwrap` for tests. Forbid unsafe code in core crates. Isolate required FFI behind safe interfaces, document each safety invariant in the API or design documentation, and verify it with Miri where supported or platform integration checks.
- Use the OS credential store in production and synthetic fixtures in ordinary tests. Keep secrets and personal mail out of commits and message content, addresses and tokens out of diagnostics. Disable email scripting, block remote images by default and isolate email rendering from app commands.
- Get explicit approval before adding, upgrading, replacing or installing external dependencies, tools, services or vendored code. Propose the need, exact version/source/scope, license, maintenance and security, setup and runtime costs, transitive risks, alternatives and verification. Keep required infrastructure open source and locally runnable, with the accepted OS and email-provider exceptions. See [approved scopes](docs/dependencies.md).

## Verify and hand off

- Use descriptive names, explicit public TypeScript types and straightforward control flow. Review the diff for readability, unrelated changes and stale documentation.
- For code changes, run the applicable checks in [development](docs/development.md). Use root `bun run verify` for workspace verification and `bun run test` for the Cargo-backed script. Keep Biome strict and use its safe fixes. Add regression coverage for fixes and consequential failure or recovery paths using fake providers. Keep live-provider checks opt-in.
- Report checks run, their outcomes and any skips. Record native keyboard, composing, accessibility, HTML isolation and performance evidence when claiming production acceptance. Documentation-only changes need no builds.

## Commits and pull requests

- Requests to change this repository authorize commits, branch pushes and PR creation by default. Honor explicit instructions to keep work local or uncommitted. Merging, publishing releases and deploying require explicit authorization.
- Commit each small, independently reviewable change as it is completed. Split unrelated fixes, refactors or cleanup into separate commits, even within one module. Include tests, generated outputs and lockfile changes with the change they verify or support.
- Before each commit, run the checks applicable to that change, inspect the staged diff and confirm it contains only the intended change. Complete workspace verification for code changes before marking the PR ready for review.
- Name branches `type/short-name`, such as `feat/add-search`. Use Conventional Commits with a required scope, such as `feat(web): add search`, with an imperative, lowercase subject of about 72 characters and no trailing period. Include a body when the reason needs explanation. Omit AI attribution and AI co-author trailers.
- PR titles use the same format as commit subjects. CI enforces these rules on PR branches, commits, titles and descriptions. See [convention checks](docs/development.md#convention-checks).
- Before opening a PR or pushing updates to one, read and apply the [repository-local PR skill](.agents/skills/pr/SKILL.md). Keep the PR description in its required format.
- Push completed commits to the thread's remote branch and open a PR against its base. Keep one PR per coherent task, using a draft while work or required checks remain incomplete. Keep the title, description and verification evidence current as the scope changes.
- Once a PR is approved, rebase it on the latest base, run `bun run release:bump` (detects the bump from PR commits; use `-- --base <base-ref>` for a different PR base), commit the result alone as `chore(release): bump version to X.Y.Z` and push it. Do not bump during review. See [releasing](docs/releasing.md#bumping-on-approval).
- Apply review fixes and refactors as further small commits on the same branch and push them to the existing PR. Complete the CodeRabbit loop below before handing off as ready for review. If checks, pushing, PR creation or review are blocked, report the blocker and remaining work with the PR link.

### CodeRabbit review loop

1. After opening a PR and after every push, wait for CodeRabbit's CI check and review to finish for the latest head commit. Keep the task active while waiting; use the environment's PR watch/resume mechanism when available. If review is skipped, missing or failed, restore or request review and wait for completion; report a blocker if it cannot run.
2. Read the completed review, PR comments and every unresolved CodeRabbit review thread, including findings from earlier commits. Account for all findings, including security findings and findings outside inline threads; a passing check alone is insufficient.
3. Fix actionable findings, run the checks applicable to each fix, commit and push to the same PR. Resolve a finding only after verifying the fix. For a false positive or inapplicable suggestion, record the concrete rationale on the PR before resolving it. Escalate findings that require a product decision or dependency approval and keep them unresolved until decided.
4. Repeat from step 1 after every push. Finish only when CodeRabbit has completed review of the current head, all required CI checks pass, and no unresolved CodeRabbit findings remain. Hand off with the PR link, reviewed head commit and verification results. Merging still requires explicit authorization.

## Agent skills

### Issue tracker

Issues live in GitHub Issues for `hotkeyemail/hotkey`, used through `gh`. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role vocabulary: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: root `GLOSSARY.md` and `docs/adr/`. See `docs/agents/domain.md`.
