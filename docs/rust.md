# Rust

Rules for the Rust crates in `crates/`, `apps/desktop/src-tauri` and `infra/`. They add to the [coding standards](../CODING_STANDARDS.md). Use the [local Rust skill](../.agents/skills/rust-skills/SKILL.md) and its detailed rules when writing, reviewing or refactoring Rust; project rules and dependency approvals take precedence over it.

## Tooling

| Tool | Checks |
| --- | --- |
| rustfmt | Formatting |
| Clippy | `correctness` (deny), `suspicious` (warn), `unwrap_used` (deny), set in the workspace `Cargo.toml` |
| rustc lints | `unsafe_code = "forbid"` |
| cargo-audit | Advisories, in the audit workflow |

Run the checks in [development](development.md). Stricter lints (`missing_docs`, `wildcard_enum_match_arm`, `allow_attributes_without_reason`) are not enabled yet.

## Crate responsibilities

- The engine is framework-independent and owns mail state and rules. Provider identifiers and protocol behavior stay in adapters (`gmail`, `imap`).
- Desktop Rust owns IPC, OS integration and mapping settings to the engine.
- The `dotfiles` crate owns the user-editable config files: schemas, validation, persistence and path rules. It has no Tauri or async runtime.
- Add shared crates only for concrete boundaries.
- `apps/` holds client applications; `infra/` holds server-side applications that run apart from the desktop.

## Errors and panics

Recoverable failures are typed errors, one type per kind of failure. `unwrap` is for tests; `expect` only for a documented programming invariant whose message names it. Never catch a panic to carry on.

Enforced by: Clippy's `unwrap_used`, and review of each `expect` message.

## Unsafe code

Forbidden in core crates. Required FFI is isolated behind a safe interface, each safety invariant is documented in the API or design documentation, and it is verified with Miri where supported or with platform integration checks.

Enforced by: `unsafe_code = "forbid"`, and review.

## Concurrency

Release locks before awaiting. Bound queues and concurrency, and give every worker a cancellation and shutdown path. Persist before acknowledging.

Enforced by: review.

## Generated contracts

Specta IPC is generated and lives in `lib/tauri/` on the frontend. Regenerate it from its owner, and update the exporter, drift checker and consumers together.

Enforced by: the drift checker in the verify scripts.

## Dependencies and lockfiles

Keep lockfiles and generated files in the same commit as the change that produces them. SQLx query data in `.sqlx/` is committed with the query or migration change; never point `DATABASE_URL` at user mail.

Enforced by: the drift check in [development](development.md).
