# Contributing

How a change gets from a branch into `main`. The rules for the code itself are in the [coding standards](CODING_STANDARDS.md).

## Setup

Tooling, setup, verification commands and generated files are in [development](docs/development.md). Use Bun for JavaScript tooling and Cargo for Rust.

## Branches and worktrees

Each change thread has its own branch and its own worktree, created before the first edit to a tracked file. The primary checkout stays on the default branch for coordination.

- Inspect the current branch, worktree list and working-tree status first.
- Independent work branches from the fetched remote default branch. Dependent work branches from the branch it needs, and the pull request names that dependency. An explicitly requested base wins.
- Keep edits, checks and Git operations in the thread's worktree. Preserve unrelated changes and other threads' worktrees, and stage only what the task owns.
- Name branches `type/short-name`, such as `feat/add-search`.

Enforced by: the `Commit and PR conventions` workflow for the branch name; review for the rest.

## Commits

Commit, push, open a pull request or merge only when asked. Do not commit files likely to hold secrets.

- Use Conventional Commits with a required scope: `type(scope): description`, for example `feat(web): add search`. Types are `build`, `chore`, `ci`, `docs`, `feat`, `fix`, `perf`, `refactor`, `revert`, `style` and `test`.
- The description is imperative, lowercase, about 72 characters and without a trailing period. Add a body when the reason needs explaining.
- Commit each small, independently reviewable change. Split unrelated fixes, refactors and cleanup into separate commits, and keep tests, generated outputs and lockfile changes with the change they support.
- Before each commit run the checks that apply, inspect the staged diff and confirm it holds only the intended change.
- Omit AI attribution and AI co-author trailers. Human co-authors are allowed.

Enforced by: `bun run conventions:commits origin/main HEAD` locally and the `Commit and PR conventions` workflow, described in [development](docs/development.md#convention-checks).

## Checks

Run the checks in [development](docs/development.md) that apply to the change. Root `bun run verify` verifies the workspace and `bun run test` runs the Cargo-backed script. Biome stays strict; use its safe fixes. Complete workspace verification for code changes before marking a pull request ready for review.

Documentation-only changes need no builds.

Report the checks run, their outcomes and any skips. Record native keyboard, composing, accessibility, HTML isolation and performance evidence when claiming production acceptance.

## Pull requests

- One pull request per coherent task. Use a draft while work or required checks remain incomplete.
- The title uses the same format as a commit subject.
- The description follows the [pull request template](.github/pull_request_template.md), written with the [PR skill](.agents/skills/pr/SKILL.md): Summary, Evidence and Merge Danger, with `**Before:**` and `**After:**`, a one-way or two-way `**Door:**` and a `**Blast Radius:**`.
- Keep the title, description and evidence current as the scope changes.
- Apply review fixes as further small commits on the same branch.
- Once a pull request is approved, rebase it on the latest base, run `bun run release:bump` (use `-- --base <base-ref>` for a different base), commit the result alone as `chore(release): bump version to X.Y.Z` and push it. Do not bump during review. See [releasing](docs/releasing.md#bumping-on-approval).
- Merging, publishing releases and deploying require explicit authorization.

Enforced by: the `Commit and PR conventions` workflow for title and description format, and review.

## Issues

Bugs, features, deferred work and the roadmap are GitHub issues on `hotkeyemail/hotkey`. [Issue tracker](docs/agents/issue-tracker.md) and [triage labels](docs/agents/triage-labels.md) describe the workflow. A pull request that resolves an issue links it with `Closes #<number>`.

## Documentation

Each document answers one question, and each fact lives in the document that owns it. Other documents link to it.

| Document | Answers |
| --- | --- |
| [README](README.md) | What Hotkey is |
| [AGENTS.md](AGENTS.md) | Where an agent finds each answer |
| [Contributing](CONTRIBUTING.md) | How a change gets into `main` |
| [Coding standards](CODING_STANDARDS.md), [TypeScript](docs/typescript.md), [Rust](docs/rust.md) | How code is written |
| [Glossary](GLOSSARY.md) | Which words to use |
| [Project spec](docs/project-spec.md), [engine](docs/engine/README.md), [services](docs/services/) | What Hotkey does and how it is shaped |
| [Development](docs/development.md), [releasing](docs/releasing.md) | How to build, verify and ship |
| [Dependencies](docs/dependencies.md) | Which dependencies are approved |
| [ADRs](docs/adr/README.md) | Why a hard-to-reverse decision was made |
| [Issues](https://github.com/hotkeyemail/hotkey/issues) and [milestones](https://github.com/hotkeyemail/hotkey/milestones) | What comes next, and every decision left for later |

A pull request updates the document that owns what it changes:

- A change to behavior, storage or deployment updates the design document that owns it.
- A hard-to-reverse decision, made or reversed, gets an ADR. Work that would contradict an ADR says so and proposes a new one.
- A dependency added, replaced or changing status updates [dependencies](docs/dependencies.md).
- A new term used in code is added to the glossary.
- Work or a decision left for later gets an issue.
- A new or renamed label updates [triage labels](docs/agents/triage-labels.md) and GitHub together.

Document only durable design concepts. Do not add routine implementation narration or text that repeats readable code.

Enforced by: review.
