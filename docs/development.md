# Development setup

## Current scope

The repository has monorepo tooling and an isolated, dependency-free Rust entry point in `prototypes/gpui/`. There is no production Cargo workspace, GPUI dependency, window, email engine, or service integration yet. Read [AGENTS.md](../AGENTS.md) before changing the project.

## Toolchain

- Node **24.6.0**, recorded in `.node-version` and package engines.
- Bun **1.2.20**, recorded in `packageManager` and package engines.
- Rust **1.89.0**, pinned in `rust-toolchain.toml` with rustfmt and Clippy.
- Turborepo **2.11.11**, installed as the sole direct development package.

Node and Bun match the existing installed versions. Bun is required for all JavaScript package management and script execution. Rust pins its existing stable compiler version for reproducibility. These are bootstrap versions, not long-term compatibility promises. Reevaluate Rust before selecting GPUI; do not silently change the toolchain to satisfy a dependency.

Install Node/Bun through your preferred version manager at the specified versions, and install Rust through rustup. From the repository root:

If Bun is installed in `~/.bun/bin` but not found by your shell, add that directory to your PATH (and shell configuration for future sessions):

```sh
export PATH="$HOME/.bun/bin:$PATH"
bun --version
```

Then install and verify:

```sh
rustup show active-toolchain
bun install --frozen-lockfile
bun run check
bun run verify
bun run build
bun run dev
```

The first Rust command installs the pinned toolchain if absent. First-time tool/package downloads require network access. Core scaffold checks require no account or hosted service. `bun run dev` currently prints a scaffold message and exits; it is not a desktop application yet.

## Commands

| Root command | Purpose |
| --- | --- |
| `bun run build` | Build the prototype through Turbo |
| `bun run check` | Type-check all prototype targets |
| `bun run fmt` | Format Rust code |
| `bun run fmt:check` | Check formatting without edits |
| `bun run lint` | Clippy across prototype targets, warnings as errors |
| `bun run test` | Run workspace tests; none exist in the bare entry point |
| `bun run verify` | Formatting, lint, and tests in sequence |
| `bun run dev` | Run the prototype entry point |

Without Turbo/Bun, run directly inside `prototypes/gpui/`:

```sh
cargo build --workspace --locked
cargo check --workspace --all-targets --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --locked
```

An optional `justfile` forwards to Bun. Just is not installed or required. Underlying Cargo commands are defined in the prototype's `package.json`; wrappers do not duplicate logic.

Always use Bun for package installation and package scripts, and commit `bun.lock`. Use `bun run test` rather than `bun test`: the former invokes our Cargo test script, while the latter invokes Bun's own test runner. No other JavaScript package-manager lockfiles belong in this repository.

## Task orchestration and caching

Bun discovers `apps/*` and `prototypes/*` through the root `package.json` workspaces field. Shared Rust libraries will be managed by Cargo when the production workspace exists; do not turn every crate into a JavaScript package.

Turbo orchestrates Cargo tasks. Task-result caching is initially disabled: restoring compiler outputs or skipping checks based on incomplete platform/toolchain hashes would be premature. Cargo retains its own incremental build cache. Root Turbo commands restrict cache access to local storage; no remote cache account is required.

Compilation and tests remain authoritative through pinned Cargo. Blaze is not installed or required. Evaluate a specific version on the actual GPUI dependency graph before adoption, recording cold and incremental timings, resource usage, and correctness differences. Upstream currently describes a separate compiler toolchain; do not treat it as a transparent replacement for the project Rust pin.

## Dependency assessment: initial tooling

The user authorized bare structure and dependency installation after agreeing the repository policy. This setup uses that authorization for one direct development dependency: `turbo@2.11.11` from the npm registry, the requested task orchestration layer. It is MIT-licensed, with source at [vercel/turborepo](https://github.com/vercel/turborepo). Bun resolves platform-specific Turbo binaries into the lockfile and installs the applicable binary; no application runtime dependencies or service accounts are introduced.

Cargo alone remains sufficient for the Rust scaffold; Turbo adds the requested common monorepo command layer. Verification covers frozen-lockfile installation, task discovery, and underlying checks/build/run. No Rust crates, Blaze, Just binary, CI integrations, or hosted caching are introduced. Subsequent external additions remain subject to the approval rule in `AGENTS.md`.
