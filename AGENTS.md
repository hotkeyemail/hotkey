# Hotkey

Hotkey is a keyboard-driven, offline-first desktop email client for technical people, built on a framework-independent Rust engine. The product, its principles and its scope are in [README.md](README.md) and the [project spec](docs/project-spec.md).

## Where each answer lives

Reach for the document that owns the question in front of you. The full map is in [CONTRIBUTING.md](CONTRIBUTING.md#documentation).

- **Writing or reviewing code:** [CODING_STANDARDS.md](CODING_STANDARDS.md), with the [TypeScript](docs/typescript.md) and [Rust](docs/rust.md) detail. Rust work also requires the [local Rust skill](.agents/skills/rust-skills/SKILL.md).
- **Naming** a type, function, column or concept: [GLOSSARY.md](GLOSSARY.md).
- **Product scope and behavior:** the [project spec](docs/project-spec.md), the [engine design](docs/engine/README.md) and the [services](docs/services/). [docs/adr/](docs/adr/README.md) says why; the newest record on a topic wins. When work would contradict an ADR, say so and propose a new ADR rather than overriding it.
- **Setup, checks and generated files:** [docs/development.md](docs/development.md). Releases: [docs/releasing.md](docs/releasing.md).
- **Adding or upgrading a dependency, tool, service or vendored code:** get explicit approval first. [docs/dependencies.md](docs/dependencies.md) lists what is approved and what a proposal must cover.
- **What comes next, or a decision left open:** open an issue, as [docs/agents/issue-tracker.md](docs/agents/issue-tracker.md#deferred-work-and-milestones) describes. Documents link to the issue instead of keeping their own list.
- **Branching, committing or opening a pull request:** [CONTRIBUTING.md](CONTRIBUTING.md). Write every PR description with the [PR skill](.agents/skills/pr/SKILL.md).

## Agent skills

### Issue tracker

Issues live in GitHub Issues for `hotkeyemail/hotkey`, used through `gh`. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role vocabulary: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: root `GLOSSARY.md` and `docs/adr/`. See `docs/agents/domain.md`.

## Git

- Commit, push, open a pull request or merge only when asked.
- Before editing any tracked file, work on a branch in its own worktree as [CONTRIBUTING.md](CONTRIBUTING.md#branches-and-worktrees) describes.
- Add no AI attribution or AI co-author trailers to commits or pull requests.
