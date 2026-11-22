# Release versioning and procedure

Approved policy, 2026-11-22. This supersedes older release statements in the
server design and decisions. No release, signing, hosting or updater is implemented
by these scripts. No release-please dependency or service is used.

Cargo workspace.package.version is canonical. All private JS packages and their
Bun lock entries match; every Cargo member inherits it. Tauri omits its version
and inherits the desktop Cargo package. `bun run release:check` checks this contract
and Cargo.lock; root verify also runs release policy tests. To change versions,
edit the canonical version and all private package versions, run `cargo check
--workspace --all-targets --offline` and `bun install --lockfile-only --offline`,
Bun 1.2.20 can retain stale workspace version fields; synchronize those existing
fields explicitly (the root lock entry has no version), then verify and inspect lock diffs for version-only changes. No dependency approval
is implied by this procedure. Build jobs must synchronize to the reserved version
before compiling; never relabel an already compiled artifact.

Plain MAJOR.MINOR.PATCH only, beginning at 0.1.0. Stable and nightly share one
increasing allocation sequence. Each new build consumes a unique version. Ordinary
included changes increment patch; explicitly declared breaking changes increment
minor and reset patch. 1.0 is reserved for the public M3 milestone and requires a
policy update. Stable promotes an exact tested, already signed nightly artifact;
it does not allocate, rebuild, re-sign or change its embedded version/build identity.

## Planner interface

Run `bun scripts/release/cli.ts allocate input.json`. Input:

```json
{
  "reservations": [],
  "sourceCommit": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "buildId": "actions-run-123-attempt-1",
  "breaking": false
}
```

Output is a reservation `{version, sourceCommit, buildId, breaking}`. Reservations
are ordered, append-only and include failed/abandoned/uncertain builds. Empty
history allocates 0.1.0. A repeated buildId fails: reconcile it rather than silently
creating a replacement. The planner is pure; its output is not a durable reservation
or a publication authorization. The later pipeline must implement these requirements:

1. Serialize all nightly allocation, stable promotion and publication under one
   repository-wide lock. Fetch authoritative reservation history and remote tags,
   releases and asset receipts under that lock. Reject incomplete or conflicting
   history; never infer the high-water mark from successful releases alone.
2. Durably append the reservation with compare-and-swap before compilation or any
   upload. A lost response must be read back by buildId. Never reuse reserved
   numbers, including failed builds. Retain the lock or equivalent fencing through
   publication so a slow older build cannot publish after a newer one.
3. Compile once from recorded source with the reserved version. Persist a receipt
   with schemaVersion 1, version, sourceCommit, buildId, buildChannel `nightly`,
   target `darwin`, arch `aarch64`, artifact SHA-256, size, immutable asset identity,
   updater signature, publication UTC timestamp and exact UTF-8 notes. Channel of
   distribution is separate from immutable buildChannel; desktop must not infer
   installed build eligibility from the currently selected update channel.
4. Create assets without overwrite. On timeout/uncertain publication, inspect remote
   identity, bytes/hash and receipt before continuing. Exact match permits completing
   the same publication; mismatch or unverifiable state pauses distribution. Never
   delete/re-upload to force success. Rebuilds consume a new reservation.
5. Stable promotion references that receipt and identical bytes/signature. Record
   stable channel membership separately. Reject promotion below the existing stable
   version. Retain historical reservations and promoted/required bridge artifacts.

`bun scripts/release/cli.ts eligible input.json` accepts `now` and
`lastSuccessfulNightly` ISO timestamps (null before first success), `changedPaths`
from main since the last successful nightly, and boolean `manual`. It returns a
boolean. The later daily Actions check automatically builds only at least 72 hours
since the last successful nightly and with relevant changes. Markdown/docs-only
changes skip; other paths conservatively qualify, including app, dependencies,
build and packaging. Failures do not advance the successful timestamp or source
watermark; retry on the next daily check. Manual builds may run sooner.

## Notes, prerequisites and handoff

Nightly notes contain changes since the preceding successful nightly and full
source SHA. Before signing the candidate, review its changelog-derived notes so
promotion can use the same exact notes on GitHub and in updater metadata. A needed
notes correction requires an explicit metadata correction consistently in both
places, never artifact replacement. Stable notes require maintainer review.

Source repository and GitHub Releases remain private initially. Artifact access
and hosting belong to the update-server thread; do not introduce a public binary
repository or embed GitHub credentials in desktop. Never generate or upload secrets
as part of this procedure. Later CI uses GitHub Actions and direct Tauri tooling.

Arm64 macOS first. No paid Apple Developer account is assumed. Distribution is
blocked until a real stable self-signed identity/Keychain/update spike succeeds,
with a separate updater signing key. If it fails, pause and present evidence;
there is no ad-hoc signing fallback. First official nightly is installed manually
over the local unofficial app while preserving accounts and local data. Verify
backup/recovery, signing continuity and native update behavior before distribution.

The approved endpoint is
`https://update.hotkey.email/v1/{channel}/{target}/{arch}/{current_version}`:
204 or Tauri `{version, notes, pub_date, url, signature}`. **Contract mismatch:**
current `docs/update-server-design.md` and `apps/updater/README.md` still specify
`updates.hotkey.email`, nightly suffixes, paid notarization, separate channel keys
and stable rebuilds. Server ownership must reconcile these before integration.
This thread does not modify server implementation or promise private asset access.
Desktop owns client preferences/UI and its own decision entry. Pipeline and signing
implementation follow these prerequisites in separate work.

`bun scripts/release/cli.ts promote input.json` accepts `{build, currentStable}`,
where build is the `BuildMetadata` receipt exported by `scripts/release/policy.ts`
and currentStable is a plain version or null. It returns `{channel: "stable", build}`
with the original receipt unchanged, rejecting non-increasing promotion and missing
artifact metadata. It validates metadata shape only: the later pipeline must verify
remote bytes, signature, completed testing and maintainer approval before using it.
Artifact fields are `sha256`, `size`, `assetId`, `signature`; the receipt timestamp
is `pubDate` (map to server `pub_date` when constructing its manifest).
