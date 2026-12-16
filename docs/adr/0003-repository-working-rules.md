# Repository working rules

Date: 2026-11-16 (recorded during initial planning; exact date not preserved)

Agreed after the initial product plan; enforced as agent instructions in `../AGENTS.md`.

- Use `apps/`, `crates/`, `packages/`, and `docs/` as needed. Do not scaffold empty production crates.
- Require the repository-local Rust skill for Rust writing, review, and refactoring; project safety rules also apply to experiments.
- Pin a tested Rust toolchain and commit workspace/application lockfiles. Use Cargo, rustfmt, and Clippy as the authoritative baseline.
- Prefer Turborepo for monorepo orchestration through Bun scripts and documented direct commands. No mandatory hosted caching account.
- New external dependencies, tooling installations, and dependency upgrades require a concrete assessment and explicit user approval before adoption. Routine implementation remains autonomous.
- Require relevant verification, protect unrelated work and private data, and report limitations honestly.

The bare scaffold uses Node 24.6.0, Bun 1.2.20, Rust 1.100.0, and Turbo 2.11.11. See `development.md` for the initial dependency assessment, commands, and caching policy. The engine contains no external Rust dependencies. The user authorized initial structure and tooling installation; future dependencies retain the explicit approval requirement.
