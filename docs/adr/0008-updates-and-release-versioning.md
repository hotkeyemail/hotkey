# Desktop updates and release versioning

Date: 2026-11-22

Status: accepted

## Context

Hotkey needs direct macOS distribution and an update process that preserves local mail state. Nightly and stable releases need a common version order so promotion can reuse the tested binary and changing channels can preserve the installation.

## Decision

- Distribute the desktop app directly, starting with Apple silicon macOS. Gate distribution on a real spike that verifies a stable self-signed macOS identity, Keychain continuity and native updating. Use a separate key for updater signatures. Keep source and GitHub Releases private initially.
- Use one increasing sequence of plain major, minor and patch versions across nightly and stable. Promote the exact tested signed nightly artifact to stable without rebuilding or changing its version or signature. Record channel membership independently of the artifact.
- The installation owns its selected channel, defaults to stable and preserves the choice across updates and promotion. Both channels use the same local data. Switching to stable waits for a newer compatible version when necessary.
- Official builds embed the trusted updater public key and the singular `update.hotkey.email` endpoint. The self-hostable updater service selects releases and can withdraw offers. Desktop Rust coordinates the official Tauri updater and accepts a download only over HTTPS and only when its signature binds a newer version to the artifact.
- Background checks and downloads can prepare an update. Installation requires the explicit **Restart to update** action, a fresh check for the identical offer, acknowledged draft persistence, available storage and no unresolved sends. Preserve accounts, drafts, attachments and queued operations across failed updates. Verify a recovery snapshot before migration and reconcile restored sends before retrying them.

## Consequences

Stable promotion is a change to release metadata. The signed artifact has to remain available unchanged, and the installation keeps the channel the person selected. Distribution stays gated on signing and update continuity and on the first manual official nightly.

Open: The server contract and private artifact access still need reconciliation before integration. The service documentation retains the plural host, prerelease nightlies, separate channel keys, notarization and stable rebuilds from the earlier policy.

See the [release procedure](../releasing.md) and [updater service design](../services/updater.md).
