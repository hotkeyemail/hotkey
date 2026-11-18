# Storage foundation dependency proposal

Status: approved by the user on 2026-11-17 (scope: the exact pins below, for the
storage experiment and the subsequent foundation). Adopted as development-only
dependencies; see [Resolved adoption](#resolved-adoption).

## Problem and scope

The approved account workflow needs durable metadata and eventual mail storage.
The existing stack has no SQLite driver, checked SQL queries or migration tool.
Handwritten SQLite FFI and SQL validation would add substantial maintenance and
safety work. This proposal authorizes the storage experiment and subsequent
foundation implementation with the same dependencies, conditional on passing the
[storage validation gate](storage-design.md). It does not authorize OAuth, HTTP,
credential-store dependencies or production adoption without measurement.

## Exact candidates

All packages come from crates.io, with exact direct pins and a committed root
Cargo.lock. No manifest or lockfile changes occur before approval.

| Package | Version | Scope and features | License |
| --- | --- | --- | --- |
| sqlx | 0.9.0 | Desktop Rust persistence/experiment; defaults disabled; sqlite-bundled, macros, migrate, runtime-tokio | MIT OR Apache-2.0 |
| sqlx-cli | 0.9.0 | Local development tool; defaults disabled; sqlite only; migrations and offline metadata generation/checking | MIT OR Apache-2.0 |
| tokio | 1.54.1 | Desktop Rust direct dependency; defaults disabled; rt-multi-thread, sync, time, macros for bounded work, shutdown and deterministic async tests | MIT |
| libsqlite3-sys | 0.37.0 | Explicit native-version constraint in desktop Rust; bundled SQLite, no application FFI calls | MIT bindings; SQLite public domain |

Tokio 1.54.1 is already in the production lockfile transitively; direct use still
requires this approval. Reuse Tauri's runtime in the app, rather than constructing
a second runtime. A standalone experiment/test may construct its own runtime.
Keep SQLx/Tokio out of the framework-independent engine.

SQLx 0.9.0 declares Rust 1.94, below the repository's 1.100 pin. Its SQLite binding
range accepts libsqlite3-sys 0.37.0. Verify the actual resolved native version and
FTS5 availability before any experiment. The research identifies that binding's
bundle as SQLite 3.51.3; check the artifact and runtime `sqlite_version()` rather
than treating a wrapper version as proof of the required WAL fix. Reject an
unexpected or unfixed engine. CLI uses its own locked tool graph; record its
actual SQLite version separately and never treat it as the application's engine.

## Maintenance, security and costs

SQLx is maintained under transact-rs; Tokio and the rusqlite binding project are
established upstream projects. Release activity is not a security audit. Declared
permissive licenses are compatible with the copyleft direction; review resolved
transitive licenses and advisories before acceptance, including the CLI graph.
The exact application license remains unresolved.

Costs include proc-macro compilation, a separately compiled developer CLI, bundled
SQLite C compilation with the existing platform toolchain, runtime tasks, and
SQLite worker threads. Bound connections and work globally across accounts.
Use parameter binding, restricted application-owned paths, short transactions,
and sanitized errors. Never load arbitrary SQLite extensions. No database TLS,
PostgreSQL/MySQL drivers, hosted database, account or new service is proposed.
Registry downloads need network; ordinary tests and builds use local synthetic
databases and committed offline metadata. Bundling avoids reliance on macOS's
SQLite version, but makes future native security updates our responsibility.

## Alternatives and recommendation

Recommend SQLx because compile-checked SQL is an explicit user preference and its
offline workflow fits account-independent development. rusqlite with a bounded
worker is a simpler synchronous alternative but does not itself supply SQLx's
schema-checked macros. Dynamic SQLx row mapping avoids the CLI metadata workflow
but drops compile-time schema validation. An ORM adds machinery without a demonstrated
need. Do not install competing SQLite wrappers into the same graph merely to
benchmark them; native-link version constraints may conflict.

## Verification before acceptance

- Resolve only the approved pins/features, review transitive/license changes and
  unexpected native links; stop for material compatibility or license changes.
- Confirm bundled SQLite version, FTS5, WAL-fix inclusion and configured durability.
- Build disposable databases from migrations; generate committed query metadata;
  prove offline compilation and `cargo sqlx prepare --check` detect drift.
- Run the existing 100,000-message mixed-load/recovery experiment, including
  foreground latency, durable-save queues, checkpoints, multiple accounts,
  migration, interruption, storage exhaustion and backup/restore. Record native
  UI measurements separately; query timing alone does not validate responsiveness.
- Run pinned rustfmt, locked warnings-as-errors Clippy and workspace tests, frontend
  checks and binding drift for any application integration. Report actual costs
  and remaining gates; a passing experiment is not real Gmail integration.

## Primary sources

- [SQLx version/features/licenses](https://github.com/transact-rs/sqlx/blob/v0.9.0/Cargo.toml).
- [SQLx CLI manifest](https://github.com/transact-rs/sqlx/blob/v0.9.0/sqlx-cli/Cargo.toml).
- [Checked queries](https://docs.rs/sqlx/latest/sqlx/macro.query.html).
- [SQLite binding release](https://docs.rs/crate/libsqlite3-sys/0.37.0).
- [Tokio](https://docs.rs/tokio/1.54.1/tokio/).
- [SQLite WAL-reset fix](https://www.sqlite.org/wal.html#the_wal_reset_bug).

No installation, dependency resolution, security-advisory audit or benchmark has
been performed for this proposal. Authentication dependencies will receive a
separate concrete assessment before that implementation begins.

## Resolved adoption

Recorded 2026-11-17. Direct pins are unchanged from the table above. They
started as desktop `[dev-dependencies]` for the experiment and moved to
`[dependencies]` when the user chose to build the account foundation on them (see
the decision record); the [measurement gate](storage-design.md) is still open.
Authentication dependencies (OAuth/HTTP, OS credential store, browser launch) are
not covered by this approval and need their own proposal.

- Cargo added 42 lockfile entries. `sqlx-mysql` and `sqlx-postgres` appear in
  `Cargo.lock` as optional resolutions, but neither is in the compiled graph
  (`cargo tree` shows only `sqlx-core`, `sqlx-sqlite` and the macro crates).
  No TLS, PostgreSQL or MySQL driver is built.
- Linked SQLite is **3.51.3**, confirmed at runtime by `sqlite_version()` in the
  experiment's tests (which fail on any other version), so the WAL-reset fix is
  present. `libsqlite3-sys 0.37.0` is the only native link.
- `sqlx-cli 0.9.0` was installed with `--no-default-features --features sqlite`
  into the ignored `target/sqlx-tool` directory. Its published lockfile reports four
  yanked crates (`chacha20 0.10.0`, `der 0.8.0`, `crypto-bigint 0.7.3`,
  `spin 0.9.8`). They are build-time developer-tool dependencies and are not in the
  application graph; assess them before any CLI upgrade or CI adoption. No
  advisory audit of the application or CLI graph has been performed.
- Offline metadata is committed under `.sqlx/`. An offline build with no
  `DATABASE_URL` succeeds, and `cargo sqlx prepare --check` was shown to fail
  after a query edit and pass after reverting it.
