# Updater service

Status: agreed and implemented server contract, 2026-11-21. Source:
`infra/updater` (`hotkey-updater`). Desktop integration and public release CI are
separate work; no live artifact or production updater is claimed here.

## Ownership and trust

The framework-independent catalog selects releases. The service polls public
release metadata and answers Tauri updater requests. It has no signing key,
accounts, database, administration endpoint, analytics or artifact-serving endpoint.
Artifacts live on GitHub Releases. The optional service runs beside the relay as
an independent process behind `updates.hotkey.email` and a TLS proxy. Both proxy
and application access logging must be disabled; the connection still reveals IP,
channel, installed version, target and architecture. No installation identifier or
mail/account information is sent. No percentage rollouts initially.

The app verifies artifacts against embedded public keys. The client must enable
`requireSignedVersion` and use a signing CLI that includes the version; this binds
the announced version to the signed artifact and prevents server relabeling of an
old signed build. A compromised source can still withhold or misdirect offers.
The server does shape validation, not cryptographic signature verification.

## Client contract

```text
GET https://updates.hotkey.email/v1/{channel}/{target}/{arch}/{current_version}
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
not a separate app. Keep public keys in the app, selected by channel; never trust a
key from a server response. A downloaded artifact can be installed only after a
fresh request still returns the same version, URL and signature for the current
installed version, platform and selected channel. A failed/503 check postpones
installation; changed offers require discarding/rechecking the download. Withdrawal
cannot stop replacement once it has begun. Its earliest effect is the next
successful 60-second manifest poll and client recheck, not instantaneous revocation.

The desktop team owns Tauri updater integration, native-tls configuration, embedded
keys, signed-version verification, settings, downloads, shutdown and migration
snapshots. Source builds without official keys/endpoint never contact the service.
Stable and nightly share data, but installed nightly builds enable developer tools.
Returning to stable waits for a newer compatible stable; never downgrade.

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

Versions use semver precedence; build metadata is excluded from release identities.
Stable versions have no prerelease. Nightlies use `MAJOR.MINOR.PATCH-nightly.N`, with
an increasing numeric N, below the next stable. Before relying on this packaging,
verify a prerelease bundle launches, then notarizes when Apple membership exists.
If Apple rejects the suffix, investigate a numeric bundle short version while
preserving the full updater version; this fallback is not implemented or proven.

```text
candidates = releases in selected channel
             not yanked, with requested platform artifact
             version > installed version
             requires absent or requires <= installed version
return highest semver candidate, or 204
```

`requires` must be lower than the release and have no build metadata. With 0.2.0
and 0.5.0 requiring 0.2.0, 0.1.0 receives 0.2.0 before 0.5.0. Catalog publication
must preserve complete compatible intermediate paths for supported installations;
the service does not invent a missing bridge. Yanking a bridge can deliberately
pause those installations. A bad release is withdrawn and corrected with a higher
version, including for already-updated users. Downgrade prevention against a
compromised endpoint depends on the deferred desktop client being configured to
require signed-version binding and on releases being signed with their version;
confirm both before relying on that guarantee. This service does not establish
that protection by itself.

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

[Runbook](../../infra/updater/README.md) contains configuration and local commands.
No deployment or public release is performed by this change. Until paid Apple
membership exists, use synthetic manifests; do not enable a production updater or
publish real release artifacts.

When membership is available:

1. Provision Developer ID signing/notarization and separate stable/nightly updater
   signing keys in protected CI secrets. Maintain encrypted offline key backups
   under the maintainer's control. The server receives no private keys.
2. Verify both channel keys, signed-version enforcement, app launch, notarization,
   interrupted update/recovery and native macOS upgrade behavior.
3. Publish at most one nightly daily, only for changed source and passing checks.
   Stable requires explicit selection of a tested commit and manual approval of
   its own build, with developer tools disabled. Do not relabel a nightly artifact.
4. Sign/notarize artifacts, publish GitHub Release assets, then publish the complete
   validated manifest to a fixed HTTPS URL. CI needs no server credential. Test the
   served offer and final eligibility recheck on real hardware.
5. Keep stable assets indefinitely; list the newest 14 ordinary nightlies and delete
   ordinary assets older than 30 days. Exempt required intermediates from both
   limits while needed by supported upgrade paths.
6. To withdraw, set `yanked`, republish the whole manifest and verify the next
   refresh. Ship a higher corrective release; do not promise recall of an install
   already replacing files or availability through a network outage.

Planned key rotation: publish a transition app trusting both keys, signed with the
old key. Keep it as a required intermediate before new-key-only releases, retaining
its artifacts. The exact multi-key verification adapter remains a desktop task;
channel-based key selection alone does not establish rotation support. Compromise
of an old key cannot be fixed by trusting a transition signed solely by that key;
manual independently verified reinstallation may be necessary.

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
notarization, native upgrade, migration recovery or operator proxy acceptance.
