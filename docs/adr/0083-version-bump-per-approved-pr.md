# Version bump per approved PR

Date: 2026-11-24

Accepted. This replaces the per-build allocation in
[the shared release version sequence](0072-shared-release-version-sequence.md).

- **The version on `main` is the build version.** Each approved PR bumps it once: patch,
  or minor when the PR declares a breaking change. Docs-only PRs bump too.
- **Bump after approval, not during review**, as a final `chore(release)` commit on top of
  the latest `main`, so concurrent PRs do not conflict on the same lines. `bun run
  release:bump` edits every version location and runs the contract check.
- **Removed:** the reservation ledger, `allocate` and the breaking flag in build receipts.
  Eligibility, stable promotion and the publication requirements are unchanged except
  that a rebuild of an already-built version is rejected instead of consuming a number.
- See [release procedure](../releasing.md#bumping-on-approval).
