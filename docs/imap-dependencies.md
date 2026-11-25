# IMAP/SMTP dependency proposals

Status: **approved 2026-11-24 (Proposals 1 to 4). Nothing here is in any manifest yet.**
Each proposal was approved on its own. They serve the
[IMAP/SMTP adapter plan](imap-adapter-plan.md).

Registry facts were read on 2026-11-24 from crates.io, GitHub and the projects' own
documents. Where a source did not say, this document says "not verified".

## Proposal 1: IMAP client (`async-imap`)

**Need.** `crates/imap` must speak IMAP over a TLS stream we open: `LIST` with
special-use, `SELECT` with `CONDSTORE`, `UID FETCH` of headers and raw bodies,
`UID MOVE`/`COPY`/`STORE`/`UID EXPUNGE`, `APPEND`, `IDLE` and `STATUS`.

**Proposal.** `async-imap = "=0.12.0"` with `default-features = false` and
`features = ["runtime-tokio"]`, in `crates/imap` only.

- **License:** MIT OR Apache-2.0. Released 2026-09-30; MSRV 1.88; edition 2024.
- **Maintenance:** repository `async-email/async-imap`, last push 2026-04-24, 31 open
  issues, not archived, declares `actively-developed`. About 2.4 million downloads.
- **Covers:** `select_condstore`, `uid_fetch`, `uid_mv`, `uid_expunge`, `idle`, and
  the `compress`, `quota` and `id` extensions.
- **Does not cover:** `QRESYNC`/`ENABLE` and `NOTIFY` were not found in the client.
  Sync would use `CONDSTORE` (`CHANGEDSINCE` and `MODSEQ`) with flag rescans where it is
  missing, which the plan already allows. `QRESYNC` and `NOTIFY` would need either an
  upstream contribution or raw commands through the client. **Decided:** `CONDSTORE`
  plus rescans is enough for the release. `QRESYNC` and `NOTIFY` can follow by an
  upstream contribution or raw commands.
- **Transitive crates (from its manifest):** `imap-proto 0.17`, `nom 8`, `base64`,
  `bytes`, `chrono`, `futures-util`, `async-channel`, `stop-token`, `self_cell`,
  `pin-project`, `thiserror 1`, `log`, `tokio`. The exact new set is confirmed with
  `cargo tree -p hotkey-imap` after the change; `async-std` must not appear.
- **TLS:** the crate takes a stream, so TLS stays ours (Proposal 3).
- **Alternative A: `imap-next 0.3.4`** (MIT OR Apache-2.0, MSRV 1.85, released
  2026-02-18) over `imap-codec`. A sans-IO design with a `ext_condstore_qresync`
  feature, so it fits `QRESYNC` better and is easy to cancel, but we would write the
  session layer, and the codec's current line (`2.0.0-alpha.10`, 2026-11-02) is an
  alpha. Choose it if `QRESYNC` is required.
- **Alternative B: a hand-written parser.** Rejected: protocol parsing is a security
  surface we should not own.
- **Verification.** Fake-server transcript tests, the Stalwart harness (Proposal 4),
  cancellation tests that drop in-flight commands, `cargo tree` and `cargo deny` if the
  repository runs it.

## Proposal 2: SMTP client (`lettre`)

**Need.** Submit a message over SMTP with `STARTTLS` or implicit TLS and `PLAIN`/`LOGIN`
authentication, reporting ambiguous outcomes separately from rejection.

**Proposal.** `lettre = "=0.11.24"` with `default-features = false` and the
`smtp-transport`, `tokio1` and `tokio1-native-tls` features, in `crates/smtp` only. We
supply the finished RFC 5322 bytes and the envelope. The `builder` feature stays off,
so the engine keeps building messages.

- **License:** MIT. Released 2026-11-17; MSRV 1.85; about 25 million downloads.
- **Alternative: `mail-send 0.7.0`** (Stalwart Labs, 2026-11-01). Smaller, async-first,
  but far less used. Before the SMTP slice, read how each reports a timeout after
  `DATA`, which is the case the send contract cares about; approval covers `lettre`.
