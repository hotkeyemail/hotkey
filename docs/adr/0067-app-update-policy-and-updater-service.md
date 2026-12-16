# App update policy and updater service

Date: 2026-11-21

The user confirmed the complete update policy and server implementation scope in
[Plan update server for the app](t3-thread://v2/17fc0439-fda8-4071-82cf-d0e652ef69c0/189e06c9-f2b4-420d-aac0-91df115d81e3).
The earlier 21 decisions were agreed in grilling in
[Planning Robust App Update Strategy](t3-thread://v2/17fc0439-fda8-4071-82cf-d0e652ef69c0/fe834fc5-f6ca-4a22-91de-f3cea3b87ce2)
and are now confirmed here. This supersedes the initial server scaffold's open
questions and its plain-version/beta assumptions.

1. Direct macOS distribution, Developer ID signing and notarization; no initial App Store.
2. Automatic background checks/downloads, explicit “Restart and update”, no forced restart.
3. Preserve accounts, drafts, attachments and queued operations across failed updates.
4. Official Tauri updater coordinated by desktop Rust; React presents status/actions.
5. Stable default and explicitly selected nightly channel.
6. Use a small self-hostable Rust service rather than a static feed alone.
7. Server selects releases and withdraws offers; artifacts and private keys stay separate.
8. One app and shared local data; nightly is not an isolated second installation.
9. At most one nightly daily, only changed source with passing release checks.
10. Put channel selection outside debug-only Labs, available in release builds.
11. Returning to stable waits for a newer compatible release; never downgrade.
12. No percentage rollouts initially; explicit stable promotion and withdrawal.
13. No client identifier, account/mail information or retained raw request/IP logs.
14. Settings → General → Updates owns version, channel, checking, status and actions.
15. Developer access follows an installed nightly/debug build, not a saved channel preference.
16. Fresh exact-offer eligibility check before installation; network failure postpones it.
17. Verified recovery snapshot before migration; failure blocks migration; no automatic replay of restored sends.
18. Separate stable/nightly signing keys, protected backups and a rotation/recovery procedure.
19. Stable is its own signed/notarized build from an explicitly tested commit, with developer tools off.
20. Asynchronous launch checks and six-hour checks with jitter; manual checks immediate; bounded failure backoff.
21. Keep two verified local migration snapshots; prune only after replacement is verified.

The implementation lives in `apps/updater` (`hotkey-updater`). GitHub Releases
hosts artifacts; a separate process beside the relay polls the fixed manifest URL
behind `updates.hotkey.email`. Initial binaries target Apple silicon/macOS 14.
Semver nightlies sort below the next stable; `requires` routes through intermediate
releases. Keep 14 ordinary nightlies listed and ordinary artifacts for 30 days;
retain stable and required intermediate artifacts while needed. No OS header yet.

Manifest refresh is every 60 seconds with a 10-second fetch timeout, whole-catalog
validation and last-good fallback. After 24 hours without a valid refresh, return
503; cold startup is unavailable until a valid fetch. Defaults bound manifests to
1 MiB/1,000 releases, paths to 2 KiB and active handlers to 64. Proxy access logs
are disabled, caching is forbidden and deployment must bound idle connections.
Withdrawal takes effect after successful refresh and the client eligibility check.

CI keeps separate protected signing secrets and maintainer-controlled encrypted
offline backups. Planned rotation uses an old-key-signed transition trusting both
keys, retained as an intermediate. Compromise recovery may require an independently
verified manual installer. The server never supplies trusted keys. Clients must
bind announced versions to signed artifacts (`requireSignedVersion`).

Desktop updater/UI, migrations/snapshots and release pipeline implementation stay
outside this service task. Paid Apple membership is not yet available; test the
service with synthetic manifests and defer live signing/notarization/update tests.
Prerelease macOS bundle launch/notarization is a required gate; any numeric bundle
short-version fallback must be verified separately. See the
[design and release checklist](../services/updater.md).
