# Authentication dependency proposal

Status: approved by the user on 2026-11-17 as proposed, with identity-only scopes
(`openid email`); adopted, see [Resolved adoption](#resolved-adoption). Research used
a throwaway project outside the repository.

## Problem and scope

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

## Proposed direct dependencies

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

## Footprint (measured in the throwaway project, macOS aarch64)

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

## Design decisions this proposal relies on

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

## Alternatives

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

## Recommendation

Approve the table above with the Tokio feature change. Smallest practical set that
delivers real Keychain storage and a real Google flow while keeping every external
call cancellable and every secret out of logs and IPC.

## Verification after approval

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

## Sources

- [OAuth 2.0 for desktop apps](https://developers.google.com/identity/protocols/oauth2/native-app).
- [OpenID Connect Core 3.1.3.7](https://openid.net/specs/openid-connect-core-1_0.html#IDTokenValidation).
- [Gmail scopes](https://developers.google.com/workspace/gmail/api/auth/scopes).
- crates.io metadata for each package, read 2026-11-17 (keyring 4.2.0 and its
  `apple-native-keyring-store` 1.0.2, ureq 3.5.2, open 5.4.5, zeroize 1.9.2).
- Footprints measured with `cargo tree` in a throwaway project; not an advisory audit.

## Resolved adoption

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

