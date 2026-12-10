# Release versioning and procedure

Approved policy, updated 2026-11-26. This supersedes older release statements in the
server design and decisions. No release, signing, hosting or updater is implemented
by these scripts. No release-please dependency or service is used.

Cargo workspace.package.version is canonical. All private JS packages and their
Bun lock entries match; every Cargo member inherits it. Tauri omits its version
and inherits the desktop Cargo package. `bun run release:check` checks this contract
and Cargo.lock; root verify also runs release policy tests. No dependency approval
is implied here.

Plain MAJOR.MINOR.PATCH only, beginning at 0.1.0. Stable and nightly share one
increasing sequence, and the version on `main` is the version of the next build.
Every approved PR consumes one version: features increment minor and reset patch;
fixes and maintenance changes increment patch. Explicitly declared breaking changes
also increment minor while the major version is zero. Docs-only PRs bump patch too,
so each merged PR has a distinct version. 1.0 is
reserved for the public M3 milestone and requires a policy update. Stable promotes an
exact tested, already signed nightly artifact; it does not rebuild, re-sign or change
its embedded version/build identity.

## Bumping on approval

When a PR is approved, rebase it on the latest `main` and run
`bun run release:bump`. The script reads non-merge commits in `origin/main..HEAD`:
`feat(...)` bumps minor; `!` in the Conventional Commit header or a
`BREAKING CHANGE:` / `BREAKING-CHANGE:` footer marks a breaking change (also minor
before 1.0); fixes and maintenance bump patch. Mixed changes use the highest bump.
Release bump commits are ignored. Missing bases, a base that is not an ancestor of
HEAD, invalid commit subjects, and a range containing no changes stop the bump.
Fetch and rebase onto the latest base first. For a PR against another branch, use
`bun run release:bump -- --base origin/<branch>` instead. Change-kind flags are
unnecessary: commit messages determine the bump.

The script edits the workspace version, every private package version,
the Bun workspace lock entries and the Cargo.lock entries together, then runs the
`release:check` contract. The bump also folds pending changelog notes into the new version section and removes
their files. Commit the result alone as
`chore(release): bump version to X.Y.Z` and push it before merging. Do not bump while
the PR is under review: concurrent PRs would all edit the same lines. If another PR
merges first, drop the bump commit, rebase and bump again. Build jobs compile the
version in the source; never relabel an already compiled artifact, and reject a build
whose version has already been built.

Account database migrations can prevent an older build from opening the upgraded
account. Before switching back, close Hotkey and retain a separate copy of the
entire upgraded account directory, including the database and attachment files.
Restoring a pre-migration snapshot leaves out local drafts and queued mail created
after the snapshot. Keep the upgraded copy so that work can still be opened in
the newer build.

## Changelog and release preview

For a user-facing PR, add a file such as `.changes/multi-select.md` with one line
of Markdown written for users, without a leading bullet. Internal changes can
skip the note. Versions with no user-facing changes have no changelog section.

Run `bun run release:changelog-check origin/main HEAD` to check a PR's committed
changes. It requires a note for product paths or a new section for the bumped
version. The PR workflow passes `--skip-changelog` when the PR has that label.

Run `bun run release:preview 0.1.0 HEAD` for the first nightly preview. For later
nightlies, pass the preceding successful nightly's version. The command reads
the candidate commit and prints the release body with its source SHA. A PR preview
also shows pending notes. The Release preview workflow displays the Markdown
in its job summary using the unpublished baseline.

## Publication requirements

The later pipeline must implement these requirements:

1. Serialize nightly builds, stable promotion and publication under one
   repository-wide lock. Fetch remote tags, releases and asset receipts under that
   lock, reject incomplete or conflicting history, and retain the lock or equivalent
   fencing through publication so a slow older build cannot publish after a newer one.
2. Compile once from recorded source at the version it carries. Persist a receipt
   with schemaVersion 1, version, sourceCommit, buildId, buildChannel `nightly`,
   target `darwin`, arch `aarch64`, artifact SHA-256, size, immutable asset identity,
   updater signature, publication UTC timestamp and exact UTF-8 notes. Channel of
   distribution is separate from immutable buildChannel; desktop must not infer
   installed build eligibility from the currently selected update channel.
