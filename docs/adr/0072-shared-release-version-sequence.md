# Shared release version sequence

Date: 2026-11-22

The user approved plain versions starting at 0.1.0, one increasing nightly/stable
sequence, patch bumps for normal changes and minor bumps for declared breaking
changes; 1.0 is reserved for public M3. Stable promotes the exact tested signed
nightly without rebuilding. Automatic nightly checks run daily, eligible 72 hours
after the last successful nightly with relevant main changes; failures retry without
resetting that interval and manual builds can run earlier. Docs-only changes skip.
Repository-owned scripts replace any release-please plan. Private source/releases,
self-signed macOS feasibility gating, separate updater signatures and the singular
`update.hotkey.email` endpoint supersede conflicting earlier policy here.
See [release procedure](../releasing.md) for allocation persistence, publication
reconciliation, immutable artifact promotion, interfaces and outstanding server
contract mismatches. Signing, desktop updater and hosting are separate scopes.
