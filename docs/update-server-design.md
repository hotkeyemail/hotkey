# Update server design

Status: design for review, 2026-11-20. The user chose a Rust service in
`apps/update-server`, built after this design. Signing, packaging, minimum macOS
version and rollback policy stay open until public binary distribution (see the
[deferred decisions](decisions.md#deferred-decisions-and-their-trigger)). No
dependency, hosting provider, signing key or change to the desktop app is approved
by this document; the [approval proposal](#dependency-approval-proposal) lists what
would need it.

## Purpose and constraints

Tell an installed Hotkey whether a newer signed build exists. The server never
holds a signing key, never builds anything and does not serve the binaries; it
answers "what is the newest release this install should be offered" from release
metadata that CI produces. Like the [relay](gmail-relay-design.md), it is open
source, runs locally with no accounts, and keeps no database.

The app, not the server, decides whether an update is genuine. Every artifact is
signed with a key held outside the server and verified by the desktop against a
public key compiled into the app. A compromised or misconfigured server can
withhold updates, or offer an older signed build; it cannot make an install run
unsigned code. This is the property that makes a small unprivileged service
acceptable.

Privacy: an update check reveals the requester's IP address, platform, architecture
and installed version. The server must not log them, keep them in metrics or tie
them to a client identifier. Hotkey sends no installation ID, so there is no
sticky staged rollout (see [open questions](#open-questions)). Operators of a
fronting proxy can still see addresses; document it with the relay's privacy cost.

## Protocol

The desktop would use Tauri's updater, which requests a configured URL with the
target, architecture and current version substituted, and understands two answers:

```text
GET /v1/{channel}/{target}/{arch}/{current_version}

204 No Content            nothing newer for this install
200 OK  application/json  { "version", "notes", "pub_date", "url", "signature" }
404                       unknown channel, target or architecture
400                       malformed path segment
```

`target` is `darwin` and `arch` is `aarch64` or `x86_64`; other platforms are
rejected until they are supported. `url` points at the artifact on a static host.
`signature` is the content of the artifact's minisign `.sig` file, passed through
untouched. `pub_date` is RFC 3339.

The server also offers `GET /healthz` for the deployment's liveness check.

## Offer rules

A request is answered from the catalog, a list of releases:

```text
release  = channel, version, notes, pub_date, yanked, artifacts[(target, arch) -> (url, signature)]
```

```text
offer(channel, target, arch, current)
  candidates = releases in channel
               not yanked
               with an artifact for (target, arch)
               with version > current
  none  -> 204
  some  -> the candidate with the highest version
```

- Versions are `MAJOR.MINOR.PATCH` with numeric parts. Pre-release suffixes are
  not accepted; a beta is a release in the `beta` channel, so channel selection
  never depends on semver pre-release ordering.
- **Rollback is a roll-forward.** By default the Tauri updater only installs a version
  higher than the running one, so the server cannot downgrade anyone. A bad release is
  `yanked` (it stops being offered) and the fix ships as a higher version built
  from the last good source. Installs that already took the bad build stay on it
  until the fix. This is the cost of signed, monotonic updates; it needs a decision
  before release (see [open questions](#open-questions)).
- The highest eligible version wins, so a skipped release does not strand an install.
- Channels are named lowercase ASCII words (`stable`, `beta`). The client's channel
  is fixed in the endpoint URL compiled into the build; switching channel is a
  settings change, not part of this server.

## Release metadata

CI writes one JSON manifest next to the artifacts after signing. The server loads
it from a configured path at start and on a reload signal, validating the whole
file and keeping the previous catalog if the new one is invalid. Validation rejects
duplicate `(channel, version)` pairs, an artifact URL that is not
`https`, and a signature that is empty or is not base64 text.

```json
{
  "releases": [
    {
      "channel": "stable",
      "version": "0.1.0",
      "pub_date": "2026-12-01T00:00:00Z",
      "notes": "First release.",
      "yanked": false,
      "artifacts": {
        "darwin-aarch64": { "url": "https://…/Hotkey_0.1.0_aarch64.app.tar.gz", "signature": "…" }
      }
    }
  ]
}
```

Yanking is an edit to this file by the maintainer; the server has no write
endpoint and no authentication surface.

## Build order

1. Catalog model: version, channel, platform, release validation and the offer rules,
   with no I/O and no dependencies. (This is the first scaffold.)
2. Manifest decoding and the wire response, after JSON approval.
3. HTTP serving, `/healthz`, reload, request limits and no-logging tests, after HTTP
   framework approval.
4. Desktop integration: updater plugin, public key, endpoint, the settings control
   and the "Check for updates" command that is currently disabled.
5. Release pipeline: `createUpdaterArtifacts`, signing, notarization, manifest
   generation and publishing. This depends on the packaging decision.

## Dependency approval proposal

Nothing below is installed. Versions are the latest on crates.io on 2026-11-20 and
must be re-verified, with licenses, transitive graph and maintenance, when approval
is requested.

| Need | Candidate | Notes |
| --- | --- | --- |
| JSON manifest and response | `serde`, `serde_json` | Already approved and pinned in the workspace. Reuse the pins. |
| HTTP serving | `axum` 0.8.9 (plus Tokio, already pinned) or `tiny_http` 0.12.0 | Two endpoints, a read-only in-memory catalog and no TLS (a proxy terminates it). A blocking `tiny_http` server would be a much smaller graph than axum. Decide with the graph in hand. |
| App-side updating | `tauri-plugin-updater` | Latest stable 2.14.1; confirm it is compatible with the pinned `tauri =2.12.6` or approve a Tauri upgrade first. Adds the `minisign-verify` signature check. |
| Tooling | Tauri CLI signer | Generates the key pair and signs artifacts in CI; the private key lives only in CI secrets and an offline backup. |

## Open questions

These are product tradeoffs the user has not decided. None blocks the catalog.

1. **Artifact host.** GitHub Releases, an object store with a CDN, or the update
   server's own host. This sets the URL form and who sees download traffic.
2. **Minimum macOS version.** The updater substitutes only the target, architecture and version, so the server cannot
   withhold a build an old system cannot run. Options: a floor compiled into the
   build with the app declining to offer itself, or a macOS-version path segment.
3. **Staged rollout.** Needs a stable client identifier, which conflicts with the
   privacy position above. The default is no staging: yank and roll forward.
4. **Rollback.** Whether roll-forward is acceptable, or whether a signed "downgrade
   allowed" rule is wanted. The latter weakens replay protection and needs its own
   decision.
5. **Release cadence and channels.** Whether `beta` exists at the first public release.
6. **Self-hosted builds.** Whether a build without the official public key and
   endpoint disables the updater, as the relay does for self-hosted builds.
