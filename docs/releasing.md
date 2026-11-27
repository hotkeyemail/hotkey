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