3. Create assets without overwrite. On timeout/uncertain publication, inspect remote
   identity, bytes/hash and receipt before continuing. Exact match permits completing
   the same publication; mismatch or unverifiable state pauses distribution. Never
   delete/re-upload to force success. A rebuild of the same version is rejected; fix
   forward with a new bumped PR.
4. Stable promotion references that receipt and identical bytes/signature. Record
   stable channel membership separately. Reject promotion below the existing stable
   version. Retain promoted/required bridge artifacts.

## Scheduling and promotion interfaces

`bun scripts/release/cli.ts eligible input.json` accepts `now` and
`lastSuccessfulNightly` ISO timestamps (null before first success), `changedPaths`
from main since the last successful nightly, and boolean `manual`. Compute
`changedPaths` without the standalone `chore(release): bump version` commits, which
touch manifests and lockfiles in every PR and would make docs-only PRs eligible. It returns a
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

GitHub Releases hosts distributed artifacts. Keep the source repository public
for as long as clients need anonymous downloads. Complete the source license
review before making the repository public. Dokploy hosts the updater at
`https://update.hotkey.email/v1/{channel}/{target}/{arch}/{current_version}`.
It responds with 204 or Tauri `{version, notes, pub_date, url, signature}`.

The first official nightly is manually dispatched in GitHub Actions, signed for
Apple silicon and macOS 14+, and installed manually over the local unofficial
app. Preserve accounts and local data, and verify the database backup before a
migration runs. Official nightlies keep developer tools disabled. Use one
updater key across channels and keep an encrypted offline backup. Verify a real
update before enabling scheduled nightlies or stable promotion.

### macOS signing spike

The CI spike builds two versions with the same disposable self-signed identity
and updater key. It checks the macOS signature, designated requirement, bundle
version and updater signature's version field. The spike compiles the updater
with `https://localhost:8443` so it can exercise the normal updater while the
repository is private. Spike credentials expire and the artifacts are for testing
only. A successful spike qualifies the approach. Repeat the native check with
the intended release identity before distribution.

Download and unpack the `macos-signing-spike` artifact on an Apple silicon Mac
using a disposable macOS user with synthetic mail data. Trust the artifact's
`codesign.pem` for code signing in that user's login keychain. Extract the older
`Hotkey.app.tar.gz` into that user's writable Applications directory. In that
app, select the nightly channel, connect a synthetic account, create a draft,
and quit and reopen to establish a working Keychain and data baseline.

Create a short-lived localhost TLS certificate in a temporary directory, trust
it for SSL in the test user's login keychain, and start the fixture from the
repository root. Substitute the absolute path where the artifact was unpacked.

```bash
tls_dir="$(mktemp -d)"
openssl req -new -x509 -newkey rsa:2048 -nodes -days 1 \
  -subj '/CN=localhost' -addext 'subjectAltName=DNS:localhost' \
  -keyout "$tls_dir/localhost.key" -out "$tls_dir/localhost.pem"
security add-trusted-cert -r trustRoot -p ssl -k ~/Library/Keychains/login.keychain-db "$tls_dir/localhost.pem"
python3 scripts/release/signing-spike-server.py /path/to/macos-signing-spike \
  "$tls_dir/localhost.pem" "$tls_dir/localhost.key"
```

Check for an update in Settings, download it and select Restart to update.
Confirm the new version is installed, the synthetic account can sync without
reconnecting or a new credential prompt, and the saved draft and local data
survive. Record macOS version, hardware, both app versions and any Gatekeeper
or Keychain prompts. Stop the fixture, remove both test trusts and discard the
test user and TLS files. A failed native signing or Keychain check blocks
distribution. There is no ad-hoc signing fallback.

`bun scripts/release/cli.ts promote input.json` accepts `{build, currentStable}`,
where build is the `BuildMetadata` receipt exported by `scripts/release/policy.ts`
and currentStable is a plain version or null. It returns `{channel: "stable", build}`
with the original receipt unchanged, rejecting non-increasing promotion and missing
artifact metadata. It validates metadata shape only: the later pipeline must verify
remote bytes, signature, completed testing and maintainer approval before using it.
Artifact fields are `sha256`, `size`, `assetId`, `signature`; the receipt timestamp
is `pubDate` (map to server `pub_date` when constructing its manifest).
