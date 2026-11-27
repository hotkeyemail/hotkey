# Account foundation: authentication, storage and status

Status: consolidated design and dependency record. The design was confirmed by the
user on 2026-11-17 and implemented the same day for persistence, lifecycle, recovery
and status observation with the macOS Keychain and Google OAuth adapters (identity
scopes); see [the decision record](decisions.md). Frontend subscription/UI remains;
the live Google run passed per the user's report on 2026-11-18. Production storage
adoption retains its measurement gate, and existing M0 acceptance gaps remain open.

This document replaces the former account-foundation design, storage dependency
proposal and authentication dependency proposal. It records the design, the exact
dependencies that were approved, and the adoption evidence together.

## First outcome

Connect one Gmail development/test account, restart Hotkey, and recover its
connected or reconnect-required state. Model multiple accounts from the start;
prove the first workflow with one account. Synchronization, sending and the full
mail schema follow. Ordinary development and tests remain provider-independent.

Complete the existing [storage experiment gate](storage-design.md) before adopting
production persistence. Account metadata alone cannot validate mail storage. SQLx is
the preferred wrapper candidate, subject to exact dependency approval, linked SQLite
assessment and measured results.

## Modules and their interfaces

| Module | Interface and behavior hidden inside |
| --- | --- |
| Account lifecycle | Connect, reconnect, cancel, disconnect and explicitly remove an account; coordinate durable metadata and OS credentials, identity matching and interrupted setup recovery. |
| Persistence | Typed domain reads and durable writes; hide SQLx types, connections, SQL, migrations, transaction policy and bounded scheduling. |
| Account-status observation | Initial snapshot and pushed updates; hide snapshot/update ordering, missed-update recovery and subscription cleanup. |

These are responsibilities, not instructions to create three crates or generic
traits. Keep mail rules and account concepts in the framework-independent engine;
desktop Rust owns OS credential integration, transport and persistence mechanics.
Keep Gmail-specific authorization and identifiers in its concrete adapter.
Place seams where behavior genuinely varies; do not add forwarding repositories
or an abstract database interface merely for hypothetical replacements.

Rust owns application state. TypeScript renders query snapshots and issues typed
commands. Generate commands, status types and safe failures through the existing
Specta exporter under desktop `lib/tauri`; do not duplicate transport types.
Frontend subscription logic belongs in a named `lib` folder, with presentation in
components and loading/navigation in routes. Use the existing centralized safe
error presentation.

## Identity and authentication lifecycle

- Use a stable internal account ID; email addresses are display data, not identity.
  Match Gmail accounts by verified Google identity. Connecting an already-known
  identity updates its existing record; reconnecting with another identity fails
  clearly without replacing the original account.
- One active authentication attempt per account. Repeated starts reuse the active
  attempt. Attempts have cancellation and a finite timeout. Cancellation, timeout
  and disconnect invalidate late callbacks. Also bound attempts for accounts that
  have not yet been identified.
- A connected result is acknowledged only after credentials and account metadata
  are both stored. SQLite and the OS credential store do not share a transaction;
  the lifecycle implementation must reconcile partial writes after interruption.
  Never infer success from opening the browser or receiving an authorization code.
- Credential rejection preserves cached mail and local work, marks reconnect
  required, and pauses operations needing authorization. Temporary network failure
  does not invalidate credentials.
- Disconnect stops provider access and deletes local credentials, preserving local
  mail and work. Remote revocation failures remain visible. Account removal is a
  separate destructive action that discloses local data loss, especially unsent
  drafts and pending operations.
- Secrets never cross IPC or enter diagnostics. OS credential-store access failure
  must remain distinguishable from rejected provider credentials.

The first live OAuth milestone targets development/test accounts. Research public
distribution requirements before choosing the implementation; development success
does not establish distribution readiness.

## Name, color, icon and order

