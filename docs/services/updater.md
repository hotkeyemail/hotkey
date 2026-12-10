# Updater service

The updater service in `infra/updater` (`hotkey-updater`) serves Tauri update
offers from a release catalog. See [the release procedure](../releasing.md) for
signing, publication and promotion.

## Ownership and trust

The updater polls a public HTTPS manifest. Artifacts live in the source
repository's GitHub Releases. The repository and release assets must remain public
while anonymous clients rely on them. Deploy the service on Dokploy behind the TLS
proxy for `update.hotkey.email`. It holds no signing key or GitHub credential
and serves no artifact bytes.

Disable proxy and application access logging. The connection reveals IP, channel,
installed version, target and architecture. Checks carry no installation identifier,
mail or account information.

Official builds embed one updater public key and use Tauri's signed-version
verification. CI signs the artifact with its version, binding the update offer to
the downloaded build. The server validates metadata shape and the app verifies the
signature. A compromised source can still withhold or misdirect offers.

## Client contract

```text
GET https://update.hotkey.email/v1/{channel}/{target}/{arch}/{current_version}
200 application/json: {version, notes, pub_date, url, signature}
204: no eligible newer release
400: malformed channel or version; nonempty request body
404: unknown route, platform or catalog channel
405: method other than GET
414: path exceeds configured limit
503: no fresh catalog, or request concurrency exhausted
GET /healthz: 200 while serving
GET /readyz: 200 with a fresh catalog, otherwise 503
```

Responses carry `Cache-Control: no-store`. Never cache at the proxy/CDN. Query
strings are ignored and never logged. Platforms understood by the protocol are
`darwin/aarch64` and `darwin/x86_64`; only Apple silicon ships initially. An absent
architecture artifact yields 204. No macOS-version header initially. Official
bundles require macOS 14 via `LSMinimumSystemVersion`; add a header and
`minimum_os` together when the floor rises.

The selected channel is a runtime setting (`stable` by default, explicit `nightly`),
stored with the installation. A downloaded artifact can be installed only after a
fresh request still returns the same version, URL and signature for the current
installed version, platform and selected channel. A failed/503 check postpones
installation; changed offers require discarding/rechecking the download. Withdrawal
cannot stop replacement once it has begun. Its earliest effect is the next
successful 60-second manifest poll and client recheck, not instantaneous revocation.

The desktop team owns Tauri updater integration, native-tls configuration, embedded
trust, settings, downloads, shutdown and migration snapshots. Source builds
without official build inputs never contact the service. Stable and nightly share
local data. Official builds ship with developer tools disabled. Returning to
stable waits for a newer compatible release.

## Manifest and selection

See [the synthetic example](../../infra/updater/manifest.example.json). The JSON has
`releases`, each with `channel`, `version`, optional `requires`, `notes`, `pub_date`,
optional `yanked` (false), and an `artifacts` map keyed by `darwin-aarch64` or
`darwin-x86_64`. Artifacts have `url` and `signature`. Unknown fields, invalid
versions, dates, channels/platforms, duplicate channel/version releases, empty
artifact maps, non-HTTPS URLs and malformed base64 signatures reject the whole file.
URLs cannot contain credentials, fragments, backslashes or whitespace.
Dates use the canonical UTC subset of RFC 3339, `YYYY-MM-DDTHH:MM:SSZ`, with real
calendar dates and no leap seconds. Signatures are base64-encoded contents of the
Tauri `.sig` file, passed through unchanged. Synthetic signatures are not installable.

Release, required and installed versions use plain `MAJOR.MINOR.PATCH`. Stable
and nightly share one increasing sequence. Promotion adds stable membership for
the tested nightly version with the same artifact URL, signature, date and notes.

```text
candidates = releases in selected channel
             not yanked, with requested platform artifact
             version > installed version
             requires absent or requires <= installed version
return highest semver candidate, or 204
```

`requires` must be lower than the release version. With 0.2.0 and 0.5.0
requiring 0.2.0, 0.1.0 receives 0.2.0 before 0.5.0. Preserve compatible
intermediate paths for supported installations. Yanking a bridge can pause
those installations. Withdraw a bad release and publish a higher corrective
version for already-updated users.

## Refresh and limits

One sequential blocking HTTPS worker fetches and decodes off request threads.
Only a fully validated catalog atomically replaces the shared immutable snapshot.
Failed fetch/status/validation leaves both the last good catalog and its original
freshness timestamp untouched. No valid catalog on startup means 503 until a
successful refresh. After 24 hours without a valid refresh, checks/readiness return
503 instead of claiming the app is current. There is no disk fallback: process
restart must fetch again. Redirects are bounded to five and HTTPS-only. Fetches
must return 200 and fit within the byte limit; no compression/JSON client features.

Defaults: 60-second pause between polls, 10-second global fetch timeout, 1 MiB
manifest, 1,000 releases, 2 KiB path, 64 active requests. Nonempty GET bodies are
rejected and body receipt has a two-second deadline. There is no request queue or
per-IP tracking. The proxy must also bound connections, headers and idle time:
Axum's handler semaphore bounds active handlers, not idle TCP connections.
SIGINT/SIGTERM stops new work; HTTP drains for at most five seconds. A running
blocking fetch completes within its configured timeout before the polling task joins.
Only fixed failure categories are printed, never raw requests, source URLs, bodies,
signatures, IP addresses or transport error chains. Health checks expose no catalog.

## Operations and release pipeline

[Runbook](../../infra/updater/README.md) contains configuration and local
commands. Before public distribution, verify the CI signing spike on a Mac,
including Keychain continuity, local data and migration backup recovery. Keep an
encrypted offline backup of the updater signing key. An unavailable or
compromised key requires a manually verified reinstall.

1. Publish the signed assets to GitHub Releases, then publish the complete
   manifest at the configured public HTTPS URL. Verify anonymously that the
   manifest and downloads are reachable.
2. Install the first official nightly manually and select the nightly channel.
   Verify the in-app update to the next version and the final eligibility recheck
   on supported hardware.
3. Once nightly publication is routine, list the newest 14 ordinary nightlies
   and retain their artifacts for 30 days. Keep stable artifacts indefinitely and
   retain required intermediates while supported installations need them.
4. Set `yanked` to withdraw a release, republish the full manifest and verify the
   next refresh. An installation already replacing files may complete.

## Dependencies and verification

Exact approved server scope and resolved additions are in
[dependency approvals](../archive/dependency-records.md#updater-service--2026-11-21).
The service uses Axum/Tokio, serde/serde_json, semver, ureq with explicitly selected
native-tls, base64 and url. No updater plugin or desktop dependency is added here.
Native TLS feature names alone do not promise OS trust roots; this service uses
ureq's configured default roots and normal certificate verification.

Synthetic tests cover semver/intermediates, yanking, validation and limits, fresh/
stale/unavailable snapshots, refresh failure preservation, request policy and a
real loopback HTTP response. These checks do not establish production distribution,
native upgrade, migration recovery or operator proxy acceptance.