- **Not verified:** the exact transitive set, and whether `tokio1-native-tls` pulls
  `tokio-native-tls`, already in the graph. Confirm with `cargo tree -e features`.
- **Verification.** Outcome-mapping tests (rejected, temporary, timeout after `DATA`)
  against a fake server and against Stalwart.

## Proposal 3: TLS (`tokio-native-tls`, scope change)

**Need.** TLS for both clients, with certificate validation always on and a typed
failure for each cause.

**Proposal.** `tokio-native-tls = "=0.3.1"` from crates.io, with no optional features
(`vendored` and `alpn` stay off), in `crates/imap` and `crates/smtp`. It is the version the
lockfile already holds, compiled for the current HTTP stack (`reqwest` through
`native-tls 0.2.18`, so macOS Security framework and the system trust store). Adding it
to those crates is a **scope change**, not a new crate. Confirm the unchanged feature set
with `cargo tree -e features` after the change.

- **Why not `rustls`:** it is not in the lockfile, so it would add a TLS stack and a
  second trust-store path (`rustls-platform-verifier` or `webpki-roots`) for no gain on
  macOS. Revisit if Linux or Windows builds need it.
- **Trade-off, decided 2026-11-25:** `native-tls` gives no typed certificate cause, so
  expired, wrong-host and untrusted-root failures share one untrusted-connection error.
  All of them still refuse the connection. The maintainer chose to keep `native-tls` for
  now instead of switching to `rustls`; revisit when the account-setup error messages are
  designed. This replaces the typed-cause requirement in **Need**.
- **Verification.** Tests against Stalwart with a wrong host name and an untrusted private
  root, plus the `STARTTLS`-stripping downgrade test. An expired certificate is not tested
  yet.

## Proposal 4: Stalwart as a local test server (tool, not a dependency)

**Need.** The spec requires a Gmail test account for live checks "until a local IMAP
server is supported". A local server lets the adapter's integration tests run without any
account and exercise `UIDVALIDITY` changes, `CONDSTORE`, `MOVE` and `STARTTLS`.

**Proposal.** Stalwart `v1.2.0` (published 2026-11-23, pinned by release tag or image
digest), started by an opt-in script into a temporary directory, never part of
`bun run verify` or `bun run test`.

- **License:** AGPL-3.0 for the open-source edition. We run it as a separate process for
  tests only. It is not linked, vendored, distributed or modified, so the application's
  license is unaffected. The AGPL's obligations would apply only if we modified it and
  offered it as a network service. License review before public source distribution
  should still list it.
- **Written in Rust**; documents IMAP4rev1/rev2, SMTP and many extensions. **Verified
  2026-11-24 against the v1.2.0 Linux build:** after login it advertises `IDLE`,
  `UIDPLUS`, `MOVE`, `CONDSTORE`, `QRESYNC`, `SPECIAL-USE`, `LIST-STATUS`, `ESEARCH`,
  `UIDONLY` and `METADATA`, and not `NOTIFY`. Cases it cannot cover (`NOTIFY`, servers
  without `MOVE` or `UIDPLUS`) use recorded transcripts.
- **Setup cost:** a binary or container download; no accounts. The harness
  provisions it through its JMAP management API with a recovery administrator, a test
  domain and account, a generated test certificate and extra `STARTTLS` listeners,
  then restarts it so the listeners take effect.
- **Alternative: Dovecot** (more extension coverage, C, MIT/LGPL mix). Kept as the
  second server if Stalwart lacks a needed extension.
- **Verification.** The shared behavior suite and the IMAP-specific cases pass against
  Stalwart; CI runs them only when the server is available.

## What approval covers

Approving a proposal authorizes the exact crate, version and features as written.
Upgrades, other features and other crates need separate approval. On approval, record
the outcome in [dependency approvals](dependency-approvals.md).
