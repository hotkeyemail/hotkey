# GPUI feasibility scaffold

An independent Cargo workspace for M0. Currently a dependency-free entry point that checks development wiring; it does not create a window or validate GPUI. The framework and platform integration dependencies will be assessed before introduction.

Run `bun run dev` from the repository root or `cargo run --locked` here. See [development setup](../../docs/development.md) for checks.

The root Rust toolchain pin applies to this workspace. Revisit that version against the selected GPUI revision's actual requirements. Do not promote this scaffold to production architecture by default.
