# Feature and fix version bumps

Date: 2026-11-26

The user chose minor bumps for features and patch bumps for fixes. This supersedes
ordinary-change patch bumps in the shared release sequence and per-approved-PR
policy. Maintenance and docs still bump patch; declared breaking changes still
bump minor while below 1.0. Public M3 remains the gate for 1.0.

The approval-time bump automatically classifies the PR's commits against
`origin/main` (or an explicit `--base`). Features bump minor; fixes and maintenance
bump patch; breaking headers or footers bump minor before 1.0. Mixed PRs use the
highest applicable bump. Merge and release bump commits do not affect selection.
See [release procedure](../releasing.md#bumping-on-approval).