Each account also stores how the person sees it: a name, a color, an icon, its place in
their order and when it was first connected (`accounts.name`, `color`, `icon`, `position`,
`connected_at`, migration `0002`). They belong to the account's lifetime and go with its row.
Rust owns the closed sets of colors and icons and the defaults a new account starts with
(Personal, Work, then Account N; the provider's color or the next free swatch; the provider's
icon), and writes them when the account is created, so an account never exists without an
identity. Names are unique ignoring ASCII case. Editing a name and reordering are
all-or-nothing writes that publish a new status revision. See
[the decision](decisions.md#account-identity-and-the-account-scoped-sidebar--2026-11-23).

## Responsive status

Represent independent dimensions rather than one mutually exclusive status:

| Dimension | Agreed conceptual states |
| --- | --- |
| Connection | Checking, online, offline |
| Authentication | Disconnected, connecting, authenticated, reconnect required |
| Synchronization | Idle, fetching, backing off, failed |

Authenticated means usable credentials are available, not that Google has just
validated them. Online means a recent successful provider request, not a guarantee
of current connectivity. Startup/unknown connectivity is checking. Use actual
request outcomes and OS network changes rather than continuous probe requests.
Distinguish temporary provider failures from network unavailability and credential
rejection. Status must never imply synchronization exists before fetching is
implemented.

Rust supplies a snapshot followed by pushed changes. Reconcile after subscription
reconnection or missed updates. The implementation must prevent updates between
snapshot and subscription from being lost, reject stale updates, bound buffering,
and release subscriptions on teardown. The wire mechanism, revision format and
queue bounds remain implementation details to specify and verify. A frontend
snapshot is not an authoritative account store; frontend timers must not invent
provider state.

## SQLx evaluation

Use checked macros for static queries, committed `.sqlx` metadata, offline ordinary
builds, and a metadata drift check against a disposable SQLite database built from
migrations. Typed row mapping alone does not validate SQL against the schema at
compile time. Keep dynamically composed queries limited and behavior-tested.

Assess SQLx, CLI, runtime features and the actual linked SQLite engine separately.
Disable unnecessary defaults and drivers. Retain the storage document's WAL-fix
requirement, FTS5 verification, durability settings, bounded concurrency and
foreground-priority experiments. Do not select a runtime or loosen durability
merely because the wrapper offers those options.

## Verification and delivery order

1. Confirm this consolidated design and prepare concrete dependency proposals.
2. Run the approved synthetic storage experiment; record measurements, recovery
   results and limitations before production adoption.
3. Implement durable account lifecycle and credential coordination with
   deterministic fault injection for interrupted writes and late callbacks.
4. Expose generated status snapshots/updates; test ordering, missed updates,
   account isolation, reconnect and cleanup through the observation interface.
5. Exercise the live development-account browser flow separately and opt-in;
   restart, rejection and network-loss behavior must match fixture tests.

Cover duplicate identities, reconnect mismatch, cancellation, timeout, disconnect
during authorization, credential-store failures, metadata write failures, partial
setup recovery and stale status delivery. Use real disposable SQLite databases for
persistence tests. Ordinary tests require no live provider account. Production
checks still include pinned rustfmt, warnings-as-errors Clippy, Rust/frontend tests,
binding drift, strict TypeScript, formatting and lint. Manual native responsiveness
and remaining M0 acceptance are not established by passing builds.

## Dependency record

Both proposals below were approved by the user on 2026-11-17 and adopted the same
day. They are kept here as the exact scope, provenance and adoption evidence for
the account foundation. The current manifests and lockfiles describe the installed
graph; this record does not authorize upgrades.

### Storage foundation

#### Problem and scope

The approved account workflow needs durable metadata and eventual mail storage.
The existing stack has no SQLite driver, checked SQL queries or migration tool.
Handwritten SQLite FFI and SQL validation would add substantial maintenance and
safety work. This proposal authorizes the storage experiment and subsequent
foundation implementation with the same dependencies, conditional on passing the
[storage validation gate](storage-design.md). It does not authorize OAuth, HTTP,
credential-store dependencies or production adoption without measurement.

#### Exact candidates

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

#### Maintenance, security and costs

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

#### Alternatives and recommendation

Recommend SQLx because compile-checked SQL is an explicit user preference and its
offline workflow fits account-independent development. rusqlite with a bounded
worker is a simpler synchronous alternative but does not itself supply SQLx's
schema-checked macros. Dynamic SQLx row mapping avoids the CLI metadata workflow
but drops compile-time schema validation. An ORM adds machinery without a demonstrated
need. Do not install competing SQLite wrappers into the same graph merely to
benchmark them; native-link version constraints may conflict.

#### Verification before acceptance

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

#### Resolved adoption

Recorded 2026-11-17. Direct pins are unchanged from the table above. They
started as desktop `[dev-dependencies]` for the experiment and moved to
`[dependencies]` when the user chose to build the account foundation on them (see
the decision record); the [measurement gate](storage-design.md) is still open.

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

#### Primary sources

- [SQLx version/features/licenses](https://github.com/transact-rs/sqlx/blob/v0.9.0/Cargo.toml).
- [SQLx CLI manifest](https://github.com/transact-rs/sqlx/blob/v0.9.0/sqlx-cli/Cargo.toml).
- [Checked queries](https://docs.rs/sqlx/latest/sqlx/macro.query.html).
- [SQLite binding release](https://docs.rs/crate/libsqlite3-sys/0.37.0).
- [Tokio](https://docs.rs/tokio/1.54.1/tokio/).
- [SQLite WAL-reset fix](https://www.sqlite.org/wal.html#the_wal_reset_bug).

No installation, dependency resolution, security-advisory audit or benchmark was
performed for the storage proposal before approval.

### Authentication

#### Problem and scope

The account lifecycle is implemented and tested behind two seams, but the app ships
inert placeholders. Two adapters are missing before a Gmail development account can
connect and survive a restart:

1. **OS credential store** — keep the refresh token in the macOS Keychain (and
   later Windows/Linux stores), never in SQLite.
2. **Google identity provider** — OAuth 2.0 for desktop apps: system browser,
   loopback redirect, PKCE, code exchange, identity validation, revocation.

Existing code cannot do either: no HTTPS client, no OS credential API binding and no
browser launcher is in the compiled graph (`reqwest`/`hyper` appear in `Cargo.lock`
for another target but are not compiled for the desktop app). Hand-writing Keychain
FFI or TLS is unsafe-code and security work the repository forbids or should avoid.

This proposal covers authentication only. It adds no account, hosted service or
application backend. Ordinary tests use a local fake OAuth server and need no Google
account; the live flow is a separate opt-in check.

#### Proposed direct dependencies

All from crates.io, exact pins, desktop Rust only (never the engine).

| Package | Version | Role | License |
| --- | --- | --- | --- |
| keyring | 4.2.0 (default features) | Credential store. Selects the Keychain store on macOS, Credential Manager on Windows, Secret Service on Linux, per target. | MIT OR Apache-2.0 |
| ureq | 3.5.2, `default-features = false`, `native-tls` | Blocking HTTPS client for token exchange and revocation, called through `spawn_blocking` like credential access. Uses the OS trust store (Security.framework on macOS). | MIT OR Apache-2.0 |
| open | 5.4.5 | Launch the system browser at the authorization URL. | MIT |
| zeroize | 1.9.2 | Zero credential bytes on drop (closes a documented gap in `Secret`). | Apache-2.0 OR MIT |
| sha2 | 0.11.1 | PKCE S256 challenge. Already resolved transitively. | MIT OR Apache-2.0 |
| getrandom | 0.4.3 | PKCE verifier, `state` and nonce from OS randomness. Already resolved. | MIT OR Apache-2.0 |
| base64 | 0.23.1 | base64url for PKCE and decoding the identity-token payload. Already resolved. | MIT OR Apache-2.0 |
| url | 2.5.8 | Build the authorization URL; parse the redirect and form bodies. Already resolved. | MIT OR Apache-2.0 |

Also a **feature change to an approved dependency**: Tokio 1.54.1 gains `net` and
`io-util` for the loopback listener on `127.0.0.1` (ephemeral port, one request,
strict size and time limits, closed on cancellation). No HTTP server crate is added;
the single redirect request is parsed by hand with those limits.

The four "already resolved" crates only become direct declarations; the compiled
graph is unchanged by them.

#### Footprint (measured in the throwaway project, macOS aarch64)

`keyring` + `ureq` + `open` + `zeroize` resolve to **34 crates in total, including
those the app already compiles** (sha2, base64, getrandom, url and their shared
dependencies). Standalone counts: keyring 10, ureq 30, open 2, zeroize 1. All
declared licenses are MIT/Apache-2.0 compatible, with one exception to note:
`webpki-root-certs` (pulled in by `ureq`'s TLS feature) is CDLA-Permissive-2.0 (the
Mozilla root-certificate data). Review it before accepting.

Costs: extra compile time; the Security.framework binding (`security-framework`) is
shared by keyring and TLS; `tempfile`/`fastrand` arrive through `native-tls` on
macOS. Keychain access may show an OS prompt and can block, which is why calls run on
blocking threads. No new runtime, account or service. Other platforms compile their
own credential-store crates when built there; those graphs were not assessed and
need a check before a Windows/Linux build.

#### Design decisions this proposal relies on

- **Loopback + PKCE (S256) + `state` + nonce**, per Google's desktop-app guidance.
  Google's desktop client type still issues a client secret that Google does not
  treat as confidential; it is read from local configuration, never committed.
- **Identity** is the `iss`/`sub` of the ID token returned by the token endpoint.
  Because it arrives directly from Google over validated TLS, OpenID Connect Core
  §3.1.3.7 permits validating `iss`, `aud`, `exp` and `nonce` without verifying the
  JWT signature. This avoids JWT/RSA crates. The email is display data only.
- **Scopes**: the first milestone needs identity only (`openid email`). Gmail
  scopes are restricted and unused until fetching exists, so requesting them now
  over-asks; they arrive with synchronization, using incremental authorization.
  This is a user decision, asked separately.
- **Secrets**: the refresh token lives only in the OS store, keyed by internal
  account ID. Access tokens stay in memory. Nothing secret enters IPC, SQLite, logs
  or `Debug`.
- **Errors** map to the existing sanitized `ProviderError`/`CredentialStoreError`;
  an OS-store failure stays distinct from a provider rejection (`invalid_grant`).

#### Alternatives

- **reqwest 0.13.5 (`native-tls`)** instead of ureq: async and familiar, but
  **82 crates** (hyper, tokio-native-tls, h2-era stack) versus 30. Not justified for
  three small POSTs. Fallback if you prefer an async client.
- **rustls-based TLS** (ureq `rustls`): avoids Security.framework but brings
  `ring`/`aws-lc` native crypto and ships its own trust anchors instead of the OS
  store. Native TLS respects enterprise roots and adds nothing new on macOS.
- **No `open` crate**: use `std::process::Command` with per-OS commands. Saves one
  tiny crate; costs quoting hazards on Windows. macOS-only is possible now.
- **Hand-rolled loopback server on tokio** (proposed) vs. `tiny_http`: one request,
  fully bounded; a server crate is more than needed.
- **`oauth2`/`openidconnect` crates**: bring reqwest/JWT/RSA stacks and hide the
  few steps we must control (cancellation, bounded listener, identity rules).
- **Skip `zeroize`**: keeps one fewer dependency but leaves secrets un-zeroed.

#### Recommendation

Approve the table above with the Tokio feature change. Smallest practical set that
delivers real Keychain storage and a real Google flow while keeping every external
call cancellable and every secret out of logs and IPC.

#### Verification after approval

- Resolve only the approved pins; review the lockfile diff and licenses
  (including CDLA-Permissive-2.0 and the transitive set) and stop on surprises.
- Credential store: tests against the real macOS Keychain using a clearly
  namespaced throwaway service name, cleaned up after; read/write/delete/absent
  and failure mapping.
- Google adapter: deterministic tests with a local fake authorization and token
  server covering PKCE and `state` checks, `invalid_grant`, mismatched `aud`/`iss`,
  expired token, timeout, cancellation freeing the listener port, oversized or
  malformed redirects, and revocation failure. No live account required.
- An opt-in live check against a development Google account, separate from ordinary
  tests, covering browser flow, restart, rejection and network loss.
- Pinned rustfmt, locked warnings-as-errors Clippy, Rust/frontend tests, binding
  drift. Report actual build-time and graph changes.

#### Resolved adoption

Recorded 2026-11-17. Exactly the proposed pins were added to desktop `[dependencies]`
(keyring 4.2.0, ureq 3.5.2 with `native-tls` and no default features, open 5.4.5,
zeroize 1.9.2, sha2 0.11.1, getrandom 0.4.3, base64 0.23.1, url 2.5.8) and Tokio gained
`net` and `io-util`. Nothing was added to the engine.

- **Footprint:** the macOS desktop build compiles 280 crates instead of 260 (+20:
  keyring, keyring-core, apple-native-keyring-store, security-framework(-sys),
  native-tls, ureq, ureq-proto, httparse, open, zeroize, tempfile, rustix, errno,
  der, pem-rfc7468, base64ct, rustls-pki-types, webpki-root-certs, utf8-zero).
  `Cargo.lock` grows by 74 entries because it resolves every platform: Linux
  (`zbus`, Secret Service, `openssl`) and Windows credential-store crates are
  locked but not compiled on macOS. Their graphs and the Linux OpenSSL build
  requirement were **not assessed or built**; check them before a non-macOS build.
- **Licenses** of the added macOS crates: MIT, MIT OR Apache-2.0, Apache-2.0 OR
  MIT, and `webpki-root-certs` under CDLA-Permissive-2.0 (accepted with the proposal).
  No advisory audit was performed.
- **Verification:** deterministic adapter tests run against a local fake Google
  server and fake browser (no Google account). Mutation checks confirmed the loopback
  `state` and `Host` checks, the ID-token audience check and the PKCE verifier
  exchange are each guarded by a failing test. Keychain tests ran against the real
  macOS Keychain with a throwaway service and left nothing behind. The first live
  Google run (2026-11-18) failed: `ureq` defaulted to Rustls and panicked on the first
  HTTPS request, which fake-HTTP tests could not reveal. The adapter now selects native
  TLS explicitly, with a regression test. After the fix the user reported that all
  tests, including the opt-in live flow, run fine; the transcript was not captured here.
- **Not done:** the API calls in flight when an attempt is cancelled finish on their
  blocking thread (bounded by a 15-second timeout) and their results are discarded.

## Primary research references

- [Google desktop OAuth flow](https://developers.google.com/identity/protocols/oauth2/native-app).
- [Google stable identity and validation](https://developers.google.com/identity/openid-connect/openid-connect).
- [OpenID Connect Core 3.1.3.7](https://openid.net/specs/openid-connect-core-1_0.html#IDTokenValidation).
- [Gmail scopes](https://developers.google.com/workspace/gmail/api/auth/scopes).
- [Refresh-token expiration](https://developers.google.com/identity/protocols/oauth2#expiration).
- [Restricted-scope distribution requirements](https://developers.google.com/identity/protocols/oauth2/production-readiness/restricted-scope-verification).
- [SQLx checked queries and offline metadata](https://docs.rs/sqlx/latest/sqlx/macro.query.html).
- [SQLx 0.9.0 feature/dependency manifest](https://github.com/transact-rs/sqlx/blob/v0.9.0/Cargo.toml).

Research is not a completed dependency/security audit. Exact OAuth scopes,
callback and token-validation libraries, runtime choice, schema layout and recovery
write protocol require concrete proposals or implementation design before coding.
